use crate::capture::{Area, Desktop};
use anyhow::{ensure, Context, Result};
use image::RgbaImage;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc,
    },
    thread,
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
    let path = std::env::var_os("PATH").unwrap_or_default();
    let paths = std::iter::once(dir).chain(std::env::split_paths(&path));
    #[cfg(target_os = "macos")]
    let paths = paths.chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    paths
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
    encode(area, gif, stop, report, move || desktop.grab(area))
}

fn encode(
    area: Area,
    gif: bool,
    stop: Receiver<bool>,
    report: impl Fn(String),
    mut grab: impl FnMut() -> Result<RgbaImage> + Send + 'static,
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
    let log = path.with_extension(format!("{ext}.log"));
    let errors = fs::File::create_new(&log).context("无法创建录制日志")?;
    let mut child = command
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(errors))
        .spawn()
        .context("无法启动 FFmpeg")?;
    let mut pipe = child.stdin.take().context("编码器未就绪")?;
    let stopping = Arc::new(AtomicBool::new(false));
    let stop_writer = stopping.clone();
    let (tx, result) = mpsc::channel();
    // Never wait for a blocked pipe on the thread responsible for stopping FFmpeg.
    let started = Instant::now();
    let writer = thread::spawn(move || {
        let mut feed = || -> Result<()> {
            let mut frames = 0u64;
            while frames == 0 || !stop_writer.load(Ordering::Acquire) {
                let frame = grab()?;
                ensure!(frame.dimensions() == (area.w, area.h), "录制尺寸已变化");
                let due = (started.elapsed().as_secs_f64() * fps as f64) as u64 + 1;
                while frames < due {
                    pipe.write_all(&frame)?;
                    frames += 1;
                    if stop_writer.load(Ordering::Acquire) {
                        return Ok(());
                    }
                }
                thread::park_timeout(
                    Duration::from_secs_f64(frames as f64 / fps as f64)
                        .saturating_sub(started.elapsed()),
                );
            }
            Ok(())
        };
        let outcome = feed();
        // Publish the result before EOF, so a successful exit always has a result.
        let _ = tx.send(outcome);
        drop(pipe);
    });
    let mut last = 0;
    let mut request = None;
    let mut deadline = None;
    let mut outcome = None;
    let status = loop {
        if request.is_none() {
            request = match stop.recv_timeout(Duration::from_millis(40)) {
                Ok(save) => Some(save),
                Err(RecvTimeoutError::Disconnected) => Some(false),
                Err(RecvTimeoutError::Timeout) => None,
            };
            if request.is_some() {
                stopping.store(true, Ordering::Release);
                writer.thread().unpark();
                deadline = Some(Instant::now() + Duration::from_secs(12));
            }
        } else {
            thread::sleep(Duration::from_millis(25));
        }
        if outcome.is_none() {
            if let Ok(done) = result.try_recv() {
                outcome = Some(done);
                deadline.get_or_insert_with(|| Instant::now() + Duration::from_secs(12));
            }
        }
        if let Some(status) = child.try_wait()? {
            stopping.store(true, Ordering::Release);
            break Some(status);
        }
        if deadline.is_some_and(|end| Instant::now() >= end) {
            let _ = child.kill();
            thread::spawn(move || {
                let _ = child.wait();
            });
            break None;
        }
        let seconds = started.elapsed().as_secs();
        if request.is_none() && seconds != last {
            last = seconds;
            report(format!(
                "{}   {:02}:{:02}",
                ext.to_uppercase(),
                seconds / 60,
                seconds % 60
            ));
        }
    };
    if request == Some(false) {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&log);
        return Ok(Output::Cancelled);
    }
    let completed = outcome.or_else(|| result.try_recv().ok());
    let error = match (status, completed) {
        (None, _) => Some("编码器结束超时".to_owned()),
        (_, Some(Err(e))) => Some(format!("录制中断：{e}")),
        (Some(exit), Some(Ok(())))
            if exit.success()
                && request == Some(true)
                && fs::metadata(&path).is_ok_and(|m| m.len() > 0) =>
        {
            None
        }
        _ => Some("编码失败，请检查 FFmpeg".to_owned()),
    };
    if let Some(reason) = error {
        if let Ok(mut file) = fs::OpenOptions::new().append(true).open(&log) {
            let _ = writeln!(file, "{reason}");
        }
        anyhow::bail!("{reason}，日志位于 {}", log.display());
    }
    let _ = fs::remove_file(log);
    Ok(Output::File(path))
}

pub fn save_recording(path: &Path, dest: Option<&Path>) -> Result<bool> {
    if let Some(dest) = dest {
        if path != dest {
            fs::copy(path, dest)
                .with_context(|| format!("保存失败，录制保留在 {}", path.display()))?;
            fs::remove_file(path)?;
        }
        Ok(true)
    } else {
        fs::remove_file(path)?;
        Ok(false)
    }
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

#[test]
#[ignore = "requires ffmpeg with libx264, no screen access needed"]
fn synthetic_recording() {
    let a = Area {
        x: 0,
        y: 0,
        w: 81,
        h: 65,
    };
    for gif in [true, false] {
        for save in [true, false] {
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(450));
                tx.send(save).unwrap();
            });
            let output = encode(
                a,
                gif,
                rx,
                |_| {},
                move || {
                    Ok(RgbaImage::from_pixel(
                        a.w,
                        a.h,
                        image::Rgba([40, 120, 160, 255]),
                    ))
                },
            )
            .unwrap();
            if !save {
                assert!(matches!(output, Output::Cancelled));
                continue;
            }
            let Output::File(path) = output else { panic!() };
            let decoded = Command::new(ffmpeg().unwrap())
                .args(["-v", "error", "-i"])
                .arg(&path)
                .args(["-f", "null", "-"])
                .output()
                .unwrap();
            assert!(decoded.status.success() && decoded.stderr.is_empty());
            let dest = path.with_extension("saved");
            assert!(save_recording(&path, Some(&dest)).unwrap());
            assert!(!path.exists());
            fs::remove_file(dest).unwrap();
        }
    }
}
