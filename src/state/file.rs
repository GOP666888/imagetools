use std::path::PathBuf;

/// 支持的文件格式
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    Svg,
    Ico,
    Bitmap(BitmapFormat),
}

impl FileKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            FileKind::Svg => "SVG",
            FileKind::Ico => "ICO",
            FileKind::Bitmap(BitmapFormat::Png)  => "PNG",
            FileKind::Bitmap(BitmapFormat::Jpg)  => "JPEG",
            FileKind::Bitmap(BitmapFormat::Bmp)  => "BMP",
            FileKind::Bitmap(BitmapFormat::Webp) => "WebP",
            FileKind::Bitmap(BitmapFormat::Gif)  => "GIF",
        }
    }

    pub fn is_bitmap(&self) -> bool {
        matches!(self, FileKind::Bitmap(_))
    }
}

/// 位图子格式
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitmapFormat {
    Png,
    Jpg,
    Bmp,
    Webp,
    Gif,
}

impl BitmapFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            BitmapFormat::Png  => "png",
            BitmapFormat::Jpg  => "jpg",
            BitmapFormat::Bmp  => "bmp",
            BitmapFormat::Webp => "webp",
            BitmapFormat::Gif  => "gif",
        }
    }
}

/// ICO 帧（单个尺寸的像素数据）
#[derive(Debug, Clone)]
pub struct IcoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl IcoFrame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self { width, height, rgba }
    }
}

/// 解码后的文件缓存
#[derive(Clone)]
pub enum FileCache {
    Bitmap(image::DynamicImage),
    SvgBytes(Vec<u8>),
    Ico(Vec<IcoFrame>),
}

impl std::fmt::Debug for FileCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileCache::Bitmap(img) => write!(
                f,
                "Bitmap({}x{})",
                img.width(),
                img.height()
            ),
            FileCache::SvgBytes(b) => write!(f, "SvgBytes({} bytes)", b.len()),
            FileCache::Ico(frames) => write!(f, "Ico({} frames)", frames.len()),
        }
    }
}

/// 当前打开的文件状态
#[derive(Debug)]
#[derive(Clone)]
pub struct FileState {
    pub path: PathBuf,
    pub kind: FileKind,
    pub size: u64,
    pub dimensions: Option<(u32, u32)>,
    pub cache: FileCache,
    /// 解码失败而被跳过的帧数（目前仅 ICO 多帧可能出现）
    pub skipped_frames: usize,
}

impl FileState {
    pub fn filename(&self) -> &str {
        self.path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
    }

    /// 返回可读的文件信息字符串
    pub fn info_string(&self) -> String {
        let dim_str = match &self.dimensions {
            Some((w, h)) => format!("{}×{}", w, h),
            None => "?".to_string(),
        };
        let size_str = if self.size < 1024 {
            format!("{} B", self.size)
        } else if self.size < 1024 * 1024 {
            format!("{:.1} KB", self.size as f64 / 1024.0)
        } else {
            format!("{:.1} MB", self.size as f64 / (1024.0 * 1024.0))
        };
        format!("{} | {} | {}", self.kind.display_name(), dim_str, size_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_kind_display_names() {
        assert_eq!(FileKind::Svg.display_name(), "SVG");
        assert_eq!(FileKind::Ico.display_name(), "ICO");
        assert_eq!(FileKind::Bitmap(BitmapFormat::Png).display_name(), "PNG");
        assert_eq!(FileKind::Bitmap(BitmapFormat::Jpg).display_name(), "JPEG");
        assert_eq!(FileKind::Bitmap(BitmapFormat::Bmp).display_name(), "BMP");
        assert_eq!(FileKind::Bitmap(BitmapFormat::Webp).display_name(), "WebP");
        assert_eq!(FileKind::Bitmap(BitmapFormat::Gif).display_name(), "GIF");
    }

    #[test]
    fn bitmap_format_extensions() {
        assert_eq!(BitmapFormat::Png.extension(), "png");
        assert_eq!(BitmapFormat::Jpg.extension(), "jpg");
        assert_eq!(BitmapFormat::Bmp.extension(), "bmp");
        assert_eq!(BitmapFormat::Webp.extension(), "webp");
        assert_eq!(BitmapFormat::Gif.extension(), "gif");
    }

    #[test]
    fn file_kind_is_bitmap() {
        assert!(FileKind::Bitmap(BitmapFormat::Png).is_bitmap());
        assert!(!FileKind::Svg.is_bitmap());
        assert!(!FileKind::Ico.is_bitmap());
    }

    #[test]
    fn ico_frame_construction() {
        let frame = IcoFrame::new(16, 16, vec![0u8; 16 * 16 * 4]);
        assert_eq!(frame.width, 16);
        assert_eq!(frame.height, 16);
        assert_eq!(frame.rgba.len(), 1024);
    }
}
