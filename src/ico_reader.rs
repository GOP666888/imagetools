//! ICO 多帧读取。
//!
//! Windows 使用系统 WIC（`IWICImagingFactory`，微软维护）解码每一帧，
//! 覆盖 PNG/BMP 条目与 1/4/8/24/32bpp、AND mask 等格式；
//! 非 Windows 回退到 `image` 的 ICO 解码器（仅最佳帧）。

use crate::state::IcoFrame;

#[derive(Debug, Clone)]
pub struct IcoFrames {
    pub frames: Vec<IcoFrame>,
    /// 解码失败被跳过的帧数
    pub skipped: usize,
}

#[cfg(windows)]
pub fn read_frames(bytes: &[u8]) -> Result<IcoFrames, String> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory2, IWICImagingFactory, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| format!("创建 WIC 工厂失败: {error}"))?;
        let stream = factory
            .CreateStream()
            .map_err(|error| format!("创建 WIC 流失败: {error}"))?;
        stream
            .InitializeFromMemory(bytes)
            .map_err(|error| format!("初始化 WIC 流失败: {error}"))?;
        let decoder = factory
            .CreateDecoderFromStream(
                &stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnLoad,
            )
            .map_err(|error| format!("创建 ICO 解码器失败: {error}"))?;

        let count = decoder
            .GetFrameCount()
            .map_err(|error| format!("读取 ICO 帧数失败: {error}"))?;

        let mut frames = Vec::with_capacity(count as usize);
        let mut skipped = 0usize;
        for index in 0..count {
            match decode_frame(&factory, &decoder, index) {
                Ok(frame) => frames.push(frame),
                Err(_) => skipped += 1,
            }
        }

        if frames.is_empty() {
            return Err("ICO 不包含可解码的帧".to_string());
        }
        Ok(IcoFrames { frames, skipped })
    }
}

#[cfg(windows)]
unsafe fn decode_frame(
    factory: &windows::Win32::Graphics::Imaging::IWICImagingFactory,
    decoder: &windows::Win32::Graphics::Imaging::IWICBitmapDecoder,
    index: u32,
) -> Result<IcoFrame, String> {
    use windows::Win32::Graphics::Imaging::{
        GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom,
    };

    let frame = decoder
        .GetFrame(index)
        .map_err(|error| format!("读取第 {index} 帧失败: {error}"))?;
    let (mut width, mut height) = (0u32, 0u32);
    frame
        .GetSize(&mut width, &mut height)
        .map_err(|error| format!("读取第 {index} 帧尺寸失败: {error}"))?;
    if width == 0 || height == 0 {
        return Err(format!("第 {index} 帧尺寸为 0"));
    }

    let converter = factory
        .CreateFormatConverter()
        .map_err(|error| format!("创建格式转换器失败: {error}"))?;
    converter
        .Initialize(
            &frame,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .map_err(|error| format!("初始化格式转换器失败: {error}"))?;

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    converter
        .CopyPixels(std::ptr::null(), width * 4, &mut rgba)
        .map_err(|error| format!("复制第 {index} 帧像素失败: {error}"))?;

    Ok(IcoFrame {
        width,
        height,
        rgba,
    })
}

#[cfg(not(windows))]
pub fn read_frames(bytes: &[u8]) -> Result<IcoFrames, String> {
    let image = image::load_from_memory(bytes)
        .map_err(|error| format!("解码 ICO 失败: {error}"))?
        .to_rgba8();
    Ok(IcoFrames {
        frames: vec![IcoFrame {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        }],
        skipped: 0,
    })
}

#[cfg(all(windows, test))]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };

    #[test]
    fn reads_frames_written_by_ico_export() {
        let initialized = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok()
        };

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("roundtrip.ico");
        let source = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            64,
            64,
            image::Rgba([10, 120, 200, 255]),
        ));
        crate::ico_export::write_multi_size_ico(&path, &source, &[16, 32, 48]).unwrap();
        let bytes = std::fs::read(&path).unwrap();

        let read = read_frames(&bytes).expect("WIC should decode frames");
        assert_eq!(read.frames.len(), 3);
        assert_eq!(read.skipped, 0);
        let mut sizes: Vec<u32> = read.frames.iter().map(|frame| frame.width).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, vec![16, 32, 48]);
        for frame in &read.frames {
            assert_eq!(
                frame.rgba.len(),
                (frame.width * frame.height * 4) as usize
            );
        }

        if initialized {
            unsafe {
                CoUninitialize();
            }
        }
    }
}
