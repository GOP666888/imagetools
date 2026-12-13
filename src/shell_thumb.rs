//! Windows Shell 缩略图（IShellItemImageFactory）。
//!
//! 网络文件夹优先使用 Explorer 的缩略图缓存：命中时完全不走网络；
//! 未命中（SIIGBF_INCACHEONLY 返回失败）则由调用方回退到自有解码。
//! 必须在已 `CoInitializeEx` 的线程调用。

use std::path::Path;

use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
        },
        UI::Shell::{
            IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName,
            SIIGBF_BIGGERSIZEOK, SIIGBF_INCACHEONLY, SIIGBF_THUMBNAILONLY,
        },
    },
};

use crate::renderer::ThumbnailSurface;

/// 尝试从 Shell 缩略图缓存读取指定路径的图像。
///
/// * 仅使用缓存（`SIIGBF_INCACHEONLY`），不会触发 Explorer 重新生成缩略图；
/// * 失败（未缓存/格式不支持/无权限）返回 `None`，由调用方回退到自有解码。
pub fn thumbnail(path: &Path, size: u32, cache_only: bool) -> Option<ThumbnailSurface> {
    unsafe {
        let wide = HSTRING::from(path.to_string_lossy().as_ref());
        let item: IShellItem = SHCreateItemFromParsingName(&wide, None).ok()?;
        let factory: IShellItemImageFactory = item.cast().ok()?;

        let mut flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK;
        if cache_only {
            // 网络路径只读 Explorer 已缓存缩略图，绝不触发阻塞的远程生成
            flags |= SIIGBF_INCACHEONLY;
        }
        let bitmap = factory
            .GetImage(
                SIZE {
                    cx: size.max(1) as i32,
                    cy: size.max(1) as i32,
                },
                flags,
            )
            .ok()?;

        let surface = hbitmap_to_rgba(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        surface
    }
}

unsafe fn hbitmap_to_rgba(bitmap: HBITMAP) -> Option<ThumbnailSurface> {
    let mut info = BITMAP::default();
    let got = GetObjectW(
        HGDIOBJ(bitmap.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut info as *mut _ as *mut core::ffi::c_void),
    );
    if got == 0 {
        return None;
    }

    let width = info.bmWidth.max(1) as u32;
    let height = info.bmHeight.max(1) as u32;

    let mut bitmap_info = BITMAPINFO::default();
    bitmap_info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width as i32,
        // 负高度 = 自上而下，避免再做一次行翻转
        biHeight: -(height as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: width.saturating_mul(height).saturating_mul(4),
        ..Default::default()
    };

    let mut bgra = vec![0u8; (width * height * 4) as usize];
    let hdc = GetDC(None);
    if hdc.0.is_null() {
        return None;
    }
    let lines = GetDIBits(
        hdc,
        bitmap,
        0,
        height,
        Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bitmap_info,
        DIB_RGB_COLORS,
    );
    let _ = ReleaseDC(None, hdc);
    if lines == 0 {
        return None;
    }

    // HBITMAP 是 BGRA；部分 Shell 缩略图 alpha 全 0，此时按不透明处理
    let has_alpha = bgra.chunks_exact(4).any(|pixel| pixel[3] != 0);
    let mut rgba = Vec::with_capacity(bgra.len());
    for pixel in bgra.chunks_exact(4) {
        rgba.push(pixel[2]);
        rgba.push(pixel[1]);
        rgba.push(pixel[0]);
        rgba.push(if has_alpha { pixel[3] } else { 255 });
    }

    Some(ThumbnailSurface {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };

    #[test]
    fn shell_thumbnail_does_not_crash() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if let Some(surface) = thumbnail(Path::new("src/icon/icon.ico"), 128, false) {
            assert_eq!(
                surface.rgba.len(),
                (surface.width * surface.height * 4) as usize
            );
            assert!(surface.width > 0 && surface.height > 0);
        }
        unsafe {
            CoUninitialize();
        }
    }
}
