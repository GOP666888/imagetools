fn main() {
    // 在 Windows 构建时嵌入图标 + PerMonitorV2 manifest。
    // 使用 Tauri 组织维护的 tauri-winres（winresource 的个人维护版本已移除）。
    #[cfg(target_os = "windows")]
    {
        let icon_path = "src/icon/icon.ico";
        if std::path::Path::new(icon_path).exists() {
            let mut res = tauri_winres::WindowsResource::new();
            res.set_icon(icon_path);
            res.set_manifest(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">
        PerMonitorV2
      </dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#,
            );
            res.compile().expect("Failed to compile Windows resources");
        } else {
            eprintln!(
                "warning: Windows icon not found at {} - continuing without icon",
                icon_path
            );
        }
    }
}
