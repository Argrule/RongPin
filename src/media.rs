use crate::capture::Area;
use anyhow::{ensure, Context, Result};
#[cfg(not(target_os = "macos"))]
use arboard::{Clipboard, ImageData};
use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ImageEncoder, RgbaImage,
};
#[cfg(not(target_os = "macos"))]
use std::borrow::Cow;
use std::sync::Arc;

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

pub fn clipboard() -> Result<RgbaImage> {
    #[cfg(target_os = "macos")]
    {
        crate::mac::read_photo(None)
    }
    #[cfg(not(target_os = "macos"))]
    {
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
}
pub fn copy(img: &RgbaImage) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let mut png = Vec::new();
        write_png(&mut png, img)?;
        crate::mac::copy_png(&png)?;
    }
    #[cfg(not(target_os = "macos"))]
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

fn write_png(out: impl std::io::Write, img: &RgbaImage) -> Result<()> {
    let encoder = PngEncoder::new_with_quality(out, CompressionType::Fast, FilterType::Sub);
    #[cfg(target_os = "macos")]
    let encoder = {
        let mut encoder = encoder;
        encoder.set_icc_profile(crate::mac::profile()?)?;
        encoder
    };
    encoder.write_image(
        img,
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn mac_png_roundtrip() {
    use image::ImageDecoder;
    let mut bytes = Vec::new();
    let image = RgbaImage::from_pixel(8, 8, image::Rgba([189, 61, 18, 255]));
    write_png(&mut bytes, &image).unwrap();
    let mut decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(&bytes)).unwrap();
    assert_eq!(
        decoder.icc_profile().unwrap().unwrap(),
        crate::mac::profile().unwrap()
    );
    assert_eq!(image::load_from_memory(&bytes).unwrap().into_rgba8(), image);
}

pub fn save_path(
    win: &tao::window::Window,
    quick: bool,
    dir: &mut Option<std::path::PathBuf>,
) -> Result<Option<std::path::PathBuf>> {
    if quick {
        if dir.is_none() {
            *dir = choose_folder();
        }
        return Ok(dir
            .as_ref()
            .map(|d| d.join(format!("RongPin-{}.png", crate::stamp()))));
    }
    let Some(path) = rfd::FileDialog::new()
        .set_parent(win)
        .set_title("保存截图")
        .add_filter("PNG 图片", &["png"])
        .add_filter("JPEG 图片", &["jpg", "jpeg"])
        .set_file_name(format!("RongPin-{}.png", crate::stamp()))
        .save_file()
    else {
        return Ok(None);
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
    Ok(Some(path))
}

pub fn encode(path: &std::path::Path, img: &RgbaImage, quick: bool) -> Result<()> {
    use std::io::Write;
    let file = if quick {
        std::fs::File::create_new(path)?
    } else {
        std::fs::File::create(path)?
    };
    let mut out = std::io::BufWriter::new(file);
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        write_png(&mut out, img)?;
    } else {
        use image::buffer::ConvertBuffer;
        let rgb: image::RgbImage = img.convert();
        image::codecs::jpeg::JpegEncoder::new(&mut out).encode_image(&rgb)?;
    }
    out.flush()?;
    Ok(())
}

#[test]
fn save_formats_and_collision() {
    let src = RgbaImage::from_pixel(37, 19, image::Rgba([30, 60, 90, 255]));
    for ext in ["png", "JPG"] {
        let path = std::env::temp_dir().join(format!(
            "RongPin-test-{}-{}.{ext}",
            std::process::id(),
            crate::stamp()
        ));
        encode(&path, &src, true).unwrap();
        assert!(encode(&path, &src, true).is_err());
        let img = image::open(&path).unwrap().into_rgba8();
        std::fs::remove_file(path).unwrap();
        assert_eq!(img.dimensions(), src.dimensions());
        if ext == "png" {
            assert_eq!(img, src);
        }
    }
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
    #[cfg(target_os = "macos")]
    let img = crate::mac::read_photo(Some(path))?;
    #[cfg(not(target_os = "macos"))]
    let img = image::open(path)?.into_rgba8();
    Ok(Arc::new(img))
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
