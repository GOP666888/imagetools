//! 文件类型检测模块
//! 优先使用 magic bytes（自实现，未依赖 infer），SVG 回退到 XML 头部检测

use std::path::Path;

use crate::state::file::{BitmapFormat, FileKind};

/// 按 magic bytes 或后缀检测文件类型
pub fn detect_file_kind(path: &Path) -> Result<FileKind, String> {
    let bytes = read_header(path).map_err(|e| e.to_string())?;
    detect_file_kind_from_bytes(path, &bytes)
}

/// 从已读取的字节（至少前 512 字节，可传完整文件内容）检测类型。
///
/// `load_file_state` 用它在一次 `fs::read` 之后完成检测，避免对同一文件
/// 打开两次（SMB/UNC 下每次 open 都是一次网络往返）。
pub fn detect_file_kind_from_bytes(path: &Path, bytes: &[u8]) -> Result<FileKind, String> {
    if bytes.is_empty() {
        return Err(format!("文件为空: {}", path.display()));
    }

    let header = &bytes[..bytes.len().min(512)];

    if let Some(kind) = detect_by_magic(header) {
        return Ok(kind);
    }

    // SVG 是 XML 文本，magic bytes 不够用，检查头部文本
    if is_svg_bytes(header) {
        return Ok(FileKind::Svg);
    }

    // 按后缀最后兜底
    detect_by_extension(path)
}

/// 读取文件开头最多 512 字节
fn read_header(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path)
        .map_err(|e| format!("无法打开文件 {}: {}", path.display(), e))?;
    let mut buf = Vec::with_capacity(512);
    // 单次 read() 可能读不满，take(512) + read_to_end 保证尽量读满
    file.take(512)
        .read_to_end(&mut buf)
        .map_err(|e| e.to_string())?;
    Ok(buf)
}

/// 使用文件头签名识别常见位图格式（替代 `infer` 小库）
fn detect_by_magic(header: &[u8]) -> Option<FileKind> {
    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if header.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(FileKind::Bitmap(BitmapFormat::Png));
    }

    // JPEG: FF D8 FF
    if header.starts_with(b"\xff\xd8\xff") {
        return Some(FileKind::Bitmap(BitmapFormat::Jpg));
    }

    // BMP: "BM"
    if header.starts_with(b"BM") {
        return Some(FileKind::Bitmap(BitmapFormat::Bmp));
    }

    // ICO: 00 00 01 00（CUR 为 00 00 02 00，暂不支持）
    if header.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some(FileKind::Ico);
    }

    // WebP: RIFF????WEBP
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return Some(FileKind::Bitmap(BitmapFormat::Webp));
    }

    // GIF: "GIF87a" / "GIF89a"（仅解码首帧）
    if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        return Some(FileKind::Bitmap(BitmapFormat::Gif));
    }

    None
}

/// 检查字节流是否像 SVG（`<svg` 后必须跟空白、`>` 或命名空间冒号）
fn is_svg_bytes(header: &[u8]) -> bool {
    // 去掉 BOM
    let trimmed = header.strip_prefix(b"\xef\xbb\xbf").unwrap_or(header);
    // 仅匹配 `<svg` 标签起始，避免 `<svgfoo>` 或普通 XML 文本误判
    let lower = String::from_utf8_lossy(trimmed).to_lowercase();
    let Some(pos) = lower.find("<svg") else {
        return false;
    };
    match lower.as_bytes().get(pos + 4) {
        None => true,
        Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n') | Some(b'>') | Some(b':') => true,
        _ => false,
    }
}

/// 仅靠文件后缀识别（最后兜底）
fn detect_by_extension(path: &Path) -> Result<FileKind, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase);

    match ext.as_deref() {
        Some("svg")           => Ok(FileKind::Svg),
        Some("ico")           => Ok(FileKind::Ico),
        Some("png")           => Ok(FileKind::Bitmap(BitmapFormat::Png)),
        Some("jpg") | Some("jpeg") => Ok(FileKind::Bitmap(BitmapFormat::Jpg)),
        Some("bmp")           => Ok(FileKind::Bitmap(BitmapFormat::Bmp)),
        Some("webp")          => Ok(FileKind::Bitmap(BitmapFormat::Webp)),
        Some("gif")           => Ok(FileKind::Bitmap(BitmapFormat::Gif)),
        _ => Err(format!(
            "不支持的文件后缀: {:?}",
            path.extension().unwrap_or_default()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn tmp_with(content: &[u8], suffix: &str) -> NamedTempFile {
        let mut f = tempfile::Builder::new()
            .suffix(suffix)
            .tempfile()
            .unwrap();
        f.write_all(content).unwrap();
        f.flush().unwrap();
        f
    }

    #[test]
    fn detect_png_by_magic() {
        // PNG magic: \x89PNG\r\n\x1a\n
        let png_magic = b"\x89PNG\r\n\x1a\n\x00";
        let f = tmp_with(png_magic, ".dat"); // 后缀故意不对
        let kind = detect_file_kind(f.path()).unwrap();
        assert_eq!(kind, FileKind::Bitmap(BitmapFormat::Png));
    }

    #[test]
    fn detect_jpeg_by_magic() {
        let jpeg_magic = b"\xff\xd8\xff\xe0\x00\x10JFIF";
        let f = tmp_with(jpeg_magic, ".dat");
        let kind = detect_file_kind(f.path()).unwrap();
        assert_eq!(kind, FileKind::Bitmap(BitmapFormat::Jpg));
    }

    #[test]
    fn detect_bmp_by_magic() {
        let bmp_magic = b"BM\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
        let f = tmp_with(bmp_magic, ".dat");
        let kind = detect_file_kind(f.path()).unwrap();
        assert_eq!(kind, FileKind::Bitmap(BitmapFormat::Bmp));
    }

    #[test]
    fn detect_gif_by_magic() {
        let gif_magic = b"GIF89a\x01\x00\x01\x00";
        let f = tmp_with(gif_magic, ".dat");
        let kind = detect_file_kind(f.path()).unwrap();
        assert_eq!(kind, FileKind::Bitmap(BitmapFormat::Gif));
    }

    #[test]
    fn detect_svg_by_content() {
        let svg_bytes = b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
        let f = tmp_with(svg_bytes, ".dat");
        let kind = detect_file_kind(f.path()).unwrap();
        assert_eq!(kind, FileKind::Svg);
    }

    #[test]
    fn detect_by_ext_fallback() {
        // 非空、magic 与 SVG 内容都不匹配时，才按后缀兜底
        let f = tmp_with(b"not a known image format", ".svg");
        let kind = detect_file_kind(f.path()).unwrap();
        assert_eq!(kind, FileKind::Svg);
    }

    #[test]
    fn empty_file_is_rejected() {
        let f = tmp_with(b"", ".png");
        assert!(detect_file_kind(f.path()).is_err());
    }

    #[test]
    fn svg_like_prefix_is_not_false_positive() {
        let f = tmp_with(b"<svgfoo>hello</svgfoo>", ".dat");
        assert!(detect_file_kind(f.path()).is_err());
    }

    #[test]
    fn detect_from_bytes_avoids_second_open() {
        let png = b"\x89PNG\r\n\x1a\n\x00";
        assert_eq!(
            detect_file_kind_from_bytes(Path::new("x.dat"), png).unwrap(),
            FileKind::Bitmap(BitmapFormat::Png)
        );
        assert!(detect_file_kind_from_bytes(Path::new("x.png"), b"").is_err());
    }

    #[test]
    fn unsupported_ext_returns_err() {
        let f = tmp_with(b"random data", ".xyz");
        let result = detect_file_kind(f.path());
        assert!(result.is_err());
    }
}
