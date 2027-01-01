use crate::capture::Area;
use anyhow::{ensure, Context, Result};
use arboard::{Clipboard, ImageData};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ImageEncoder, RgbaImage,
};
use std::{borrow::Cow, sync::Arc};

pub type Photo = Arc<RgbaImage>;

pub fn crop(img: &Photo, r: Area) -> Result<Photo> {
    ensure!(
        r.x >= 0
            && r.y >= 0
            && r.w > 0
            && r.h > 0
            && (r.x as u32)
                .checked_add(r.w)
                .is_some_and(|x| x <= img.width())
            && (r.y as u32)
                .checked_add(r.h)
                .is_some_and(|y| y <= img.height()),
        "无效截图区域"
    );
    if img.dimensions() == (r.w, r.h) {
        return Ok(img.clone());
    }
    Ok(Arc::new(
        image::imageops::crop_imm(&**img, r.x as u32, r.y as u32, r.w, r.h).to_image(),
    ))
}

// WebView2 receives a read-only mapping. The host never mutates it after posting.
#[cfg(windows)]
pub fn share(web: &wry::WebView, img: &RgbaImage, data: &serde_json::Value) -> Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment12, ICoreWebView2_17, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
    };
    use windows::core::{Interface, HSTRING};
    use wry::WebViewExtWindows;
    let env = web.environment().cast::<ICoreWebView2Environment12>()?;
    let meta = HSTRING::from(data.to_string());
    unsafe {
        let core = web
            .controller()
            .CoreWebView2()?
            .cast::<ICoreWebView2_17>()?;
        let shared = env.CreateSharedBuffer(img.len() as u64)?;
        let mut ptr = std::ptr::null_mut();
        shared.Buffer(&mut ptr)?;
        ensure!(!ptr.is_null(), "无法映射像素缓冲区");
        // The fresh mapping has exactly img.len() writable bytes and cannot alias the image.
        std::ptr::copy_nonoverlapping(img.as_ptr(), ptr, img.len());
        core.PostSharedBufferToScript(&shared, COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, &meta)?;
    }
    Ok(())
}

pub fn encode(img: &RgbaImage) -> Result<String> {
    let mut buf = Vec::new();
    PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, FilterType::Sub).write_image(
        img,
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(buf)))
}
pub fn decode(s: &str) -> Result<RgbaImage> {
    let bytes = STANDARD.decode(
        s.strip_prefix("data:image/png;base64,")
            .context("图片格式无效")?,
    )?;
    Ok(image::load_from_memory(&bytes)?.into_rgba8())
}
pub fn clipboard() -> Result<RgbaImage> {
    let mut board = Clipboard::new()?;
    let data = board
        .get_image()
        .context("剪贴板中没有图片，请先复制一张图片")?;
    RgbaImage::from_raw(
        data.width as u32,
        data.height as u32,
        data.bytes.into_owned(),
    )
    .context("剪贴板图片无效")
}
pub fn copy(img: &RgbaImage) -> Result<()> {
    Clipboard::new()?.set_image(ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: Cow::Borrowed(img),
    })?;
    Ok(())
}
pub fn choose_folder() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title("选择本次运行的快速保存目录")
        .pick_folder()
}

pub fn quick_save(dir: &mut Option<std::path::PathBuf>, img: &RgbaImage) -> Result<bool> {
    if dir.is_none() {
        *dir = choose_folder();
    }
    let Some(dir) = dir else { return Ok(false) };
    let path = dir.join(format!("RongPin-{}.png", crate::stamp()));
    let file = std::fs::File::create_new(&path)?;
    PngEncoder::new_with_quality(file, CompressionType::Fast, FilterType::Sub).write_image(
        img,
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(true)
}

pub fn save(win: &tao::window::Window, img: &RgbaImage) -> Result<bool> {
    let Some(path) = rfd::FileDialog::new()
        .set_parent(win)
        .set_title("保存截图")
        .add_filter("PNG 图片", &["png"])
        .add_filter("JPEG 图片", &["jpg", "jpeg"])
        .set_file_name(format!("RongPin-{}.png", crate::stamp()))
        .save_file()
    else {
        return Ok(false);
    };
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    ensure!(
        matches!(ext.as_str(), "jpg" | "jpeg" | "png"),
        "请选择 PNG 或 JPG 后缀"
    );
    if ext == "png" {
        img.save(path)?;
    } else {
        image::DynamicImage::ImageRgba8(img.clone())
            .into_rgb8()
            .save(path)?;
    }
    Ok(true)
}
pub fn open() -> Result<Option<Photo>> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("打开图片")
        .add_filter("图片", &["png", "jpg", "jpeg", "bmp"])
        .pick_file()
    else {
        return Ok(None);
    };
    Ok(Some(load(&path)?))
}

pub fn load(path: &std::path::Path) -> Result<Photo> {
    let (w, h) = image::image_dimensions(path)?;
    ensure!(
        w.max(h) <= 32000 && u64::from(w) * u64::from(h) <= 50_000_000,
        "图片过大，请先裁剪后打开"
    );
    Ok(Arc::new(image::open(path)?.into_rgba8()))
}
#[test]
fn native_crop() {
    let img = Arc::new(RgbaImage::from_fn(50, 30, |x, y| {
        image::Rgba([x as u8, y as u8, 23, 255])
    }));
    let a = Area {
        x: 0,
        y: 0,
        w: 50,
        h: 30,
    };
    assert!(Arc::ptr_eq(&img, &crop(&img, a).unwrap()));
    let cut = crop(
        &img,
        Area {
            x: 22,
            y: 18,
            w: 28,
            h: 12,
        },
    )
    .unwrap();
    assert_eq!(cut.get_pixel(27, 11), img.get_pixel(49, 29));
    for r in [
        Area { x: -1, ..a },
        Area { h: 0, ..a },
        Area {
            x: 1,
            w: u32::MAX,
            ..a
        },
    ] {
        assert!(crop(&img, r).is_err());
    }
}
#[test]
fn round_trip() {
    let img = RgbaImage::from_pixel(31, 23, image::Rgba([220, 1, 121, 255]));
    assert_eq!(img, decode(&encode(&img).unwrap()).unwrap());
}
