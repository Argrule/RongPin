//! Local, CPU-only PaddleOCR. No window handles or platform OCR APIs.
use anyhow::{ensure, Context, Result};
use image::{
    imageops::{self, FilterType},
    RgbaImage,
};
use ort::{session::Session, value::Tensor};
use serde::Serialize;
use std::path::{Path, PathBuf};

const DET: &[u8] = include_bytes!("../../models/ch_PP-OCRv4_det_infer.onnx");
const REC: &[u8] = include_bytes!("../../models/ch_PP-OCRv4_rec_infer.onnx");

#[derive(Debug, Serialize)]
pub struct Line {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// CTC boundaries in original image pixels. One more position than characters.
    pub edges: Vec<f32>,
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}
pub struct Engine {
    det: Session,
    rec: Session,
    alphabet: Vec<String>,
}

pub fn runtime_relative() -> PathBuf {
    let name = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win-x64/onnxruntime.dll",
        ("windows", "aarch64") => "win-arm64/onnxruntime.dll",
        ("macos", "aarch64") => "macos-arm64/libonnxruntime.dylib",
        ("macos", _) => "macos-x64/libonnxruntime.dylib",
        ("linux", "aarch64") => "linux-arm64/libonnxruntime.so",
        _ => "linux-x64/libonnxruntime.so",
    };
    Path::new("runtime").join(name)
}
fn session(model: &[u8]) -> Result<Session> {
    Ok(Session::builder()?
        // Avoid keeping peak-size detection buffers for the entire idle timeout.
        .with_execution_providers([ort::execution_providers::CPUExecutionProvider::default()
            .with_arena_allocator(false)
            .build()])?
        .with_intra_threads(3)?
        .with_inter_threads(1)?
        .with_config_entry("session.intra_op.allow_spinning", "0")?
        .with_memory_pattern(false)?
        .commit_from_memory(model)?)
}
impl Engine {
    pub fn load(runtime: &Path) -> Result<Self> {
        ensure!(
            runtime.is_file(),
            "缺少 ONNX Runtime 文件 {}",
            runtime.display()
        );
        ort::init_from(runtime.to_string_lossy())
            .with_name("RongPin")
            .commit()?;
        let det = session(DET)?;
        let rec = session(REC)?;
        let dictionary = rec
            .metadata()?
            .custom("character")?
            .context("识别模型没有内置字典")?;
        let mut alphabet = vec![String::new()];
        alphabet.extend(dictionary.lines().map(str::to_owned));
        alphabet.push(" ".to_string());
        Ok(Self { det, rec, alphabet })
    }

    pub fn recognize(&mut self, img: &RgbaImage) -> Result<Vec<Line>> {
        let (w, h) = img.dimensions();
        ensure!(w > 0 && h > 0, "空白图片");
        let mut lines = Vec::new();
        // Overlap tiles vertically so characters on scroll screenshot seams are not clipped.
        let mut top = 0;
        loop {
            let height = (h - top).min(1800);
            let tile = imageops::crop_imm(img, 0, top, w, height).to_image();
            for mut r in self.detect(&tile)? {
                let center = r.y + r.h / 2;
                if (top > 0 && center < 80) || (top + height < h && center >= height - 80) {
                    continue;
                }
                r.y += top;
                if let Some(line) = self.read(img, r)? {
                    lines.push(line);
                }
            }
            if top + height >= h {
                break;
            }
            top += height - 160;
        }
        lines.sort_by_key(|r| r.y + r.h / 2);
        let mut i = 0;
        while i < lines.len() {
            let mut j = i + 1;
            let cy = lines[i].y + lines[i].h / 2;
            while j < lines.len()
                && (lines[j].y + lines[j].h / 2).abs_diff(cy) < lines[i].h.min(lines[j].h) / 2
            {
                j += 1;
            }
            lines[i..j].sort_by_key(|r| r.x);
            i = j;
        }
        Ok(lines)
    }
    fn detect(&mut self, img: &RgbaImage) -> Result<Vec<Rect>> {
        let (w, h) = img.dimensions();
        // Small UI text benefits from upsampling. Stride of the detector is 32.
        let scale = (1536. / w.max(h) as f32).min(2.);
        let align = |n: u32| ((n as f32 * scale / 32.).round() as usize).max(1) * 32;
        let (dw, dh) = (align(w), align(h));
        let tensor = preprocess(img, dw, dh, dw)?;
        let pred = self.det.run(ort::inputs![tensor])?;
        let (_, map) = pred[0].try_extract_tensor::<f32>()?;
        ensure!(map.len() == dw * dh, "检测模型输出尺寸错误");
        let mut boxes = components(map, dw, dh, w, h);
        if boxes.is_empty() && w >= h && h <= 150 {
            boxes.push(Rect { x: 0, y: 0, w, h });
        }
        Ok(boxes)
    }
    fn read(&mut self, img: &RgbaImage, r: Rect) -> Result<Option<Line>> {
        let crop = imageops::crop_imm(img, r.x, r.y, r.w, r.h).to_image();
        let width = ((r.w as f32 * 48. / r.h as f32).ceil() as usize).clamp(8, 3200);
        let padded = width.div_ceil(8) * 8;
        let input = preprocess(&crop, width, 48, padded)?;
        let pred = self.rec.run(ort::inputs![input])?;
        let (shape, data) = pred[0].try_extract_tensor::<f32>()?;
        let n = *shape.last().context("识别输出为空")? as usize;
        ensure!(
            n == self.alphabet.len(),
            "字符字典不匹配 {n} / {}",
            self.alphabet.len()
        );
        let mut prev = 0;
        let mut centers = Vec::new();
        let mut text = String::new();
        let mut confidence = 0.;
        let stride = padded as f32 / (data.len() / n) as f32;
        for (t, row) in data.chunks_exact(n).enumerate() {
            let (id, &prob) = row
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            if id != 0 && id != prev {
                text.push_str(&self.alphabet[id]);
                centers.push(
                    ((t as f32 + 0.5) * stride / width as f32).min(1.) * r.w as f32 + r.x as f32,
                );
                confidence += prob;
            }
            prev = id;
        }
        if text.trim().is_empty() || confidence / (centers.len() as f32) < 0.53 {
            return Ok(None);
        }
        // CTC sometimes suppresses English spaces. Restore only wide gaps
        // with a flat background between two Latin letters/digits.
        let mut chars: Vec<char> = text.chars().collect();
        ensure!(centers.len() == chars.len(), "不支持的多字符词条");
        for i in (1..chars.len()).rev() {
            if !chars[i - 1].is_ascii_alphanumeric() || !chars[i].is_ascii_alphanumeric() {
                continue;
            }
            if chars[i - 1].is_ascii_digit() && chars[i].is_ascii_digit() {
                continue;
            }
            let start = centers[i - 1].round() as u32;
            let end = centers[i].round() as u32;
            let mut blank = 0;
            let mut gap = (0, 0);
            for x in start..end {
                let mut low = 255u8;
                let mut high = 0u8;
                for y in r.y..r.y + r.h {
                    let v = img.get_pixel(x, y)[1];
                    low = low.min(v);
                    high = high.max(v);
                }
                if high - low < 35 {
                    blank += 1;
                } else {
                    blank = 0;
                }
                if blank > gap.0 {
                    gap = (blank, x + 1);
                }
            }
            let mid = gap.1 as f32 - gap.0 as f32 / 2.;
            if gap.0 >= 4
                && gap.0 as f32 > r.h as f32 * 0.35
                && mid > centers[i - 1] + 1.
                && mid < centers[i] - 1.
            {
                chars.insert(i, ' ');
                centers.insert(i, mid);
            }
        }
        let text = chars.into_iter().collect();
        let mut edges = vec![r.x as f32];
        edges.extend(centers.windows(2).map(|p| (p[0] + p[1]) / 2.));
        edges.push((r.x + r.w) as f32);
        Ok(Some(Line {
            text,
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
            edges,
        }))
    }
}

fn preprocess(img: &RgbaImage, w: usize, h: usize, pad: usize) -> Result<Tensor<f32>> {
    let scaled = imageops::resize(img, w as u32, h as u32, FilterType::Triangle);
    let mut tensor = vec![0f32; 3 * pad * h];
    for (x, y, px) in scaled.enumerate_pixels() {
        let alpha = px[3] as f32 / 255.;
        for c in 0..3 {
            let bgr = 255. + alpha * (px[2 - c] as f32 - 255.);
            tensor[(c * h + y as usize) * pad + x as usize] = bgr / 127.5 - 1.;
        }
    }
    Ok(Tensor::from_array(([1usize, 3, h, pad], tensor))?)
}

// The detector emits shrunk text areas. Flood-fill the threshold map, expand
// each component in detector coordinates, then map it back to source pixels.
fn components(map: &[f32], dw: usize, dh: usize, w: u32, h: u32) -> Vec<Rect> {
    let mut seen = vec![false; map.len()];
    let mut out = Vec::new();
    let mut todo = Vec::new();
    let sx = w as f32 / dw as f32;
    let sy = h as f32 / dh as f32;
    for start in 0..map.len() {
        if seen[start] || map[start] < 0.3 {
            continue;
        }
        seen[start] = true;
        todo.push(start);
        let (mut l, mut t, mut r, mut b) = (dw, dh, 0, 0);
        let (mut count, mut score) = (0, 0.);
        while let Some(i) = todo.pop() {
            let (x, y) = (i % dw, i / dw);
            l = l.min(x);
            t = t.min(y);
            r = r.max(x + 1);
            b = b.max(y + 1);
            count += 1;
            score += map[i];
            for yy in y.saturating_sub(1)..=(y + 1).min(dh - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(dw - 1) {
                    let j = yy * dw + xx;
                    if !seen[j] && map[j] >= 0.3 {
                        seen[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
        if count < 12 || score < 0.52 * count as f32 || r - l < 3 || b - t < 3 {
            continue;
        }
        let margin = 0.75 * ((r - l) * (b - t)) as f32 / ((r - l) + (b - t)) as f32;
        let x = ((l as f32 - margin) * sx).floor().max(0.) as u32;
        let y = ((t as f32 - margin) * sy).floor().max(0.) as u32;
        let x2 = (((r as f32 + margin) * sx).ceil() as u32).min(w);
        let y2 = (((b as f32 + margin) * sy).ceil() as u32).min(h);
        if x2 > x + 2 && y2 > y + 2 {
            out.push(Rect {
                x,
                y,
                w: x2 - x,
                h: y2 - y,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_ocr() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join(runtime_relative());
        let mut e = Engine::load(&path).unwrap();
        let img = image::load_from_memory(include_bytes!("../../tests/ocr.png"))
            .unwrap()
            .into_rgba8();
        let lines = e.recognize(&img).unwrap();
        assert!(
            lines.iter().any(|l| l.text == "Hello World 12345"),
            "{lines:?}"
        );
        let text = lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<String>()
            .replace(' ', "");
        assert!(text.contains("屏幕截图与文字识别"));
        assert!(text.contains("RongPin2027HelloWorld12345"));
        let mut small = imageops::resize(&img, 390, 105, FilterType::Triangle);
        for _ in 0..2 {
            let rows = e.recognize(&small).unwrap();
            assert!(
                rows.iter().any(|l| l.text == "屏幕截图与文字识别"),
                "{rows:?}"
            );
            imageops::invert(&mut small);
        }
        let blank = RgbaImage::from_pixel(480, 90, image::Rgba([255, 255, 255, 255]));
        assert!(e.recognize(&blank).unwrap().is_empty());
        for l in lines {
            assert_eq!(l.edges.len(), l.text.chars().count() + 1);
            assert!(l.edges.windows(2).all(|p| p[1] > p[0]));
        }
    }
}
