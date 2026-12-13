//! WIC 降采样解码（缩略图快速路径）。
//!
//! JPEG 的帧解码器实现 `IWICBitmapSourceTransform`，可以在解码阶段直接按
//! 目标尺寸输出（DCT 缩放），避免先解出 4000×3000 再缩到 128×128。
//! 仅用于 JPEG；失败时调用方回退到 `image` crate 的完整解码。

use windows::{
    core::Interface,
    Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory2, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA,
        GUID_WICPixelFormat32bppRGBA, IWICBitmapSourceTransform, IWICImagingFactory,
        WICBitmapTransformRotate0, WICDecodeMetadataCacheOnLoad,
    },
    Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
};

use crate::renderer::ThumbnailSurface;

pub fn decode_jpeg_scaled(bytes: &[u8], max_size: u32) -> Option<ThumbnailSurface> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;

        let (mut source_width, mut source_height) = (0u32, 0u32);
        frame.GetSize(&mut source_width, &mut source_height).ok()?;
        if source_width == 0 || source_height == 0 {
            return None;
        }

        let max_size = max_size.max(1);
        let scale = max_size as f32 / source_width.max(source_height) as f32;
        let mut width = ((source_width as f32 * scale).round() as u32).max(1);
        let mut height = ((source_height as f32 * scale).round() as u32).max(1);

        let transform: IWICBitmapSourceTransform = frame.cast().ok()?;
        transform.GetClosestSize(&mut width, &mut height).ok()?;
        if width == 0 || height == 0 {
            return None;
        }

        let stride_width = width;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        transform.GetClosestPixelFormat(&mut format).ok()?;
        let bytes_per_pixel = if format == GUID_WICPixelFormat32bppBGRA
            || format == GUID_WICPixelFormat32bppRGBA
        {
            4
        } else if format == GUID_WICPixelFormat24bppBGR {
            3
        } else {
            return None;
        };
        let stride = stride_width * bytes_per_pixel;
        let mut buffer = vec![0u8; (stride as usize).saturating_mul(height as usize)];
        transform
            .CopyPixels(
                std::ptr::null(),
                stride_width,
                height,
                &format,
                WICBitmapTransformRotate0,
                stride,
                &mut buffer,
            )
            .ok()?;

        let pixel_count = (width as usize).saturating_mul(height as usize);
        let mut rgba = Vec::with_capacity(pixel_count * 4);
        match bytes_per_pixel {
            4 => {
                let swap = format == GUID_WICPixelFormat32bppBGRA;
                for pixel in buffer.chunks_exact(4).take(pixel_count) {
                    if swap {
                        rgba.push(pixel[2]);
                        rgba.push(pixel[1]);
                        rgba.push(pixel[0]);
                    } else {
                        rgba.push(pixel[0]);
                        rgba.push(pixel[1]);
                        rgba.push(pixel[2]);
                    }
                    rgba.push(if swap { 255 } else { pixel[3] });
                }
            }
            3 => {
                for pixel in buffer.chunks_exact(3).take(pixel_count) {
                    rgba.push(pixel[2]);
                    rgba.push(pixel[1]);
                    rgba.push(pixel[0]);
                    rgba.push(255);
                }
            }
            _ => return None,
        }

        downscale_if_needed(width, height, rgba, max_size)
    }
}

#[cfg(windows)]
fn downscale_if_needed(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    max_size: u32,
) -> Option<ThumbnailSurface> {
    if width <= max_size && height <= max_size {
        return Some(ThumbnailSurface {
            width,
            height,
            rgba,
        });
    }
    let image = image::RgbaImage::from_raw(width, height, rgba)?;
    let thumb = image::DynamicImage::ImageRgba8(image)
        .thumbnail(max_size.max(1), max_size.max(1))
        .to_rgba8();
    Some(ThumbnailSurface {
        width: thumb.width(),
        height: thumb.height(),
        rgba: thumb.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };

    #[test]
    fn decodes_jpeg_at_reduced_size() {
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("sample.jpg");
        let source = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            640,
            480,
            image::Rgb([20, 120, 200]),
        ));
        source
            .save_with_format(&path, image::ImageFormat::Jpeg)
            .unwrap();
        let bytes = std::fs::read(&path).unwrap();

        let thumb = decode_jpeg_scaled(&bytes, 128).expect("WIC scaled JPEG decode");
        assert!(thumb.width <= 128 && thumb.height <= 128);
        assert_eq!(
            thumb.rgba.len(),
            (thumb.width * thumb.height * 4) as usize
        );

        if initialized {
            unsafe {
                CoUninitialize();
            }
        }
    }
}
