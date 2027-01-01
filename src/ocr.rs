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
                    let exe = std::env::current_exe()?;
                    let lib = exe
                        .parent()
                        .context("程序路径不可用")?
                        .join(runtime_relative());
                    engine = Some(Engine::load(&lib)?);
                }
                engine.as_mut().unwrap().recognize(&src)
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("ONNX Runtime 加载失败，请检查运行库版本")));
            let _ = proxy.send_event(Msg::Recognized(job.id, job.serial, result));
        }
    });
    tx
}
