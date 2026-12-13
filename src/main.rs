#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
use windows::{
    core::HSTRING,
    Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
};

fn main() {
    #[cfg(windows)]
    {
        if let Err(error) = imageviewer::native_app::run() {
            eprintln!("原生程序启动失败：{error}");
            // release 版没有控制台，必须用对话框把错误显示给用户
            unsafe {
                let text = HSTRING::from(format!("原生程序启动失败：{error}"));
                let _ = MessageBoxW(
                    None,
                    &text,
                    &HSTRING::from("ImageViewer"),
                    MB_ICONERROR | MB_OK,
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("原生版本仅支持 Windows。");
    }
}
