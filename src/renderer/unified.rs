use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::FILETIME,
        Storage::FileSystem::{
            FindClose, FindFirstFileExW, FindNextFileW, FILE_ATTRIBUTE_DIRECTORY,
            FIND_FIRST_EX_LARGE_FETCH, FindExInfoBasic, FindExSearchNameMatch, WIN32_FIND_DATAW,
        },
    },
};

use crate::{
    detector,
    state::{FileCache, FileKind, FileState, IcoFrame},
};

#[derive(Debug, Clone)]
pub struct RenderSurface {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// 预乘 BGRA（位图直接提供，避免再经过一份 RGBA）
    pub bgra: Option<Vec<u8>>,
    pub can_rotate: bool,
    pub frame_count: usize,
    pub selected_frame: usize,
}

/// 将 RGBA 转为预乘 BGRA（D2D 需要 B8G8R8A8 + premultiplied alpha）。
pub fn rgba_to_premultiplied_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for pixel in rgba.chunks_exact(4) {
        let alpha = pixel[3] as u16;
        let red = ((pixel[0] as u16 * alpha) / 255) as u8;
        let green = ((pixel[1] as u16 * alpha) / 255) as u8;
        let blue = ((pixel[2] as u16 * alpha) / 255) as u8;
        bgra.extend_from_slice(&[blue, green, red, pixel[3]]);
    }
    bgra
}

/// 直接从 `DynamicImage` 生成预乘 BGRA，避免先 `to_rgba8()` 再转换的整图副本。
pub fn dynamic_image_to_premultiplied_bgra(image: &image::DynamicImage) -> Vec<u8> {
    use image::DynamicImage;

    match image {
        DynamicImage::ImageRgb8(buffer) => {
            let mut bgra = Vec::with_capacity(buffer.as_raw().len() / 3 * 4);
            for pixel in buffer.pixels() {
                bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
            bgra
        }
        DynamicImage::ImageRgba8(buffer) => rgba_to_premultiplied_bgra(buffer.as_raw()),
        DynamicImage::ImageLuma8(buffer) => {
            let mut bgra = Vec::with_capacity(buffer.as_raw().len() * 4);
            for &gray in buffer.as_raw() {
                bgra.extend_from_slice(&[gray, gray, gray, 255]);
            }
            bgra
        }
        DynamicImage::ImageLumaA8(buffer) => {
            let mut bgra = Vec::with_capacity(buffer.as_raw().len() * 2);
            for pixel in buffer.as_raw().chunks_exact(2) {
                let alpha = pixel[1] as u16;
                let gray = ((pixel[0] as u16 * alpha) / 255) as u8;
                bgra.extend_from_slice(&[gray, gray, gray, pixel[1]]);
            }
            bgra
        }
        _ => {
            // 16-bit/浮点等少见格式走一次转换兜底
            rgba_to_premultiplied_bgra(image.to_rgba8().as_raw())
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThumbnailSurface {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn load_file_state(path: &Path) -> Result<FileState, String> {
    // 一次读取：既用于类型检测，也用于解码，避免对同一文件 open 两次。
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let kind = detector::detect_file_kind_from_bytes(path, &bytes)?;
    let size = bytes.len() as u64;
    let mut skipped_frames = 0usize;

    let (cache, dimensions) = match &kind {
        FileKind::Svg => {
            let dims = try_parse_svg_dims(&bytes);
            (FileCache::SvgBytes(bytes), dims)
        }
        FileKind::Bitmap(_) => {
            let image = image::load_from_memory(&bytes).map_err(|error| error.to_string())?;
            let dims = Some((image.width(), image.height()));
            (FileCache::Bitmap(image), dims)
        }
        FileKind::Ico => {
            let read = crate::ico_reader::read_frames(&bytes)?;
            skipped_frames = read.skipped;
            let dims = read
                .frames
                .iter()
                .max_by_key(|frame| frame.width.saturating_mul(frame.height))
                .map(|frame| (frame.width, frame.height));
            (FileCache::Ico(read.frames), dims)
        }
    };

    Ok(FileState {
        path: path.to_path_buf(),
        kind,
        size,
        dimensions,
        cache,
        skipped_frames,
    })
}

pub fn render_surface(file_state: &FileState, selected_ico_frame: usize) -> Result<RenderSurface, String> {
    match &file_state.cache {
        FileCache::Bitmap(image) => {
            let width = image.width();
            let height = image.height();
            let bgra = dynamic_image_to_premultiplied_bgra(image);
            Ok(RenderSurface {
                width,
                height,
                rgba: Vec::new(),
                bgra: Some(bgra),
                can_rotate: true,
                frame_count: 1,
                selected_frame: 0,
            })
        }
        FileCache::SvgBytes(bytes) => {
            let (width, height) = file_state
                .dimensions
                .or_else(|| try_parse_svg_dims(bytes))
                .unwrap_or((1024, 1024));
            let (width, height, rgba) = rasterize_svg(bytes, width.max(1), height.max(1))?;
            Ok(RenderSurface {
                width,
                height,
                rgba,
                bgra: None,
                can_rotate: false,
                frame_count: 1,
                selected_frame: 0,
            })
        }
        FileCache::Ico(frames) => {
            let (index, frame) = select_ico_frame(frames, selected_ico_frame)
                .ok_or_else(|| "ICO 不包含可解码的帧".to_string())?;
            Ok(RenderSurface {
                width: frame.width,
                height: frame.height,
                rgba: frame.rgba.clone(),
                bgra: None,
                can_rotate: false,
                frame_count: frames.len(),
                selected_frame: index,
            })
        }
    }
}

pub fn render_thumbnail(path: &Path, size: u32) -> Result<ThumbnailSurface, String> {
    // 一次读取 + 按类型选择快速路径，避免再构造完整 FileState/全量 RGBA。
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let kind = detector::detect_file_kind_from_bytes(path, &bytes)?;
    let size = size.max(1);

    match kind {
        FileKind::Svg => {
            let (svg_w, svg_h) = try_parse_svg_dims(&bytes).unwrap_or((size, size));
            let scale = size as f32 / svg_w.max(svg_h).max(1) as f32;
            let target_w = ((svg_w as f32 * scale).round() as u32).max(1);
            let target_h = ((svg_h as f32 * scale).round() as u32).max(1);
            let (width, height, rgba) = rasterize_svg(&bytes, target_w, target_h)?;
            Ok(ThumbnailSurface {
                width,
                height,
                rgba,
            })
        }
        FileKind::Bitmap(_) => {
            #[cfg(windows)]
            {
                // JPEG：WIC 可在解码阶段按目标尺寸输出，避免全量解码大图
                if bytes.starts_with(b"\xff\xd8\xff") {
                    if let Some(thumb) = crate::wic_thumb::decode_jpeg_scaled(&bytes, size) {
                        return Ok(thumb);
                    }
                }
            }

            let image = image::load_from_memory(&bytes).map_err(|error| error.to_string())?;
            let thumb = image.thumbnail(size, size).to_rgba8();
            Ok(ThumbnailSurface {
                width: thumb.width(),
                height: thumb.height(),
                rgba: thumb.into_raw(),
            })
        }
        FileKind::Ico => {
            let read = crate::ico_reader::read_frames(&bytes)?;
            let (_, frame) = select_best_ico_frame(&read.frames, size)
                .ok_or_else(|| "ICO 不包含可解码的帧".to_string())?;
            let image = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                .ok_or_else(|| "ICO 帧缓冲区无效".to_string())?;
            let thumb = image::DynamicImage::ImageRgba8(image)
                .thumbnail(size, size)
                .to_rgba8();
            Ok(ThumbnailSurface {
                width: thumb.width(),
                height: thumb.height(),
                rgba: thumb.into_raw(),
            })
        }
    }
}

/// 目录扫描结果：文件路径 + 每个文件的失效戳（mtime ^ size）。
/// 失效戳在枚举时顺带取得，供磁盘缩略图缓存做 key，避免再次 stat。
#[derive(Debug, Clone, Default)]
pub struct ScannedDir {
    pub paths: Vec<PathBuf>,
    pub stamps: std::collections::HashMap<PathBuf, u64>,
}

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "ico", "svg", "webp", "gif"];

/// SVG 单次光栅化的最大边长。RGBA + 预乘 BGRA + D2D 位图各占一份内存，
/// 8192px 时峰值可达数百 MB；4096px 在保持清晰度的同时把峰值限制在约 200MB 内。
const SVG_RASTER_MAX_DIM: u32 = 4096;

fn has_image_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| IMAGE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn scan_image_dir_sync(dir: &Path) -> Vec<PathBuf> {
    scan_image_dir_with_stamps(dir).paths
}

/// 枚举目录中的图片文件。
///
/// Windows 上使用 `FindFirstFileExW(FindExInfoBasic + LARGE_FETCH)`：
/// 一次枚举批量拿到名称/大小/时间/属性，避免 `read_dir` + 每文件 `stat`
/// （SMB/UNC 下每个 stat 都是一次网络往返）。
pub fn scan_image_dir_with_stamps(dir: &Path) -> ScannedDir {
    #[cfg(windows)]
    {
        scan_image_dir_windows(dir)
    }
    #[cfg(not(windows))]
    {
        scan_image_dir_fallback(dir)
    }
}

#[cfg(windows)]
fn scan_image_dir_windows(dir: &Path) -> ScannedDir {
    use std::os::windows::ffi::OsStrExt;

    let pattern = dir.join("*");
    let pattern_wide: Vec<u16> = pattern
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern_wide.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut core::ffi::c_void,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let Ok(handle) = handle else {
        return ScannedDir::default();
    };

    let mut scanned = ScannedDir::default();
    loop {
        let is_directory = data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        if !is_directory {
            let name = wide_z_to_string(&data.cFileName);
            if !name.is_empty() && name != "." && name != ".." {
                let path = dir.join(&name);
                if has_image_extension(&path) {
                    let size =
                        ((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64;
                    let stamp = filetime_to_u64(data.ftLastWriteTime) ^ size;
                    scanned.stamps.insert(path.clone(), stamp);
                    scanned.paths.push(path);
                }
            }
        }

        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            break;
        }
    }

    unsafe {
        let _ = FindClose(handle);
    }
    scanned.paths.sort();
    scanned
}

#[cfg(windows)]
fn wide_z_to_string(buffer: &[u16]) -> String {
    let len = buffer
        .iter()
        .position(|&value| value == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

#[cfg(windows)]
fn filetime_to_u64(time: FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}

#[cfg(not(windows))]
fn scan_image_dir_fallback(dir: &Path) -> ScannedDir {
    use std::time::UNIX_EPOCH;

    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return ScannedDir::default();
    };

    let mut scanned = ScannedDir::default();
    for entry in read_dir.filter_map(|entry| entry.ok()) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        if !has_image_extension(&path) {
            continue;
        }
        let stamp = entry
            .metadata()
            .ok()
            .and_then(|metadata| {
                let mtime = metadata
                    .modified()
                    .ok()?
                    .duration_since(UNIX_EPOCH)
                    .ok()?
                    .as_nanos() as u64;
                Some(mtime ^ metadata.len())
            })
            .unwrap_or(0);
        scanned.stamps.insert(path.clone(), stamp);
        scanned.paths.push(path);
    }
    scanned.paths.sort();
    scanned
}

pub fn try_parse_svg_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    let options = usvg::Options::default();
    if let Ok(tree) = usvg::Tree::from_data(bytes, &options) {
        let size = tree.size();
        let width = size.width() as u32;
        let height = size.height() as u32;
        if width > 0 && height > 0 {
            return Some((width, height));
        }
    }

    // usvg 失败时的轻量兜底：只扫描根 <svg> 标签的 width/height/viewBox，
    // 不做完整 XML 解析（替代 xmltree 小库）。
    std::str::from_utf8(bytes)
        .ok()
        .and_then(parse_svg_dims_fallback)
}

/// 从 SVG 文本的根 `<svg ...>` 标签提取尺寸；仅处理属性，不解析 XML 结构。
fn parse_svg_dims_fallback(text: &str) -> Option<(u32, u32)> {
    // 只用 ASCII 折叠大小写：to_ascii_lowercase 不改变任何非 ASCII 字节的长度，
    // 因此 lower 中的字节偏移可以直接用于原始 text（to_lowercase 会改变 UTF-8
    // 字节长度，用它算偏移会切到字符中间并 panic）。
    let lower = text.to_ascii_lowercase();
    let start = lower.find("<svg")?;
    let tag_end = lower[start..].find('>')? + start;
    let tag = text.get(start..=tag_end)?;

    let width = extract_attribute(tag, "width").and_then(parse_length);
    let height = extract_attribute(tag, "height").and_then(parse_length);
    if let (Some(width), Some(height)) = (width, height) {
        if width > 0.0 && height > 0.0 {
            return Some((width.round() as u32, height.round() as u32));
        }
    }

    let view_box = extract_attribute(tag, "viewbox")?;
    let parts: Vec<&str> = view_box
        .split(|ch: char| ch.is_whitespace() || ch == ',')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() == 4 {
        let width = parts[2].parse::<f32>().ok()?;
        let height = parts[3].parse::<f32>().ok()?;
        if width > 0.0 && height > 0.0 {
            return Some((width.round() as u32, height.round() as u32));
        }
    }

    None
}

/// 在标签文本中查找 `name="value"` / `name='value'`（大小写不敏感）。
/// 要求属性名前面是空白，避免把 `stroke-width` 误认成 `width`。
fn extract_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    // 同上：只折叠 ASCII，保证偏移与原始 tag 一一对应。
    let lower = tag.to_ascii_lowercase();
    let mut search_from = 0;

    while let Some(offset) = lower[search_from..].find(name) {
        let position = search_from + offset;
        let before = lower[..position].chars().last();
        let at_boundary = before.map(|ch| ch.is_whitespace()).unwrap_or(true);
        if !at_boundary {
            search_from = position + name.len();
            continue;
        }

        let after = tag.get(position + name.len()..)?.trim_start();
        if let Some(rest) = after.strip_prefix('=') {
            let rest = rest.trim_start();
            let quote = rest.chars().next()?;
            if quote == '"' || quote == '\'' {
                let value_start = quote.len_utf8();
                let value = &rest[value_start..];
                if let Some(end) = value.find(quote) {
                    return Some(&value[..end]);
                }
            }
        }

        search_from = position + name.len();
    }

    None
}

fn parse_length(text: &str) -> Option<f32> {
    let numeric: String = text
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '.' || *ch == '-')
        .collect();
    numeric.parse::<f32>().ok()
}

fn rasterize_svg(bytes: &[u8], target_w: u32, target_h: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_data(bytes, &options).map_err(|error| error.to_string())?;
    let source_w = tree.size().width().max(1.0);
    let source_h = tree.size().height().max(1.0);
    let scale = (target_w as f32 / source_w)
        .min(target_h as f32 / source_h)
        .max(0.0001);
    let width = ((source_w * scale).round() as u32).max(1);
    let height = ((source_h * scale).round() as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| "无法分配 SVG 像素缓冲区".to_string())?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Ok((width, height, pixmap.take()))
}

fn select_ico_frame(frames: &[IcoFrame], selected_ico_frame: usize) -> Option<(usize, &IcoFrame)> {
    if frames.is_empty() {
        return None;
    }
    if let Some(frame) = frames.get(selected_ico_frame) {
        return Some((selected_ico_frame, frame));
    }
    let index = frames
        .iter()
        .enumerate()
        .max_by_key(|(_, frame)| frame.width.saturating_mul(frame.height))
        .map(|(index, _)| index)?;
    Some((index, &frames[index]))
}

fn select_best_ico_frame(frames: &[IcoFrame], preferred_size: u32) -> Option<(usize, &IcoFrame)> {
    frames
        .iter()
        .enumerate()
        .min_by_key(|(_, frame)| frame.width.abs_diff(preferred_size) + frame.height.abs_diff(preferred_size))
        .or_else(|| select_ico_frame(frames, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_viewbox_dimensions_are_detected() {
        let svg = br#"<svg viewBox="0 0 320 200" xmlns="http://www.w3.org/2000/svg"></svg>"#;
        assert_eq!(try_parse_svg_dims(svg), Some((320, 200)));
    }

    #[test]
    fn svg_dims_fallback_parses_attributes() {
        assert_eq!(
            parse_svg_dims_fallback(r#"<svg width="320" height="200"></svg>"#),
            Some((320, 200))
        );
        assert_eq!(
            parse_svg_dims_fallback(r#"<svg width='10px' height='20px'></svg>"#),
            Some((10, 20))
        );
        assert_eq!(
            parse_svg_dims_fallback(r#"<svg viewBox="0 0 64 48"></svg>"#),
            Some((64, 48))
        );
        // stroke-width 不应被当成 width
        assert_eq!(
            parse_svg_dims_fallback(r#"<svg stroke-width="4"></svg>"#),
            None
        );
    }

    #[test]
    fn svg_dims_fallback_is_unicode_safe() {
        // 根标签内含非 ASCII 字符时，小写化副本的字节偏移不能用于切片原始文本。
        // 这两个用例在旧实现上会 panic（end byte index 不是 char boundary）。
        assert_eq!(
            parse_svg_dims_fallback("<svg data-foo=\"İ\" width=\"320\" height=\"200\">x</svg>"),
            Some((320, 200))
        );
        assert_eq!(
            parse_svg_dims_fallback("<svg data-foo=\"İ\" width=\"0\" height=\"0\">İ</svg>"),
            None
        );
        // 非 ASCII 字符在 <svg> 之前时同样不应错位
        assert_eq!(
            parse_svg_dims_fallback("<!-- İ --><svg width=\"64\" height=\"48\"></svg>"),
            Some((64, 48))
        );
        // 通过公开 API 走一遍（含 usvg 失败/尺寸为 0 的兜底路径）
        assert_eq!(
            try_parse_svg_dims("<svg data-foo=\"Å\" width=\"0\" height=\"0\">İ</svg>".as_bytes()),
            None
        );
    }

    #[test]
    fn select_ico_frame_falls_back_to_largest() {
        let small = IcoFrame::new(16, 16, vec![255; 16 * 16 * 4]);
        let large = IcoFrame::new(64, 64, vec![255; 64 * 64 * 4]);
        let frames = vec![small, large.clone()];
        let (index, frame) = select_ico_frame(&frames, 99).expect("frame");
        assert_eq!(index, 1);
        assert_eq!(frame.width, large.width);
    }

    #[test]
    fn dynamic_image_converts_directly_to_premultiplied_bgra() {
        let rgb = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1,
            1,
            image::Rgb([255, 0, 0]),
        ));
        assert_eq!(
            dynamic_image_to_premultiplied_bgra(&rgb),
            vec![0, 0, 255, 255]
        );

        let rgba = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([255, 0, 0, 128]),
        ));
        assert_eq!(
            dynamic_image_to_premultiplied_bgra(&rgba),
            vec![0, 0, 128, 128]
        );
    }

    #[test]
    fn svg_view_raster_follows_zoom() {
        let svg = br#"<svg width="100" height="100" xmlns="http://www.w3.org/2000/svg"/>"#;
        let state = FileState {
            path: PathBuf::from("x.svg"),
            kind: FileKind::Svg,
            size: 0,
            dimensions: Some((100, 100)),
            cache: FileCache::SvgBytes(svg.to_vec()),
            skipped_frames: 0,
        };
        // 5x 缩放应按 5 倍分辨率光栅化（旧实现钳在 4 倍，放大后偏糊）
        let surface = render_surface_for_view(&state, 0, 800, 600, 5.0).expect("surface");
        assert_eq!((surface.width, surface.height), (500, 500));
    }

    #[test]
    fn bitmap_surface_avoids_rgba_intermediate() {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            2,
            2,
            image::Rgb([10, 20, 30]),
        ));
        let state = FileState {
            path: PathBuf::from("x.png"),
            kind: FileKind::Bitmap(crate::state::BitmapFormat::Png),
            size: 0,
            dimensions: Some((2, 2)),
            cache: FileCache::Bitmap(image),
            skipped_frames: 0,
        };
        let surface = render_surface(&state, 0).expect("surface");
        assert!(surface.rgba.is_empty());
        assert_eq!(surface.bgra.expect("bgra").len(), 2 * 2 * 4);
    }

    #[test]
    fn gif_decodes_first_frame_as_bitmap() {
        // 生成两帧动图，验证查看器只取首帧（GIF 不做动画播放）
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("animated.gif");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut encoder = image::codecs::gif::GifEncoder::new(file);
            let first = image::RgbaImage::from_pixel(3, 2, image::Rgba([255, 0, 0, 255]));
            let second = image::RgbaImage::from_pixel(3, 2, image::Rgba([0, 0, 255, 255]));
            encoder.encode_frame(image::Frame::new(first)).unwrap();
            encoder.encode_frame(image::Frame::new(second)).unwrap();
        }

        let state = load_file_state(&path).expect("GIF decode");
        assert_eq!(
            state.kind,
            FileKind::Bitmap(crate::state::BitmapFormat::Gif)
        );
        match &state.cache {
            FileCache::Bitmap(image) => {
                assert_eq!((image.width(), image.height()), (3, 2));
                let first_pixel = image.to_rgba8().get_pixel(0, 0).0;
                assert_eq!(first_pixel, [255, 0, 0, 255], "应显示第一帧");
            }
            other => panic!("GIF 应解码为位图缓存，实际为 {other:?}"),
        }
    }
}

pub fn render_surface_for_view(
    file_state: &FileState,
    selected_ico_frame: usize,
    _viewport_w: u32,
    _viewport_h: u32,
    zoom: f32,
) -> Result<RenderSurface, String> {
    match &file_state.cache {
        FileCache::SvgBytes(bytes) => {
            let (base_w, base_h) = file_state
                .dimensions
                .or_else(|| try_parse_svg_dims(bytes))
                .unwrap_or((1024, 1024));
            // 与 ViewTransform::ZOOM_MAX(5.0) 对齐：旧实现钳在 4.0，500% 时
            // 位图只有 4 倍分辨率再被拉伸，画面偏糊。
            // 同时不再把两维都放大到视口尺寸——显示尺寸是 base*zoom，
            // 按视口光栅化只会白白分配像素。
            let scale = zoom.max(1.0);
            let target_w = ((base_w as f32 * scale).round() as u32)
                .max(1)
                .min(SVG_RASTER_MAX_DIM);
            let target_h = ((base_h as f32 * scale).round() as u32)
                .max(1)
                .min(SVG_RASTER_MAX_DIM);
            let (width, height, rgba) = rasterize_svg(bytes, target_w, target_h)?;
            Ok(RenderSurface {
                width,
                height,
                rgba,
                bgra: None,
                can_rotate: false,
                frame_count: 1,
                selected_frame: 0,
            })
        }
        _ => render_surface(file_state, selected_ico_frame),
    }
}