//! Декодирование через Windows Imaging Component (WIC).
//!
//! Встроенные декодеры `image` закрывают обычные форматы, а WIC добирает то,
//! что умеет открывать сама Windows: HEIC/HEIF и AVIF (расширения из Store),
//! RAW с камер (CR2/CR3, NEF, ARW, DNG…), JPEG 2000 и другие установленные
//! кодеки. Если кодека в системе нет, WIC честно вернёт ошибку, и карточка
//! покажет «Не удалось прочитать файл».

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use image::DynamicImage;
use windows::core::{HSTRING, Interface};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory2, GUID_WICPixelFormat32bppRGBA, IWICBitmapSource, IWICImagingFactory,
    IWICPalette, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};

type WicResult<T> = std::result::Result<T, String>;

// COM инициализируется один раз на поток: пул миниатюр работает в своих потоках.
thread_local! {
    static COM: () = {
        // S_FALSE (уже инициализирован) и RPC_E_CHANGED_MODE — не ошибки для нас.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
    };
}

/// Декодирует файл системным кодеком и сразу уменьшает его до `max_edge`,
/// чтобы RAW на 50 Мп не занимал сотни мегабайт памяти.
pub fn decode(src: &Path, max_edge: u32) -> WicResult<DynamicImage> {
    COM.with(|_| {});
    unsafe { decode_inner(src, max_edge) }
}

unsafe fn decode_inner(src: &Path, max_edge: u32) -> WicResult<DynamicImage> {
    let factory: IWICImagingFactory = ok(unsafe {
        CoCreateInstance(&CLSID_WICImagingFactory2, None, CLSCTX_INPROC_SERVER)
    })?;

    let name = wide(src.as_os_str());
    let decoder = ok(unsafe {
        factory.CreateDecoderFromFilename(&name, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
    })?;
    let frame = ok(unsafe { decoder.GetFrame(0) })?;

    let (mut width, mut height) = (0u32, 0u32);
    ok(unsafe { frame.GetSize(&mut width, &mut height) })?;
    if width == 0 || height == 0 {
        return Err("пустое изображение".into());
    }

    let mut source: IWICBitmapSource = ok(frame.cast())?;
    let edge = max_edge.max(1);
    let longest = width.max(height);
    if longest > edge {
        let scale = f64::from(edge) / f64::from(longest);
        let target_w = ((f64::from(width) * scale).round() as u32).max(1);
        let target_h = ((f64::from(height) * scale).round() as u32).max(1);
        let scaler = ok(unsafe { factory.CreateBitmapScaler() })?;
        ok(unsafe { scaler.Initialize(&source, target_w, target_h, WICBitmapInterpolationModeFant) })?;
        source = ok(scaler.cast())?;
    }

    // Приводим к простому RGBA: так работают и 8-битные, и 16-битные, и CMYK-источники.
    let converter = ok(unsafe { factory.CreateFormatConverter() })?;
    ok(unsafe {
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None::<&IWICPalette>,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
    })?;

    let (mut out_w, mut out_h) = (0u32, 0u32);
    ok(unsafe { converter.GetSize(&mut out_w, &mut out_h) })?;
    let stride = out_w.checked_mul(4).ok_or("слишком широкое изображение")?;
    let len = (stride as usize)
        .checked_mul(out_h as usize)
        .ok_or("слишком большое изображение")?;
    let mut pixels = vec![0u8; len];
    ok(unsafe { converter.CopyPixels(std::ptr::null(), stride, &mut pixels) })?;

    let buffer = image::RgbaImage::from_raw(out_w, out_h, pixels).ok_or("не удалось собрать пиксели")?;
    Ok(DynamicImage::ImageRgba8(buffer))
}

fn wide(value: &OsStr) -> HSTRING {
    let units: Vec<u16> = value.encode_wide().collect();
    HSTRING::from_wide(&units)
}

fn ok<T>(result: windows::core::Result<T>) -> WicResult<T> {
    result.map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_through_wic_and_scales() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source.png");
        image::RgbImage::from_fn(2400, 1200, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]))
            .save(&src)
            .unwrap();

        let image = decode(&src, 800).unwrap();
        assert_eq!((image.width(), image.height()), (800, 400));
        let pixel = image.to_rgb8().get_pixel(10, 10).0;
        assert!(pixel[2] == 90);
    }

    #[test]
    fn missing_file_is_an_error() {
        let err = decode(Path::new(r"C:\no\such\file.heic"), 1600).unwrap_err();
        assert!(!err.is_empty());
    }
}
