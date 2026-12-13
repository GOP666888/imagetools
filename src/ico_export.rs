//! 多尺寸 ICO 导出。
//!
//! 写入使用 `image` crate（image-rs 组织）自带的 `IcoEncoder::encode_images`：
//! 原生支持多帧、PNG 压缩条目，256 尺寸自动写目录宽/高字节 0。
//! 非正方形源图采用 letterbox（等比缩放 + 透明画布居中），不会压扁。

use std::path::Path;

use image::{
    codecs::ico::{IcoEncoder, IcoFrame},
    DynamicImage, ExtendedColorType, Rgba, RgbaImage,
};

/// 可选的 ICO 尺寸集合（与主流工具一致）。
pub const ICO_SIZES: &[u32] = &[16, 24, 32, 48, 64, 96, 128, 256];

/// 默认导出尺寸（覆盖小图标与大图标）。
pub const DEFAULT_ICO_SIZES: &[u32] = &[16, 32, 48, 256];

/// 等比缩放到 `size×size` 透明画布（letterbox，绝不压扁）。
pub fn fit_into_square(source: &DynamicImage, size: u32) -> RgbaImage {
    let size = size.clamp(1, 256);
    let (width, height) = (source.width().max(1), source.height().max(1));
    let scale = size as f32 / width.max(height) as f32;

    let scaled_width = ((width as f32 * scale).round() as u32)
        .max(1)
        .min(size);
    let scaled_height = ((height as f32 * scale).round() as u32)
        .max(1)
        .min(size);

    let resized = source
        .resize_exact(scaled_width, scaled_height, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let mut canvas = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    image::imageops::overlay(
        &mut canvas,
        &resized,
        ((size - scaled_width) / 2) as i64,
        ((size - scaled_height) / 2) as i64,
    );
    canvas
}

/// 源图最长边是否小于目标尺寸（会触发放大，可能失真）。
pub fn would_upscale(source: &DynamicImage, target: u32) -> bool {
    source.width().max(source.height()) < target
}

/// 写入包含多个尺寸的 `.ico`。
pub fn write_multi_size_ico(
    path: &Path,
    source: &DynamicImage,
    sizes: &[u32],
) -> Result<(), String> {
    let mut sizes: Vec<u32> = sizes
        .iter()
        .copied()
        .filter(|size| (1..=256).contains(size))
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty() {
        return Err("未选择任何 ICO 尺寸".to_string());
    }

    let mut frames = Vec::with_capacity(sizes.len());
    for size in sizes {
        let square = fit_into_square(source, size);
        let frame = IcoFrame::as_png(square.as_raw(), size, size, ExtendedColorType::Rgba8)
            .map_err(|error| format!("编码 {size}x{size} 失败: {error}"))?;
        frames.push(frame);
    }

    let file = std::fs::File::create(path)
        .map_err(|error| format!("无法创建 {}: {error}", path.display()))?;
    IcoEncoder::new(std::io::BufWriter::new(file))
        .encode_images(&frames)
        .map_err(|error| format!("写入 ICO 失败: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            width,
            height,
            Rgba([10, 120, 200, 255]),
        ))
    }

    #[test]
    fn letterbox_keeps_aspect_ratio() {
        let canvas = fit_into_square(&sample(32, 16), 16);
        assert_eq!((canvas.width(), canvas.height()), (16, 16));
        // 上下各留 4px 透明
        assert_eq!(canvas.get_pixel(8, 0)[3], 0);
        assert_eq!(canvas.get_pixel(8, 15)[3], 0);
        assert!(canvas.get_pixel(8, 8)[3] > 0);
    }

    #[test]
    fn square_source_has_no_padding() {
        let canvas = fit_into_square(&sample(8, 8), 16);
        assert_eq!((canvas.width(), canvas.height()), (16, 16));
        assert!(canvas.get_pixel(0, 0)[3] > 0);
        assert!(canvas.get_pixel(15, 15)[3] > 0);
    }

    #[test]
    fn writes_valid_multi_size_icondir() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("out.ico");
        write_multi_size_ico(&path, &sample(64, 64), &[16, 32, 48, 256]).unwrap();

        let bytes = std::fs::read(&path).unwrap();
        // ICONDIR: reserved=0, type=1, count=4
        assert_eq!(&bytes[0..6], &[0, 0, 1, 0, 4, 0]);

        // 目录项：每项 16 字节，宽度/高度为 0 表示 256
        let sizes: Vec<u8> = (0..4).map(|index| bytes[6 + index * 16]).collect();
        assert_eq!(sizes, vec![16, 32, 48, 0]);

        // 256 尺寸的高度字节也应为 0
        assert_eq!(bytes[6 + 3 * 16 + 1], 0);

        // image crate 的 ICO 解码器能读回最大帧
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (256, 256));
    }

    #[test]
    fn rejects_empty_size_list() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("out.ico");
        assert!(write_multi_size_ico(&path, &sample(8, 8), &[]).is_err());
        assert!(write_multi_size_ico(&path, &sample(8, 8), &[0, 300]).is_err());
    }

    #[test]
    fn detects_upscale() {
        assert!(would_upscale(&sample(8, 8), 256));
        assert!(!would_upscale(&sample(512, 512), 256));
    }
}
