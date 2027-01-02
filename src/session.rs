use crate::capture::{Area, Desktop};
use anyhow::{ensure, Context, Result};
use image::RgbaImage;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

pub enum Output {
    Image(RgbaImage),
    File(PathBuf),
    Cancelled,
}

/// Compare sampled horizontal strips, ignoring the scroll bar. Reject ambiguous
/// blank matches, upward movement and page changes without useful overlap.
fn displacement(prev: &RgbaImage, next: &RgbaImage) -> Option<u32> {
    let (w, h) = prev.dimensions();
    if next.dimensions() != (w, h) || h < 40 || w < 40 {
        return None;
    }
    let step = (w / 56).max(1) as usize;
    let score = |d: u32| {
        let mut err = 0u64;
        let mut count = 0;
        let mut detail = 0;
        let span = h - d;
        for k in 1..=28 {
            let y = k * span / 30;
            let mut last = None;
            for x in (w / 30..w - w / 24).step_by(step) {
                let a = prev.get_pixel(x, y + d).0;
                let b = next.get_pixel(x, y).0;
                let delta = (0..3).map(|i| a[i].abs_diff(b[i]) as u64).sum::<u64>();
                if let Some(p) = last {
                    if b[1].abs_diff(p) > 15 {
                        detail += 1;
                    }
                }
                last = Some(b[1]);
                err += delta.min(240);
                count += 1;
            }
        }
        (err * 100 / count, detail)
    };
    let still = score(0).0;
    if still < 55 {
        return None;
    }
    let mut best = (still.min(1200), 0);
    for d in 1..=h * 4 / 5 {
        let (err, detail) = score(d);
        if err < best.0 && detail >= 6 {
            best = (err, d);
            if err == 0 {
                break;
            }
        }
    }
    (best.1 != 0 && best.0 * 2 < still).then_some(best.1)
}

pub fn scroll(
    desktop: Desktop,
    area: Area,
    stop: Receiver<bool>,
    report: impl Fn(String),
) -> Result<Output> {
    ensure!(
        area.w >= 80 && area.h >= 100,
        "长截图选区至少需要 80 × 100 像素"
    );
    let mut last = desktop.grab(area)?;
    let mut bytes = last.clone().into_raw();
    let mut total = area.h;
    let mut tip = String::new();
    loop {
        match stop.recv_timeout(Duration::from_millis(245)) {
            Ok(true) => break,
            Err(RecvTimeoutError::Timeout) => {}
            _ => return Ok(Output::Cancelled),
        }
        let current = desktop.grab(area)?;
        if current == last {
            continue;
        }
        if let Some(d) = displacement(&last, &current) {
            if total + d > 30000 || (total + d) as u64 * area.w as u64 > 40_000_000 {
                break;
            }
            bytes.extend_from_slice(&current.as_raw()[((area.h - d) * area.w * 4) as usize..]);
            total += d;
            last = current;
            tip = format!("已拼接 · {total} px");
            report(tip.clone());
        } else if tip != "请稍微回滚，保持重叠" {
            tip = "请稍微回滚，保持重叠".to_string();
            report(tip.clone());
        }
    }
    Ok(Output::Image(
        RgbaImage::from_raw(area.w, total, bytes).context("合成长图失败")?,
    ))
}

pub fn ffmpeg() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_owned();
    std::iter::once(dir)
        .chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ))
        .filter(|p| p.is_absolute())
        .map(|p| {
            p.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|p| p.is_file())
}

pub fn record(
    desktop: Desktop,
    area: Area,
    gif: bool,
    stop: Receiver<bool>,
    report: impl Fn(String),
) -> Result<Output> {
    let exe = ffmpeg().context("未找到 FFmpeg，请将它放到 RongPin 可执行文件旁边")?;
    let ext = if gif { "gif" } else { "mp4" };
    let path = std::env::temp_dir().join(format!(
        "RongPin-{}-{}.{ext}",
        std::process::id(),
        crate::stamp()
    ));
    let fps = if gif { 10 } else { 20 };
    let mut command = Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
    command.args([
        "-nostdin",
        "-loglevel",
        "error",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        &format!("{}x{}", area.w, area.h),
        "-framerate",
        &fps.to_string(),
        "-i",
        "pipe:0",
        "-an",
    ]);
    if gif {
        command.args([
            "-vf",
            "split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=bayer",
            "-loop",
            "0",
        ]);
    } else {
        command.args([
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
    }
    let mut child = command
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("无法启动 FFmpeg")?;
    let result = (|| -> Result<bool> {
        let mut pipe = child.stdin.take().context("编码器未就绪")?;
        let started = Instant::now();
        let mut frames = 0;
        let mut last = 0;
        loop {
            let frame = desktop.grab(area)?;
            let due = (started.elapsed().as_secs_f64() * fps as f64) as u64 + 1;
            while frames < due {
                pipe.write_all(&frame)?;
                frames += 1;
            }
            let seconds = started.elapsed().as_secs();
            if seconds != last {
                last = seconds;
                report(format!(
                    "{}   {:02}:{:02}",
                    ext.to_uppercase(),
                    seconds / 60,
                    seconds % 60
                ));
            }
            let wait = Duration::from_secs_f64(frames as f64 / fps as f64)
                .saturating_sub(started.elapsed());
            match stop.recv_timeout(wait) {
                Ok(done) => return Ok(done),
                Err(RecvTimeoutError::Disconnected) => return Ok(false),
                _ => {}
            }
        }
    })();
    let status = child.wait()?;
    if !matches!(result, Ok(true)) || !status.success() {
        let _ = fs::remove_file(&path);
    }
    if !result.context("录制失败，请检查 FFmpeg 或磁盘空间")? {
        return Ok(Output::Cancelled);
    }
    ensure!(status.success(), "编码失败，请检查 FFmpeg 的编码器支持");
    Ok(Output::File(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlap() {
        let page = RgbaImage::from_fn(200, 500, |x, y| {
            image::Rgba([(x * y % 239) as u8, ((x + y * y) % 251) as u8, 33, 255])
        });
        let a = image::imageops::crop_imm(&page, 0, 0, 200, 300).to_image();
        let b = image::imageops::crop_imm(&page, 0, 107, 200, 300).to_image();
        assert_eq!(displacement(&a, &b), Some(107));
        assert_eq!(displacement(&a, &a), None);
        assert_eq!(displacement(&b, &a), None);
    }
    #[test]
    fn blank() {
        let a = RgbaImage::new(100, 180);
        assert_eq!(displacement(&a, &a), None);
    }
}
#[test]
#[ignore = "requires a desktop session and ffmpeg with libx264"]
fn recording_smoke_test() {
    for gif in [true, false] {
        let a = Area {
            x: 0,
            y: 0,
            w: 81,
            h: 65,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            let _ = tx.send(true);
        });
        let Output::File(path) = record(Desktop::current().unwrap(), a, gif, rx, |_| {}).unwrap()
        else {
            panic!()
        };
        let output = Command::new(ffmpeg().unwrap())
            .args(["-loglevel", "error", "-i"])
            .arg(&path)
            .args(["-f", "null", "-"])
            .output()
            .unwrap();
        let data = fs::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert!(output.status.success() && output.stderr.is_empty());
        assert!(if gif {
            data.starts_with(b"GIF")
        } else {
            &data[4..8] == b"ftyp"
        });
    }
}
