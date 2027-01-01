#![windows_subsystem = "windows"]
mod capture;
mod keys;
mod media;
mod ocr;
mod pins;
mod session;
mod tray;
use std::sync::Arc;
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;

use anyhow::{ensure, Context, Result};
use capture::Area;
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use media::Photo;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Icon, Window, WindowBuilder, WindowId},
};
#[cfg(windows)]
use windows::{
    core::w,
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::{
            DwmFlush, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED,
            DWMWINDOWATTRIBUTE,
        },
        UI::WindowsAndMessaging::*,
    },
};
use wry::{WebContext, WebView, WebViewBuilder};

enum Msg {
    Command(Option<WindowId>, Value),
    Hotkey(u32),
    Recognized(WindowId, u64, Result<Vec<rongpin_ocr::Line>>),
    Timeout(u64),
    RetryKeys,
    Shot(Result<(Photo, Value)>),
    Done(Result<session::Output>),
    Reply(Value),
}
type Proxy = EventLoopProxy<Msg>;
type Target = EventLoopWindowTarget<Msg>;
fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
fn action(name: &str) -> Msg {
    Msg::Command(None, json!({"cmd":name}))
}

fn icon() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../assets/rongpin.ico"))
        .unwrap()
        .into_rgba8()
}

#[cfg(windows)]
fn set_dwm_flag(win: &Window, attribute: DWMWINDOWATTRIBUTE, enabled: bool) -> bool {
    let value = i32::from(enabled);
    unsafe {
        DwmSetWindowAttribute(
            HWND(win.hwnd() as _),
            attribute,
            (&value as *const i32).cast(),
            std::mem::size_of_val(&value) as u32,
        )
        .is_ok()
    }
}

struct View {
    web: WebView,
    win: Window,
    frame: u64,
    awaiting_frame: bool,
}
impl View {
    fn new(target: &Target, proxy: &Proxy, context: &mut WebContext, pin: bool) -> Result<Self> {
        let img = icon();
        let (w, h) = img.dimensions();
        let builder = WindowBuilder::new();
        #[cfg(windows)]
        let builder = builder
            .with_skip_taskbar(true)
            .with_undecorated_shadow(false)
            .with_transparent(true);
        let win = builder
            .with_title(if pin {
                "RongPin · 贴图"
            } else {
                "RongPin · 捕获"
            })
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top(pin)
            .with_window_icon(Some(Icon::from_rgba(img.into_raw(), w, h)?))
            .build(target)?;
        #[cfg(windows)]
        set_dwm_flag(&win, DWMWA_TRANSITIONS_FORCEDISABLED, true);
        let id = win.id();
        let p = proxy.clone();
        let html = if pin {
            include_str!("../ui/pin.html").replace("/*PIN*/", include_str!("../ui/pin.js"))
        } else {
            include_str!("../ui/index.html")
                .replace("/*STYLE*/", include_str!("../ui/style.css"))
                .replace("/*CARD*/", include_str!("../ui/card.js"))
                .replace("/*APP*/", include_str!("../ui/app.js"))
        };
        let builder = WebViewBuilder::new_with_web_context(context);
        #[cfg(windows)]
        let builder = builder
            .with_browser_accelerator_keys(false)
            .with_transparent(true);
        let builder = builder
            .with_initialization_script(include_str!("../ui/presentation.js"))
            .with_hotkeys_zoom(false)
            .with_devtools(false)
            .with_navigation_handler(|url| {
                url == "about:blank" || url.starts_with("data:text/html")
            })
            .with_ipc_handler(move |r| {
                if let Ok(v) = serde_json::from_str(r.body()) {
                    let _ = p.send_event(Msg::Command(Some(id), v));
                }
            })
            .with_html(html);
        #[cfg(not(target_os = "linux"))]
        let web = builder.build(&win)?;
        #[cfg(target_os = "linux")]
        let web = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            builder.build_gtk(win.default_vbox().context("GTK 容器不可用")?)?
        };
        Ok(Self {
            web,
            win,
            frame: 0,
            awaiting_frame: false,
        })
    }
    fn send(&self, v: Value) {
        let _ = self.web.evaluate_script(&format!("window.receive({v})"));
    }
    // Require a matching first-frame acknowledgement for every presentation.
    // The same host is reused for capture, settings, notifications and recording.
    fn prepare(&mut self, data: &mut Value) {
        #[cfg(windows)]
        self.low_memory(false);
        // A reused WebView can retain its last GPU surface while hidden. Let
        // it render at the new bounds without exposing the previous screenshot.
        #[cfg(windows)]
        if self.frame > 0 && !self.win.is_visible() && set_dwm_flag(&self.win, DWMWA_CLOAK, true) {
            self.win.set_visible(true);
        }
        self.frame += 1;
        self.awaiting_frame = true;
        data["frame"] = json!(self.frame);
    }
    fn present(&mut self, mut data: Value) {
        self.prepare(&mut data);
        self.send(data);
    }
    fn present_image(&mut self, mut data: Value, img: &Photo) -> Result<()> {
        self.prepare(&mut data);
        data["pixels"] = json!([img.width(), img.height()]);
        #[cfg(windows)]
        if media::share(&self.web, img, &data).is_ok() {
            return Ok(());
        }
        data["src"] = json!(media::encode(img)?);
        self.send(data);
        Ok(())
    }
    #[cfg(windows)]
    fn low_memory(&self, idle: bool) {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;
        use wry::WebViewExtWindows;
        unsafe {
            if let Ok(core) = self
                .web
                .controller()
                .CoreWebView2()
                .and_then(|v| v.cast::<ICoreWebView2_19>())
            {
                let _ = core.SetMemoryUsageTargetLevel(if idle {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                });
            }
        }
    }
    fn conceal(&mut self) {
        self.awaiting_frame = false;
        self.win.set_visible(false);
    }
    fn reveal(&mut self, message: &Value) -> bool {
        if !self.awaiting_frame || message["frame"].as_u64() != Some(self.frame) {
            return false;
        }
        self.awaiting_frame = false;
        self.win.set_minimized(false);
        self.win.set_visible(true);
        #[cfg(windows)]
        unsafe {
            if self.frame > 1 {
                let _ = DwmFlush();
                set_dwm_flag(&self.win, DWMWA_CLOAK, false);
            }
            let _ = SetForegroundWindow(HWND(self.win.hwnd() as _));
        }
        self.win.set_focus();
        let _ = self.web.focus();
        true
    }
    fn place(&self, a: Area) {
        self.win.set_outer_position(PhysicalPosition::new(a.x, a.y));
        self.win.set_inner_size(PhysicalSize::new(a.w, a.h));
    }
}
struct Pin {
    view: View,
    src: Photo,
    serial: u64,
    select_all: bool,
    lifetime: Arc<()>,
    undo: Option<(Photo, f64)>,
    w: u32,
    h: u32,
    scale: f64,
    thumbnail: bool,
    through: bool,
    top: bool,
}
struct App {
    view: View,
    pins: HashMap<WindowId, Pin>,
    handoff: Option<WindowId>,
    ctx: WebContext,
    proxy: Proxy,
    keys: keys::Keys,
    tray: tray::Tray,
    worker: mpsc::Sender<ocr::Job>,
    serial: u64,
    history: Vec<Photo>,
    original: Option<Photo>,
    last_area: Option<Area>,
    last_closed: Option<Photo>,
    quick_dir: Option<PathBuf>,
    recent_index: Option<usize>,
    timeout: u64,
    mode: &'static str,

    stop: Option<mpsc::Sender<bool>>,
    screen: Area,
}

impl App {
    fn retry_later(&self) {
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(5));
            let _ = proxy.send_event(Msg::RetryKeys);
        });
    }
    fn hide(&mut self) {
        self.mode = "idle";
        self.recent_index = None;
        self.original = None;
        self.view.conceal();
        if let Some(id) = self.handoff.take() {
            self.pins.remove(&id);
        }
        self.view.win.set_content_protection(false);
        self.view.win.set_always_on_top(false);
        self.view.send(json!({"type":"reset"}));
        #[cfg(windows)]
        self.view.low_memory(true);
    }
    fn popup(&mut self, target: &Target, v: Value, bind: bool) {
        let win = &self.view.win;
        let Some(m) = win.primary_monitor() else {
            return;
        };

        let pos = target.cursor_position().unwrap_or_default();
        let near = target
            .available_monitors()
            .find(|m| {
                let p = m.position();
                let size = m.size();
                pos.x >= p.x as f64
                    && pos.y >= p.y as f64
                    && pos.x < (p.x + size.width as i32) as f64
                    && pos.y < (p.y + size.height as i32) as f64
            })
            .unwrap_or(m);
        let s = near.scale_factor();
        let (w, h) = (
            (340. * s) as u32,
            ((if bind { 76. } else { 60. }) * s) as u32,
        );
        let p = near.position();
        let size = near.size();
        let x =
            (pos.x as i32 - w as i32 / 2).clamp(p.x, (p.x + size.width as i32 - w as i32).max(p.x));
        let y = (pos.y as i32 - h as i32 - 20)
            .clamp(p.y, (p.y + size.height as i32 - h as i32).max(p.y));
        self.view.place(Area { x, y, w, h });
        self.mode = if bind { "bind" } else { "notice" };
        win.set_always_on_top(true);
        self.view.present(v);
        self.timeout += 1;
        let seq = self.timeout;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(if bind { 20000 } else { 2400 }));
            let _ = proxy.send_event(Msg::Timeout(seq));
        });
    }
    fn notice(&mut self, target: &Target, text: &str) {
        self.popup(target, json!({"type":"notice","text":text}), false);
    }
    fn start(&mut self, kind: String, delay: Duration) {
        if self.mode != "idle" {
            return;
        }
        self.mode = "loading";
        let proxy = self.proxy.clone();
        let area = capture::desktop();
        self.screen = area;
        thread::spawn(move || {
            if !delay.is_zero() {
                thread::sleep(delay);
            }
            let shot = capture::grab(area).map(|img| {
                let windows = capture::windows_on_screen();
                (
                    Arc::new(img),
                    json!({
                        "type": "screen",
                        "area": area,
                        "windows": windows,
                        "kind": kind
                    }),
                )
            });
            let _ = proxy.send_event(Msg::Shot(shot));
        });
    }
    fn editor(&mut self, img: Photo, mut data: Value) -> Result<()> {
        if self.mode == "idle" {
            self.screen = capture::desktop();
        }
        self.mode = "editor";
        self.view.conceal();
        let win = &self.view.win;
        win.set_content_protection(false);
        #[cfg(windows)]
        win.set_undecorated_shadow(false);
        win.set_always_on_top(true);
        self.view.place(self.screen);
        if let Ok(pos) = win.cursor_position() {
            data["cursor"] = json!({"x":pos.x-self.screen.x as f64,"y":pos.y-self.screen.y as f64});
        }
        if data["type"] == "screen" {
            data["lastArea"] = json!(self.last_area);
        }
        if let Err(e) = self.view.present_image(data, &img) {
            self.hide();
            return Err(e);
        }
        self.original = Some(img);
        Ok(())
    }
    fn pin(
        &mut self,
        target: &Target,
        src: Photo,
        at: Option<Area>,
        select_all: bool,
    ) -> Result<()> {
        let (w, h) = src.dimensions();
        let view = View::new(target, &self.proxy, &mut self.ctx, true)?;
        let m = view.win.primary_monitor().context("找不到显示器")?;
        let mut scale = (m.size().width as f64 * 0.7 / w as f64)
            .min(m.size().height as f64 * 0.7 / h as f64)
            .min(1.);
        if at.is_some() {
            scale = 1.0;
        }
        let (width, height) = pin_size(w, h, scale);
        let offset = (self.pins.len() % 6) as i32 * 18;
        view.place(Area {
            x: at.map_or(
                m.position().x + (m.size().width as i32 - width as i32) / 2 + offset,
                |r| self.screen.x + r.x,
            ),
            y: at.map_or(
                m.position().y + (m.size().height as i32 - height as i32) / 2 + offset,
                |r| self.screen.y + r.y,
            ),
            w: width,
            h: height,
        });
        self.serial += 1;
        if self.mode == "editor" {
            self.handoff = Some(view.win.id());
        }
        self.pins.insert(
            view.win.id(),
            Pin {
                view,
                src,
                serial: self.serial,
                select_all,
                lifetime: Arc::new(()),
                undo: None,
                w,
                h,
                scale,
                thumbnail: false,
                through: false,
                top: true,
            },
        );
        Ok(())
    }
    fn remove_pin(&mut self, id: WindowId) {
        if let Some(p) = self.pins.remove(&id) {
            if self.handoff != Some(id) {
                self.last_closed = Some(p.src);
            }
        }
        if self.handoff == Some(id) {
            self.handoff = None;
            self.hide();
        }
    }
    fn pin_command(&mut self, id: WindowId, cmd: &str, v: &Value) -> Result<()> {
        let Some(p) = self.pins.get_mut(&id) else {
            return Ok(());
        };
        match cmd {
            "replace" | "rotateRight" | "rotateLeft" | "flipX" | "flipY" | "gray" | "invert"
            | "crop" | "undo" => {
                p.transform(cmd, v)?;
                p.lifetime = Arc::new(());
                self.serial += 1;
                p.serial = self.serial;
                p.select_all = false;
                return self.pin_command(id, "ready", v);
            }
            "ready" => {
                p.view
                    .present_image(json!({"selectAll":p.select_all}), &p.src)?;
                self.worker
                    .send(ocr::Job {
                        id,
                        serial: p.serial,
                        image: Arc::downgrade(&p.src),
                        lifetime: Arc::downgrade(&p.lifetime),
                    })
                    .map_err(|_| anyhow::anyhow!("识别线程已停止"))?;
            }
            "display" => {
                if p.view.reveal(v) && self.handoff == Some(id) {
                    // Keep the frozen selection underneath until the visible
                    // WebView has had a chance to submit its first frame.
                    p.view.send(json!({"shown":true}));
                }
            }
            "painted" if self.handoff == Some(id) => {
                self.handoff = None;
                #[cfg(windows)]
                unsafe {
                    let _ = DwmFlush();
                }
                self.hide();
            }
            "decodeError" => {
                self.pins.remove(&id);
                if self.handoff == Some(id) {
                    self.handoff = None;
                }
                anyhow::bail!("贴图加载失败，请重试");
            }
            "close" => {
                if v["destroy"] == true {
                    self.pins.remove(&id);
                }
                self.remove_pin(id);
            }
            "edit" if self.mode == "idle" => {
                let img = p.src.clone();
                self.editor(img, json!({"type":"image"}))?;
            }
            "quickSave" => {
                if media::quick_save(&mut self.quick_dir, &p.src)? {
                    p.view.send(json!({"tip":"已保存到快速保存目录"}));
                }
            }
            "drag" => {
                let _ = p.view.win.drag_window();
            }
            "zoom" | "reset" | "thumb" | "nudge" | "through" | "top" => p.control(cmd, v)?,
            "copy" => {
                media::copy(&p.src)?;
                p.view.send(json!({"tip":"已复制"}));
            }
            "save" => {
                media::save(&p.view.win, &p.src)?;
            }
            "copyText" => {
                if let Some(text) = v["text"].as_str().filter(|s| !s.is_empty()) {
                    arboard::Clipboard::new()?.set_text(text.to_owned())?;
                    p.view.send(json!({"tip":"文字已复制"}));
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn begin_session(&mut self, kind: String, v: &Value) -> Result<()> {
        ensure!(self.mode == "editor", "请先选择截图区域");
        let mut a: Area = serde_json::from_value(v["area"].clone())?;
        a.x += self.screen.x;
        a.y += self.screen.y;
        ensure!(a.w >= 8 && a.h >= 8, "选区过小");
        if kind == "scroll" {
            ensure!(a.w >= 80 && a.h >= 100, "长截图选区至少需要 80 × 100 像素");
        }
        if kind != "scroll" {
            ensure!(
                session::ffmpeg().is_some(),
                "录制需要 ffmpeg.exe，请放在程序旁边"
            );
        }
        self.view.conceal();
        let win = &self.view.win;
        self.mode = "session";
        self.original = None;
        win.set_content_protection(true);
        let s = win.scale_factor();
        let (w, h) = ((394. * s) as u32, (58. * s) as u32);
        let screen = self.screen;
        let right = screen.x + (screen.w.saturating_sub(w)) as i32;
        let bottom = screen.y + (screen.h.saturating_sub(h)) as i32;
        let below = a.y + a.h as i32 + 12;
        let y = if below <= bottom {
            below
        } else {
            (a.y - h as i32 - 12).max(screen.y + 8)
        };
        self.view.place(Area {
            x: a.x.clamp(screen.x, right),
            y,
            w,
            h,
        });
        self.view.present(json!({"type":"session","kind":kind}));
        let (tx, rx) = mpsc::channel();
        self.stop = Some(tx);
        let p = self.proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(320));
            let report = |text: String| {
                let _ = p.send_event(Msg::Reply(json!({"type":"progress","text":text})));
            };
            let result = if kind == "scroll" {
                session::scroll(a, rx, report)
            } else {
                session::record(a, kind == "gif", rx, report)
            };
            let _ = p.send_event(Msg::Done(result));
        });
        Ok(())
    }
    fn stop(&mut self, save: bool) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(save);
        }
    }
    fn handle(&mut self, msg: Msg, target: &Target, flow: &mut ControlFlow) -> Result<()> {
        let via_hotkey = matches!(&msg, Msg::Hotkey(_));
        let (id, v) = match msg {
            Msg::Command(id, v) => (id, v),
            Msg::RetryKeys => {
                if self.keys.retry() {
                    self.tray.refresh(&self.keys);
                }
                if self.keys.has_conflict() {
                    self.retry_later();
                }
                return Ok(());
            }
            Msg::Timeout(seq) => {
                if seq == self.timeout && matches!(self.mode, "bind" | "notice") {
                    self.hide();
                }
                return Ok(());
            }
            Msg::Recognized(id, serial, result) => {
                if let Some(pin) = self.pins.get(&id).filter(|p| p.serial == serial) {
                    match result {
                        Ok(lines) => pin.view.send(json!({"lines":lines})),
                        Err(e) => pin.view.send(json!({"error":format!("{e:#}")})),
                    }
                }
                return Ok(());
            }
            Msg::Hotkey(code) => {
                if self.mode == "bind" {
                    return Ok(());
                }
                let Some(name) = self.keys.action(code) else {
                    return Ok(());
                };
                (None, json!({"cmd":name}))
            }
            Msg::Shot(result) => {
                if self.mode == "loading" {
                    let (img, data) = result?;
                    self.editor(img, data)?;
                }
                return Ok(());
            }
            Msg::Reply(data) => {
                self.view.send(data);
                return Ok(());
            }
            Msg::Done(result) => {
                self.stop = None;
                match result? {
                    session::Output::Cancelled => self.hide(),
                    session::Output::Image(img) => {
                        self.editor(Arc::new(img), json!({"type":"image"}))?
                    }
                    session::Output::File(path) => {
                        self.hide();
                        let ext = path.extension().unwrap().to_string_lossy();
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_title("保存录制")
                            .add_filter(ext.to_uppercase(), &[&*ext])
                            .set_file_name(format!("RongPin-{}.{ext}", stamp()))
                            .save_file()
                        {
                            if dest != path {
                                fs::copy(&path, dest).with_context(|| {
                                    format!("保存失败，录制文件保留在 {}", path.display())
                                })?;
                                fs::remove_file(&path)?;
                            }
                            self.notice(target, "录制已保存");
                        } else {
                            fs::remove_file(path)?;
                            self.notice(target, "已取消保存");
                        }
                    }
                }
                return Ok(());
            }
        };
        let cmd = v["cmd"].as_str().unwrap_or("");
        if let Some(id) = id.filter(|&id| id != self.view.win.id()) {
            if let Err(e) = self.pin_command(id, cmd, &v) {
                if cmd == "ready" {
                    self.pins.remove(&id);
                    if self.handoff == Some(id) {
                        self.handoff = None;
                    }
                    return Err(e);
                }
                if let Some(p) = self.pins.get(&id) {
                    p.view.send(json!({"tip":format!("{e:#}")}));
                } else {
                    return Err(e);
                }
            }
            #[cfg(feature = "pin-demo")]
            if cmd == "close" && self.pins.is_empty() {
                *flow = ControlFlow::Exit;
            }
            return Ok(());
        }
        if cmd == "display" {
            if id == Some(self.view.win.id()) {
                self.view.reveal(&v);
            }
            return Ok(());
        }
        if self.mode == "notice" && cmd != "cancel" {
            self.hide();
        }
        if self.mode == "bind" && id.is_none() && cmd != "quit" {
            self.hide();
        }
        if id.is_none()
            && !matches!(self.mode, "idle" | "init")
            && !matches!(cmd, "quit" | "closePins")
        {
            if self.mode == "session" && matches!(cmd, "scroll" | "record") {
                self.stop(true);
            } else if self.mode == "editor" && cmd == "clipPin" {
                self.view.send(json!({"type":"pinSelection"}));
            }
            return Ok(());
        }
        let index = |prefix: &str| {
            cmd.strip_prefix(prefix)
                .and_then(|s| s.parse::<usize>().ok())
        };
        if let Some(i) = index("bind").filter(|&i| i < keys::ACTIONS.len()) {
            self.popup(
                target,
                json!({"type":"bind","i":i,"label":tray::LABELS[i],"key":self.keys.label(i)}),
                true,
            );
            return Ok(());
        }
        if let Some(i) = index("delay") {
            self.tray.set_delay(i);
            return Ok(());
        }
        if let Some(i) = index("recent") {
            if let Some(src) = self.history.get(i) {
                self.recent_index = Some(i);
                self.editor(src.clone(), json!({"type":"image"}))?;
            }
            return Ok(());
        }

        match cmd {
            "ready" => {
                if self.mode == "init" {
                    self.hide();
                    if self.keys.has_conflict() {
                        self.retry_later();
                    }
                    #[cfg(feature = "pin-demo")]
                    {
                        let img = image::load_from_memory(include_bytes!("../tests/ocr.png"))?
                            .into_rgba8();
                        self.editor(Arc::new(img), json!({"type":"image"}))?;
                    }
                }
            }
            "key" => {
                self.keys.update(
                    v["i"].as_u64().context("无效快捷键")? as usize,
                    v["key"].as_str().unwrap_or(""),
                )?;
                self.tray.refresh(&self.keys);
                self.notice(target, "快捷键已更新");
            }
            "cancel" => {
                self.hide();
                #[cfg(feature = "pin-demo")]
                if self.pins.is_empty() {
                    *flow = ControlFlow::Exit;
                }
            }
            "cursor" if self.mode == "editor" => {
                if let Ok(pos) = target.cursor_position() {
                    let delta = |key: &str| v[key].as_i64().unwrap_or(0).clamp(-1, 1) as f64;
                    let _ = self.view.win.set_cursor_position(PhysicalPosition::new(
                        pos.x - self.screen.x as f64 + delta("x"),
                        pos.y - self.screen.y as f64 + delta("y"),
                    ));
                }
            }
            "drag" => {
                let _ = self.view.win.drag_window();
            }
            "quit" => {
                if self.mode == "session" {
                    self.stop(true);
                } else {
                    *flow = ControlFlow::Exit;
                }
            }
            "togglePins" => self.toggle_pins(),
            "recover" => {
                if let Some(src) = self.last_closed.clone() {
                    self.pin(target, src, None, false)?;
                    self.last_closed = None;
                }
            }
            "unlock" => {
                for p in self.pins.values_mut() {
                    if p.through {
                        p.control("through", &Value::Null)?;
                    }
                }
            }
            "rescue" => {
                for p in self.pins.values() {
                    p.rescue(target);
                }
            }
            "saveFolder" => {
                if let Some(dir) = media::choose_folder() {
                    self.quick_dir = Some(dir);
                }
            }
            "history" if self.mode == "editor" => {
                let prev = v["older"] == true;
                let i = match self.recent_index {
                    None if prev => 0,
                    Some(n) if prev => n + 1,
                    Some(n) if n > 0 => n - 1,
                    _ => self.history.len(),
                };
                if let Some(src) = self.history.get(i).cloned() {
                    self.recent_index = Some(i);
                    self.editor(src, json!({"type":"image"}))?;
                } else {
                    self.view.send(json!({"type":"tip","text":"没有更多记录"}));
                }
            }
            "closePins" => {
                if self.handoff.is_some() {
                    self.hide();
                }
                self.pins.clear();
                self.last_closed = None;
            }
            "clear" => {
                self.history.clear();
                self.last_closed = None;
                self.last_area = None;
                self.tray.history(&self.history)?;
            }
            "capture" | "quickCopy" | "full" | "ocr" | "scroll" | "record" => {
                // Only the tray needs time to dismiss its menu before grabbing.
                let delay = if self.tray.delay == 0 && !via_hotkey {
                    Duration::from_millis(145)
                } else {
                    Duration::from_secs(self.tray.delay)
                };
                self.start(cmd.to_owned(), delay)
            }
            "open" | "openPin" => {
                if let Some(uri) = media::open()? {
                    if cmd == "openPin" {
                        self.pin(target, uri, None, false)?;
                    } else {
                        self.editor(uri, json!({"type":"image"}))?;
                    }
                }
            }
            "paste" => self.editor(Arc::new(media::clipboard()?), json!({"type":"image"}))?,
            "clipPin" => self.paste_pin(target)?,
            "cardError" => anyhow::bail!("便签内容太长，请分段复制"),
            "card" if id == Some(self.view.win.id()) && self.mode == "idle" => {
                self.pin(
                    target,
                    Arc::new(media::decode(v["src"].as_str().context("便签生成失败")?)?),
                    None,
                    false,
                )?;
            }
            "session" => {
                self.begin_session(v["kind"].as_str().unwrap_or("scroll").to_string(), &v)?
            }
            "stop" => self.stop(v["save"].as_bool().unwrap_or(false)),
            "color" => {
                arboard::Clipboard::new()?.set_text(v["text"].as_str().unwrap_or(""))?;
                self.hide();
            }
            "pin" | "pickText" | "copy" | "save" | "quickSave" => {
                if self.mode != "editor" || v["frame"].as_u64() != Some(self.view.frame) {
                    return Ok(());
                }
                let area: Area = serde_json::from_value(v["area"].clone())?;
                let at = if v["file"] == true { None } else { Some(area) };
                let src = if let Some(s) = v["src"].as_str() {
                    Arc::new(media::decode(s)?)
                } else {
                    media::crop(self.original.as_ref().context("原图已释放")?, area)?
                };
                if cmd == "pin" || cmd == "pickText" {
                    self.pin(target, src.clone(), at, cmd == "pickText")?;
                } else if cmd == "copy" {
                    media::copy(&src)?;
                } else if !(if cmd == "quickSave" {
                    media::quick_save(&mut self.quick_dir, &src)?
                } else {
                    media::save(&self.view.win, &src)?
                }) {
                    self.view.send(json!({"type":"abort"}));
                    return Ok(());
                }
                if self.handoff.is_none() {
                    self.hide();
                }
                if at.is_some() {
                    self.last_area = at;
                }
                if cmd == "quickSave" {
                    self.notice(target, "已保存到快速保存目录");
                }
                self.history.retain(|s| s != &src);
                self.history.insert(0, src);
                self.history.truncate(5);
                while self.history.len() > 1
                    && self.history.iter().map(|s| s.len()).sum::<usize>() > 75_000_000
                {
                    self.history.pop();
                }
                self.tray.history(&self.history)?;
            }
            _ => {}
        }
        Ok(())
    }
}
fn pin_size(w: u32, h: u32, s: f64) -> (u32, u32) {
    (
        ((w as f64 * s) as u32).max(64),
        ((h as f64 * s) as u32).max(42),
    )
}

fn run() -> Result<()> {
    #[cfg(windows)]
    unsafe {
        if FindWindowW(None, w!("RongPin · 捕获")).is_ok() {
            return Ok(());
        }
    }
    let ev = EventLoopBuilder::<Msg>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let ev = {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        let mut ev = ev;
        ev.set_activation_policy(ActivationPolicy::Accessory);
        ev
    };

    let proxy = ev.create_proxy();
    #[cfg(windows)]
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("缺少本地数据目录")?)
        .join("RongPin");
    #[cfg(not(windows))]
    let dir =
        PathBuf::from(std::env::var_os("HOME").context("HOME 未设置")?).join(".config/RongPin");
    fs::create_dir_all(&dir)?;
    let mut ctx = WebContext::new(Some(dir.join("WebView")));
    let keys = keys::Keys::new(dir)?;
    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = p.send_event(Msg::Hotkey(e.id));
        }
    }));
    let view = View::new(&ev, &proxy, &mut ctx, false)?;
    let mut app = App {
        view,
        ctx,
        tray: tray::Tray::new(&proxy, &keys)?,
        worker: ocr::worker(proxy.clone()),
        serial: 0,
        history: vec![],
        original: None,
        last_area: None,
        last_closed: None,
        quick_dir: None,
        recent_index: None,
        timeout: 0,
        keys,
        pins: HashMap::new(),
        handoff: None,

        proxy,
        mode: "init",

        stop: None,
        screen: capture::desktop(),
    };
    ev.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } => {
                if window_id == app.view.win.id() {
                    if app.mode == "session" {
                        app.stop(true);
                    } else {
                        app.hide();
                    }
                } else {
                    app.remove_pin(window_id);
                }
            }
            Event::UserEvent(msg) => {
                if let Err(e) = app.handle(msg, target, flow) {
                    if app.mode == "editor" || (app.mode == "session" && app.stop.is_some()) {
                        app.view
                            .send(json!({"type":"error","text":format!("{e:#}")}));
                    } else {
                        app.hide();
                        app.notice(target, &format!("{e:#}"));
                    }
                }
            }
            _ => {}
        }
    })
}
fn main() {
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("RongPin 启动失败")
            .set_description(format!("{e:#}"))
            .show();
    }
}
