/// 缩略图显示尺寸
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThumbnailSize {
    Small, // 64 px
    #[default]
    Medium, // 128 px
    Large, // 200 px
}

impl ThumbnailSize {
    pub fn pixels(self) -> u32 {
        match self {
            ThumbnailSize::Small => 64,
            ThumbnailSize::Medium => 128,
            ThumbnailSize::Large => 200,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThumbnailSize::Small => "小",
            ThumbnailSize::Medium => "中",
            ThumbnailSize::Large => "大",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_sizes_and_labels() {
        assert_eq!(ThumbnailSize::Small.pixels(), 64);
        assert_eq!(ThumbnailSize::Medium.pixels(), 128);
        assert_eq!(ThumbnailSize::Large.pixels(), 200);
        assert_eq!(ThumbnailSize::Medium.label(), "中");
        assert_eq!(ThumbnailSize::default(), ThumbnailSize::Medium);
    }
}
