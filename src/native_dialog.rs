//! 原生文件/文件夹对话框（IFileOpenDialog / IFileSaveDialog）。
//!
//! 替代个人维护的 `rfd`：只使用 Microsoft 维护的 `windows` crate，
//! 与 ICO/缩略图后续要用的 COM（WIC、Shell）共用同一次 `CoInitializeEx`。

#[cfg(windows)]
use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::HWND,
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
            SHCreateItemFromParsingName, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
            FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
        },
        UI::Shell::Common::COMDLG_FILTERSPEC,
    },
};

#[cfg(windows)]
pub struct DialogFilter<'a> {
    pub name: &'a str,
    pub extensions: &'a [&'a str],
}

/// 把 UTF-8 过滤器转成对话框需要的宽字符串；返回的 Vec 必须活到 Show 之后。
#[cfg(windows)]
fn build_filter_specs(
    filters: &[DialogFilter<'_>],
) -> (Vec<Vec<u16>>, Vec<Vec<u16>>, Vec<COMDLG_FILTERSPEC>) {
    let names: Vec<Vec<u16>> = filters
        .iter()
        .map(|filter| filter.name.encode_utf16().chain(std::iter::once(0)).collect())
        .collect();

    let patterns: Vec<Vec<u16>> = filters
        .iter()
        .map(|filter| {
            let mut spec = String::new();
            for (index, extension) in filter.extensions.iter().enumerate() {
                if index > 0 {
                    spec.push(';');
                }
                spec.push_str("*.");
                spec.push_str(extension);
            }
            spec.encode_utf16().chain(std::iter::once(0)).collect()
        })
        .collect();

    let specs: Vec<COMDLG_FILTERSPEC> = names
        .iter()
        .zip(patterns.iter())
        .map(|(name, pattern)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        })
        .collect();

    (names, patterns, specs)
}

#[cfg(windows)]
unsafe fn pwstr_to_string(value: PWSTR) -> Option<String> {
    if value.0.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *value.0.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(value.0, len);
    Some(String::from_utf16_lossy(slice))
}

#[cfg(windows)]
unsafe fn item_path(item: &IShellItem) -> Option<PathBuf> {
    let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let text = pwstr_to_string(name);
    CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
    text.map(PathBuf::from)
}

#[cfg(windows)]
unsafe fn set_initial_folder(dialog: &IFileOpenDialog, dir: Option<&Path>) {
    let Some(dir) = dir else {
        return;
    };
    let wide = HSTRING::from(dir.to_string_lossy().as_ref());
    if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) {
        let _ = dialog.SetFolder(&item);
    }
}

#[cfg(windows)]
unsafe fn set_initial_folder_save(dialog: &IFileSaveDialog, dir: Option<&Path>) {
    let Some(dir) = dir else {
        return;
    };
    let wide = HSTRING::from(dir.to_string_lossy().as_ref());
    if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&wide, None) {
        let _ = dialog.SetFolder(&item);
    }
}

#[cfg(windows)]
pub fn pick_file(
    hwnd: HWND,
    title: &str,
    filters: &[DialogFilter<'_>],
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;

        let (_names, _patterns, specs) = build_filter_specs(filters);
        if !specs.is_empty() {
            dialog.SetFileTypes(&specs).ok()?;
            dialog.SetFileTypeIndex(1).ok()?;
        }
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        dialog
            .SetOptions(FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST)
            .ok()?;
        set_initial_folder(&dialog, initial_dir);

        dialog.Show(Some(hwnd)).ok()?;
        let item = dialog.GetResult().ok()?;
        item_path(&item)
    }
}

#[cfg(windows)]
pub fn pick_folder(hwnd: HWND, title: &str, initial_dir: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;

        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        set_initial_folder(&dialog, initial_dir);

        dialog.Show(Some(hwnd)).ok()?;
        let item = dialog.GetResult().ok()?;
        item_path(&item)
    }
}

#[cfg(windows)]
pub fn save_file(
    hwnd: HWND,
    title: &str,
    filters: &[DialogFilter<'_>],
    default_name: &str,
    default_extension: &str,
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;

        let (_names, _patterns, specs) = build_filter_specs(filters);
        if !specs.is_empty() {
            dialog.SetFileTypes(&specs).ok()?;
            dialog.SetFileTypeIndex(1).ok()?;
        }
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        dialog
            .SetOptions(FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST)
            .ok()?;
        if !default_name.is_empty() {
            dialog.SetFileName(&HSTRING::from(default_name)).ok()?;
        }
        if !default_extension.is_empty() {
            dialog
                .SetDefaultExtension(&HSTRING::from(default_extension))
                .ok()?;
        }
        set_initial_folder_save(&dialog, initial_dir);

        dialog.Show(Some(hwnd)).ok()?;
        let item = dialog.GetResult().ok()?;
        item_path(&item)
    }
}
