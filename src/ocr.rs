use anyhow::{ensure, Context, Result};
use image::{
    imageops::{self, FilterType},
    RgbaImage,
};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

fn compact(s: &str) -> String {
    // The Chinese recognizer inserts spaces between individual ideographs.
    let mut out = String::new();
    let mut space = false;
    let mut prev = ' ';
    for ch in s.chars() {
        if ch.is_whitespace() {
            space = true;
            continue;
        }
        if space && prev.is_ascii() && ch.is_ascii() && !out.is_empty() {
            out.push(' ');
        }
        out.push(ch);
        prev = ch;
        space = false;
    }
    out
}

// Estimate glyph size from bands of horizontal contrast on text-heavy images.
// When the projection is noisy, keep the original scale for large captures.
fn auto_scale(img: &RgbaImage) -> f32 {
    let mut heights = Vec::new();
    let mut band = 0;
    let min_edges = (img.width() / 180).clamp(2, 12) as usize;
    for row in img.rows() {
        let mut edges = 0;
        let mut previous = None;
        for px in row {
            let y = px[1];
            if previous.is_some_and(|v| y.abs_diff(v) > 54) {
                edges += 1;
                if edges >= min_edges {
                    break;
                }
            }
            previous = Some(y);
        }
        if edges >= min_edges {
            band += 1;
        } else {
            if (7..=90).contains(&band) {
                heights.push(band);
            }
            band = 0;
        }
    }
    if heights.is_empty() {
        return if img.width().max(img.height()) < 1200 {
            1.5
        } else {
            1.0
        };
    }
    heights.sort_unstable();
    match heights[heights.len() / 2] {
        0..=12 => 2.0,
        13..=17 => 1.5,
        18..=30 => 1.0,
        31..=48 => 0.65,
        _ => 0.5,
    }
}

pub fn recognize(img: &RgbaImage, preset: &str) -> Result<String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    let _guard = Apartment;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?)
        })
        .context("请在 Windows 设置的语言选项中安装基本键入和 OCR 语言包")?;
    let max = OcrEngine::MaxImageDimension()?;
    let (w, h) = img.dimensions();
    let scale = match preset {
        "original" => 1.,
        "large" => 2.,
        "small" => 0.65,
        _ => auto_scale(img),
    }
    .min(max as f32 / w as f32);
    let tile_h = ((max as f32 / scale) as u32).min(h);
    let mut lines = Vec::new();
    let mut top = 0;
    while top < h {
        let height = tile_h.min(h - top);
        let tile = imageops::crop_imm(img, 0, top, w, height).to_image();
        let mut gray = imageops::grayscale(&tile);
        if gray.iter().step_by(13).filter(|&&v| v < 100).count() * 26 > gray.len() {
            imageops::invert(&mut gray);
        }
        if scale != 1.0 {
            gray = imageops::resize(
                &gray,
                ((w as f32 * scale) as u32).clamp(1, max),
                ((height as f32 * scale) as u32).clamp(1, max),
                FilterType::CatmullRom,
            );
        }
        let buffer = CryptographicBuffer::CreateFromByteArray(&gray)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Gray8,
            gray.width() as i32,
            gray.height() as i32,
        )?;
        let result = engine.RecognizeAsync(&bitmap)?.get()?;
        let rows = result.Lines()?;
        let overlap = 64.min(tile_h / 4);
        for i in 0..rows.Size()? {
            let line = rows.GetAt(i)?;
            if let Ok(word) = line.Words()?.GetAt(0) {
                let b = word.BoundingRect()?;
                let center = (b.Y + b.Height / 2.0) / scale;
                if (top > 0 && center < (overlap / 2) as f32)
                    || (top + height < h && center >= (height - overlap / 2) as f32)
                {
                    continue;
                }
            }
            lines.push(compact(&line.Text()?.to_string()));
        }
        if top + height >= h {
            break;
        }
        top += height - overlap;
    }
    let text = lines.join("\n");
    ensure!(
        !text.trim().is_empty(),
        "未识别到文字，请扩大选区或选择更清晰的图片"
    );
    Ok(text)
}

#[test]
fn spacing() {
    assert_eq!(compact("截 图 OCR Test 123 。"), "截图OCR Test 123。");
}
#[test]
#[ignore = "requires the Windows Chinese OCR language pack"]
fn chinese_and_english() {
    let img = image::load_from_memory(include_bytes!("../tests/ocr.png"))
        .unwrap()
        .into_rgba8();
    let text = recognize(&img, "auto").unwrap();
    println!("{text}");
    assert!(text.contains("屏幕截图与文字识别"));
    assert!(text.contains("RongPin 2027 Hello World 12345"));
}
