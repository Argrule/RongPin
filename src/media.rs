use anyhow::{ensure, Context, Result};
use arboard::{Clipboard, ImageData};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ImageEncoder, RgbaImage,
};
use std::borrow::Cow;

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
pub fn open(win: &tao::window::Window) -> Result<Option<String>> {
    let Some(path) = rfd::FileDialog::new()
        .set_parent(win)
        .set_title("打开图片")
        .add_filter("图片", &["png", "jpg", "jpeg", "bmp"])
        .pick_file()
    else {
        return Ok(None);
    };
    let (w, h) = image::image_dimensions(&path)?;
    ensure!(
        w.max(h) <= 32000 && u64::from(w) * u64::from(h) <= 50_000_000,
        "图片过大，请先裁剪后打开"
    );
    Ok(Some(encode(&image::open(path)?.into_rgba8())?))
}
#[test]
fn round_trip() {
    let img = RgbaImage::from_pixel(31, 23, image::Rgba([220, 1, 121, 255]));
    assert_eq!(img, decode(&encode(&img).unwrap()).unwrap());
}
