use crate::{Msg, Proxy};
use anyhow::{Context, Result};
use rongpin_ocr::{runtime_relative, Engine};
use std::{
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Weak,
    },
    thread,
    time::Duration,
};
use tao::window::WindowId;

// Resolve against the installed executable, even when launched from a shortcut.
fn load_engine() -> Result<Engine> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("程序路径不可用")?;
    #[cfg(target_os = "macos")]
    if dir.ends_with("Contents/MacOS") {
        return Engine::load(&dir.join("../Frameworks/libonnxruntime.dylib"));
    }
    Engine::load(&dir.join(runtime_relative()))
}

/// Exercise both bundled models and the installed runtime without opening a window.
pub fn check_installation() -> Result<()> {
    let mut engine = load_engine()?;
    let image = image::load_from_memory(include_bytes!("../tests/ocr.png"))?.into_rgba8();
    let lines = engine.recognize(&image)?;
    anyhow::ensure!(
        lines.iter().any(|l| l.text == "Hello World 12345")
            && lines.iter().any(|l| l.text.contains("屏幕截图与文字识别")),
        "OCR 自检未能识别中英文样本"
    );
    Ok(())
}

pub struct Job {
    pub id: WindowId,
    pub serial: u64,
    pub image: Weak<image::RgbaImage>,
    pub lifetime: Weak<()>,
}

/// Single inference worker. Release model sessions after the pins stop arriving.
/// A queued job carries only a weak reference so a closed pin can be skipped.
pub fn worker(proxy: Proxy) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    thread::spawn(move || {
        let mut engine = None;
        loop {
            let job = match rx.recv_timeout(Duration::from_secs(120)) {
                Ok(j) => j,
                Err(RecvTimeoutError::Timeout) => {
                    engine = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            // History may retain the pixels even after the pin has been closed or replaced.
            if job.lifetime.upgrade().is_none() {
                continue;
            }
            let Some(src) = job.image.upgrade() else {
                continue;
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<_> {
                if engine.is_none() {
                    engine = Some(load_engine()?);
                }
                engine.as_mut().unwrap().recognize_while(
                    &src,
                    || job.lifetime.strong_count() > 0,
                    |boxes| {
                        let _ = proxy.send_event(Msg::Detected(job.id, job.serial, boxes.to_vec()));
                    },
                )
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("ONNX Runtime 加载失败，请检查运行库版本")));
            if job.lifetime.strong_count() > 0 {
                let _ = proxy.send_event(Msg::Recognized(job.id, job.serial, result));
            }
        }
    });
    tx
}
