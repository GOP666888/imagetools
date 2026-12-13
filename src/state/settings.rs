use std::path::{Path, PathBuf};

const APP_ORG: &str = "svgtools";
const APP_NAME: &str = "imageviewer";

/// 主题选择
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub enum ThemeChoice {
    Light,
    #[default]
    Dark,
}

impl ThemeChoice {
    pub fn toggle(&self) -> Self {
        match self {
            ThemeChoice::Light => ThemeChoice::Dark,
            ThemeChoice::Dark => ThemeChoice::Light,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ThemeChoice::Light => "[亮色]",
            ThemeChoice::Dark => "[暗色]",
        }
    }
}

/// 持久化设置（保存至 %APPDATA%\svgtools\imageviewer\config\settings.json）
///
/// 旧版本中的 `file_panel_visible` 已移除；`serde` 默认忽略未知字段，
/// 因此旧配置文件可直接继续使用，无需迁移。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: ThemeChoice,

    /// 工具栏是否显示（右侧悬浮）
    #[serde(default = "default_true")]
    pub toolbar_visible: bool,

    /// 底部信息栏是否显示
    #[serde(default = "default_true")]
    pub status_bar_visible: bool,

    /// 最后一次窗口位置/大小（外框，含标题栏与边框），用于启动时恢复
    #[serde(default)] pub window_x: Option<i32>,
    #[serde(default)] pub window_y: Option<i32>,
    #[serde(default = "default_width")] pub window_width: f32,
    #[serde(default = "default_height")] pub window_height: f32,
    /// 上次退出时是否最大化
    #[serde(default)] pub window_maximized: bool,

    /// 最近打开的文件列表（最多 20 个）
    #[serde(default)]
    pub recent_files: Vec<PathBuf>,

    /// 上次打开的目录
    pub last_dir: Option<PathBuf>,

}

fn default_true() -> bool {
    true
}

fn default_width() -> f32 { 1200.0 }
fn default_height() -> f32 { 800.0 }

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Dark,
            toolbar_visible: true,
            status_bar_visible: true,
            window_x: None,
            window_y: None,
            window_width: default_width(),
            window_height: default_height(),
            window_maximized: false,
            recent_files: Vec::new(),
            last_dir: None,
        }
    }
}

impl AppSettings {
    /// 返回设置文件路径（%APPDATA%\svgtools\imageviewer\config\settings.json）
    ///
    /// 用标准库环境变量替代 `directories` 小库；路径与旧版保持一致，无需迁移。
    pub fn settings_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|base| {
            PathBuf::from(base)
                .join(APP_ORG)
                .join(APP_NAME)
                .join("config")
                .join("settings.json")
        })
    }

    /// 从磁盘加载设置（失败则返回默认值）
    pub fn load() -> Self {
        match Self::settings_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    /// 从指定路径加载；若 JSON 已损坏，先把原文件备份为 `settings.json.bak`，
    /// 再返回默认值，避免用户配置被静默覆盖后无法恢复。
    fn load_from(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(content) => match serde_json::from_str(&content) {
                Ok(settings) => settings,
                Err(_) => {
                    let backup = path.with_extension("json.bak");
                    // 覆盖旧备份（若存在），但保留原始损坏内容供排查
                    let _ = std::fs::remove_file(&backup);
                    let _ = std::fs::rename(path, &backup);
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    /// 将设置保存到磁盘（原子写：临时文件 + fsync + rename）
    pub fn save(&self) {
        if let Some(path) = Self::settings_path() {
            self.save_to(&path);
        }
    }

    /// 原子写入指定路径：先写同目录临时文件并 `sync_all`，再 rename 覆盖。
    /// Windows 上 `std::fs::rename` 使用 `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`，
    /// 同卷内为原子替换，不会留下半写文件。
    fn save_to(&self, path: &Path) {
        let Ok(json) = serde_json::to_string_pretty(self) else {
            return;
        };
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return;
            }
        }

        let tmp = path.with_extension("json.tmp");
        let atomic_write = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, path)
        })();

        if atomic_write.is_err() {
            // 极端情况下（跨卷、权限、杀软占用）退回直接写，至少保证可保存
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::write(path, &json);
        }
    }

    /// 添加最近文件（保持最多 20 个，去重）
    pub fn add_recent_file(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(20);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings() {
        let s = AppSettings::default();
        assert_eq!(s.theme, ThemeChoice::Dark);
        assert!(s.toolbar_visible);
        assert!(s.status_bar_visible);
        assert!(s.recent_files.is_empty());
        assert_eq!(s.window_width, default_width());
        assert_eq!(s.window_height, default_height());
    }

    #[test]
    fn theme_toggle() {
        assert_eq!(ThemeChoice::Light.toggle(), ThemeChoice::Dark);
        assert_eq!(ThemeChoice::Dark.toggle(), ThemeChoice::Light);
    }

    #[test]
    fn add_recent_file_dedup() {
        let mut s = AppSettings::default();
        let p1 = PathBuf::from("a.svg");
        let p2 = PathBuf::from("b.png");
        s.add_recent_file(p1.clone());
        s.add_recent_file(p2.clone());
        s.add_recent_file(p1.clone()); // 重复，应提至顶
        assert_eq!(s.recent_files.len(), 2);
        assert_eq!(s.recent_files[0], p1);
    }

    #[test]
    fn recent_files_cap() {
        let mut s = AppSettings::default();
        for i in 0..25 {
            s.add_recent_file(PathBuf::from(format!("file{}.png", i)));
        }
        assert_eq!(s.recent_files.len(), 20);
    }

    #[test]
    fn settings_roundtrip_json() {
        let mut s = AppSettings::default();
        s.window_x = Some(123);
        s.window_y = Some(45);
        s.window_maximized = true;
        let json = serde_json::to_string(&s).unwrap();
        let s2: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(s.theme, s2.theme);
        assert_eq!(s.toolbar_visible, s2.toolbar_visible);
        assert_eq!(s.status_bar_visible, s2.status_bar_visible);
        assert_eq!(s.window_width, s2.window_width);
        assert_eq!(s.window_height, s2.window_height);
        assert_eq!(s.window_x, s2.window_x);
        assert_eq!(s.window_y, s2.window_y);
        assert_eq!(s.window_maximized, s2.window_maximized);
    }

    #[test]
    fn legacy_settings_without_window_placement_are_supported() {
        let json = r#"{"theme":"Dark","window_width":900.0,"window_height":700.0}"#;
        let s: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(s.window_x, None);
        assert_eq!(s.window_y, None);
        assert!(!s.window_maximized);
        assert_eq!(s.window_width, 900.0);
        assert_eq!(s.window_height, 700.0);
    }

    #[test]
    fn removed_file_panel_key_is_ignored() {
        // 旧版设置包含已删除的 file_panel_visible，应能正常解析而不丢失其它字段
        let json = r#"{"theme":"Light","file_panel_visible":false,"toolbar_visible":false}"#;
        let s: AppSettings = serde_json::from_str(json).unwrap();
        assert_eq!(s.theme, ThemeChoice::Light);
        assert!(!s.toolbar_visible);
    }

    #[test]
    fn save_to_is_atomic_and_leaves_no_tmp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");

        let mut s = AppSettings::default();
        s.theme = ThemeChoice::Light;
        s.window_width = 1111.0;
        s.window_height = 777.0;
        s.save_to(&path);

        assert!(path.exists(), "设置文件应被创建");
        assert!(
            !path.with_extension("json.tmp").exists(),
            "临时文件不应残留"
        );

        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded.theme, ThemeChoice::Light);
        assert_eq!(loaded.window_width, 1111.0);
        assert_eq!(loaded.window_height, 777.0);
    }

    #[test]
    fn load_from_backs_up_corrupt_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let corrupt = b"{ this is not valid json";
        std::fs::write(&path, corrupt).unwrap();

        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded.theme, ThemeChoice::Dark, "损坏时应回退默认值");

        assert!(!path.exists(), "损坏文件应被移走，避免下次继续解析失败");
        let backup = path.with_extension("json.bak");
        assert_eq!(std::fs::read(&backup).unwrap().as_slice(), &corrupt[..], "应保留原始内容备份");
    }

    #[test]
    fn load_from_missing_file_returns_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("does-not-exist.json");
        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded.theme, ThemeChoice::Dark);
        assert!(loaded.recent_files.is_empty());
    }
}
