/// 查看器共用缩放状态
#[derive(Debug, Clone)]
pub struct ViewTransform {
    /// 缩放比例（1.0 = 原始大小）
    pub zoom: f32,
    /// X 偏移（像素）
    pub offset_x: f32,
    /// Y 偏移（像素）
    pub offset_y: f32,
}

impl Default for ViewTransform {
    fn default() -> Self {
        Self { zoom: 1.0, offset_x: 0.0, offset_y: 0.0 }
    }
}

impl ViewTransform {
    // 缩放范围 10% ~ 500%（整数百分比步进 5pp）
    pub const ZOOM_MIN: f32 = 0.10;
    pub const ZOOM_MAX: f32 = 5.00;
    pub const ZOOM_STEP_PCT: u32 = 5; // 每次按键/滚轮加5个百分点

    pub fn zoom_in(&mut self) {
        // 先转为整数百分比再加，避免浮点累积误差
        let pct = (self.zoom * 100.0).round() as u32;
        let new_pct = (pct + Self::ZOOM_STEP_PCT).min((Self::ZOOM_MAX * 100.0) as u32);
        self.zoom = new_pct as f32 / 100.0;
    }

    pub fn zoom_out(&mut self) {
        let pct = (self.zoom * 100.0).round() as u32;
        let new_pct = pct.saturating_sub(Self::ZOOM_STEP_PCT).max((Self::ZOOM_MIN * 100.0) as u32);
        self.zoom = new_pct as f32 / 100.0;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// 适合窗口（给定图像尺寸和画布尺寸）
    pub fn fit_to(&mut self, img_w: u32, img_h: u32, canvas_w: f32, canvas_h: f32) {
        if img_w == 0 || img_h == 0 || canvas_w <= 0.0 || canvas_h <= 0.0 {
            return;
        }
        let scale_x = canvas_w / img_w as f32;
        let scale_y = canvas_h / img_h as f32;
        // 如果图片小于容器，则保持 1.0 (居中逻辑在渲染层处理)
        // 如果图片大于容器，则按比例缩小
        if img_w as f32 <= canvas_w && img_h as f32 <= canvas_h {
            self.zoom = 1.0;
        } else {
            // 超大图放入小画布时，缩放下限仍受 ZOOM_MIN 约束，
            // 避免出现 1% 之类低于允许范围的缩放值。
            self.zoom = scale_x.min(scale_y).min(Self::ZOOM_MAX).max(Self::ZOOM_MIN);
        }
        self.offset_x = 0.0;
        self.offset_y = 0.0;
    }

    /// 编辑模式默认缩放行为：
    ///
    /// * 如果图像本身小于或等于画布，则使用 1.0（原始大小）；
    /// * 否则按最长边缩放以适应画布（与 `fit_to` 相同的比例逻辑）。
    pub fn zoom_default_or_fit(
        &mut self,
        img_w: u32,
        img_h: u32,
        canvas_w: f32,
        canvas_h: f32,
    ) {
        if img_w == 0 || img_h == 0 || canvas_w <= 0.0 || canvas_h <= 0.0 {
            return;
        }
        // 当图像完全小于画布时保持原始大小
        if img_w as f32 <= canvas_w && img_h as f32 <= canvas_h {
            self.zoom = 1.0;
        } else {
            // 否则与 fit_to 相同的逻辑
            let scale_x = canvas_w / img_w as f32;
            let scale_y = canvas_h / img_h as f32;
            self.zoom = scale_x.min(scale_y).min(Self::ZOOM_MAX);
        }
        self.offset_x = 0.0;
        self.offset_y = 0.0;
    }

    /// 将平移偏移量限制在图像边界内，防止平移超出可见范围
    pub fn clamp_offset(&mut self, img_w: f32, img_h: f32, canvas_w: f32, canvas_h: f32) {
        let content_w = img_w * self.zoom;
        let content_h = img_h * self.zoom;
        let max_x = ((content_w - canvas_w) / 2.0).max(0.0);
        let max_y = ((content_h - canvas_h) / 2.0).max(0.0);
        self.offset_x = self.offset_x.clamp(-max_x, max_x);
        self.offset_y = self.offset_y.clamp(-max_y, max_y);
    }

    /// 返回当前缩放的整数百分比（例：1.0 → 100, 0.5 → 50）
    pub fn zoom_percent(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }
}

/// 查看器背景样式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewBackground {
    #[default]
    Default,      // 默认（深色模式深灰/浅色模式纯白）
    Checkerboard, // 棋盘格
    White,        // 纯白
    Black,        // 纯黑
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_in_capped() {
        let mut t = ViewTransform::default();
        for _ in 0..100 {
            t.zoom_in();
        }
        // 上限 500%
        assert!((t.zoom - 5.0).abs() < 0.001, "zoom={}", t.zoom);
    }

    #[test]
    fn zoom_out_capped() {
        let mut t = ViewTransform::default();
        for _ in 0..100 {
            t.zoom_out();
        }
        // 下限 10%
        assert!((t.zoom - 0.10).abs() < 0.001, "zoom={}", t.zoom);
    }

    #[test]
    fn zoom_step_is_5pp() {
        let mut t = ViewTransform::default(); // zoom=1.0 = 100%
        t.zoom_in();
        assert!((t.zoom - 1.05).abs() < 0.001, "expected 105%, got {}", t.zoom);
        t.zoom_out();
        t.zoom_out();
        assert!((t.zoom - 0.95).abs() < 0.001, "expected 95%, got {}", t.zoom);
    }

    #[test]
    fn fit_to_scales_correctly() {
        let mut t = ViewTransform::default();
        // 图像小于画布：保持原始大小 1.0（不再放大）
        t.fit_to(200, 100, 400.0, 400.0);
        assert!((t.zoom - 1.0).abs() < 0.001, "zoom={}", t.zoom);

        // 图像大于画布：按比例缩小
        t.fit_to(800, 600, 400.0, 400.0);
        assert!((t.zoom - 0.5).abs() < 0.001, "zoom={}", t.zoom);
    }

    #[test]
    fn fit_to_clamps_to_zoom_min() {
        let mut t = ViewTransform::default();
        // 超大图放入小画布：理论缩放 0.02，必须被 ZOOM_MIN(0.10) 兜底
        t.fit_to(20_000, 20_000, 400.0, 400.0);
        assert!(
            (t.zoom - ViewTransform::ZOOM_MIN).abs() < 0.001,
            "zoom={}",
            t.zoom
        );
    }

    #[test]
    fn zoom_default_or_fit_keeps_small_images() {
        let mut t = ViewTransform::default();
        // image smaller than canvas → 1.0
        t.zoom_default_or_fit(100, 50, 400.0, 400.0);
        assert!((t.zoom - 1.0).abs() < 0.001);
        // image larger → fall back to fit_to behavior
        t.zoom_default_or_fit(800, 600, 400.0, 300.0);
        let expected = (400.0f32 / 800.0).min(300.0 / 600.0);
        assert!((t.zoom - expected).abs() < 0.001);
    }
}
