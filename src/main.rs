#![windows_subsystem = "windows"]
mod capture;
mod keys;
mod media;
mod ocr;
mod session;

use anyhow::{ensure, Context, Result};
use capture::Area;
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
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
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Icon, Window, WindowBuilder, WindowId},
};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};
use windows::{
    core::w,
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

enum Msg {
    Command(Option<WindowId>, Value),
    Hotkey(u32),
    Shot(Result<Value>),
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

fn tray(proxy: &Proxy) -> Result<TrayIcon> {
    let menu = Menu::new();
    for (name, label) in [
        ("show", "打开 RongPin"),
        ("capture", "区域截图"),
        ("full", "全屏截图"),
        ("ocr", "识别文字"),
        ("clipPin", "剪贴板贴图"),
        ("closePins", "关闭所有贴图"),
        ("", ""),
        ("quit", "退出 RongPin"),
    ] {
        if name.is_empty() {
            menu.append(&PredefinedMenuItem::separator())?;
        } else {
            menu.append(&MenuItem::with_id(name, label, true, None))?;
        }
    }
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = p.send_event(action(e.id.as_ref()));
    }));
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(
            e,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = p.send_event(action("show"));
        }
    }));
    let img = icon();
    let (w, h) = img.dimensions();
    Ok(TrayIconBuilder::new()
        .with_icon(tray_icon::Icon::from_rgba(img.into_raw(), w, h)?)
        .with_tooltip("RongPin · 截图与文字识别")
        .with_menu_on_left_click(false)
        .with_menu(Box::new(menu))
        .build()?)
}
fn icon() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../assets/rongpin.ico"))
        .unwrap()
        .into_rgba8()
}

struct View {
    web: WebView,
    win: Window,
}
impl View {
    fn new(target: &Target, proxy: &Proxy, context: &mut WebContext, pin: bool) -> Result<Self> {
        let img = icon();
        let (w, h) = img.dimensions();
        let win = WindowBuilder::new()
            .with_title(if pin { "RongPin · 贴图" } else { "RongPin" })
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_skip_taskbar(pin)
            .with_always_on_top(pin)
            .with_undecorated_shadow(true)
            .with_window_icon(Some(Icon::from_rgba(img.into_raw(), w, h)?))
            .build(target)?;
        let id = win.id();
        let p = proxy.clone();
        let html = if pin {
            include_str!("../ui/pin.html").to_string()
        } else {
            include_str!("../ui/index.html")
                .replace("/*STYLE*/", include_str!("../ui/style.css"))
                .replace("/*APP*/", include_str!("../ui/app.js"))
        };
        let web = WebViewBuilder::new_with_web_context(context)
            .with_browser_accelerator_keys(false)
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
            .with_html(html)
            .build(&win)?;
        Ok(Self { web, win })
    }
    fn send(&self, v: Value) {
        let _ = self.web.evaluate_script(&format!("window.receive({v})"));
    }
    fn show(&self) {
        self.win.set_minimized(false);
        self.win.set_visible(true);
        unsafe {
            let _ = SetForegroundWindow(HWND(self.win.hwnd() as _));
        }
        self.win.set_focus();
        let _ = self.web.focus();
    }
    fn place(&self, a: Area) {
        self.win.set_outer_position(PhysicalPosition::new(a.x, a.y));
        self.win.set_inner_size(PhysicalSize::new(a.w, a.h));
    }
}
struct Pin {
    view: View,
    src: String,
    w: u32,
    h: u32,
    scale: f64,
}
struct App {
    view: View,
    pins: HashMap<WindowId, Pin>,
    ctx: WebContext,
    proxy: Proxy,
    keys: keys::Keys,
    _tray: TrayIcon,
    mode: &'static str,
    restore: bool,
    stop: Option<mpsc::Sender<bool>>,
    screen: Area,
    home_pos: Option<PhysicalPosition<i32>>,
}

impl App {
    fn home(&mut self, show: bool) {
        let win = &self.view.win;
        if self.mode != "home" {
            win.set_visible(false);
            win.set_content_protection(false);
            win.set_always_on_top(false);
            win.set_undecorated_shadow(true);
            if let Some(m) = win.primary_monitor() {
                let b = m.size();
                let s = m
                    .scale_factor()
                    .min(b.width as f64 / 800.)
                    .min(b.height as f64 / 640.);
                let (w, h) = ((768. * s) as u32, (550. * s) as u32);
                let pos = self.home_pos.unwrap_or(PhysicalPosition::new(
                    m.position().x + ((b.width - w) / 2) as i32,
                    m.position().y + ((b.height - h) / 2) as i32,
                ));
                self.view.place(Area {
                    x: pos.x,
                    y: pos.y,
                    w,
                    h,
                });
            }
            self.mode = "home";
            self.view.send(json!({"type":"home"}));
        }
        if show {
            self.view.show();
        } else {
            win.set_visible(false);
        }
    }
    fn start(&mut self, kind: String, delay: u64) {
        if self.mode != "home" {
            if self.mode != "loading" {
                self.view.show();
            }
            return;
        }
        let win = &self.view.win;
        self.restore = win.is_visible() && !win.is_minimized();
        if self.restore {
            self.home_pos = win.outer_position().ok();
        }
        win.set_visible(false);
        self.mode = "loading";
        let proxy = self.proxy.clone();
        let area = capture::desktop();
        self.screen = area;
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(145 + delay.min(10) * 1000));
            let shot = capture::grab(area).and_then(|img| {
                let windows = capture::windows_on_screen();
                Ok(json!({
                    "type": "screen",
                    "src": media::encode(&img)?,
                    "area": area,
                    "windows": windows,
                    "kind": kind
                }))
            });
            let _ = proxy.send_event(Msg::Shot(shot));
        });
    }
    fn editor(&mut self, data: Value) {
        if self.mode == "home" {
            self.restore = self.view.win.is_visible() && !self.view.win.is_minimized();
            self.screen = capture::desktop();
            if self.restore {
                self.home_pos = self.view.win.outer_position().ok();
            }
        }
        self.mode = "editor";
        let win = &self.view.win;
        win.set_visible(false);
        win.set_content_protection(false);
        win.set_undecorated_shadow(false);
        win.set_always_on_top(true);
        self.view.place(self.screen);
        self.view.send(data);
    }
    fn pin(&mut self, target: &Target, src: String, at: Option<Area>) -> Result<()> {
        let (w, h) = media::decode(&src)?.dimensions();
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
        self.pins.insert(
            view.win.id(),
            Pin {
                view,
                src,
                w,
                h,
                scale,
            },
        );
        Ok(())
    }
    fn pin_command(&mut self, id: WindowId, cmd: &str, v: &Value) -> Result<()> {
        let Some(p) = self.pins.get_mut(&id) else {
            return Ok(());
        };
        match cmd {
            "ready" => {
                p.view.send(json!({"src":p.src}));
                p.view.show();
            }
            "close" => {
                self.pins.remove(&id);
            }
            "drag" => {
                let _ = p.view.win.drag_window();
            }
            "zoom" => {
                let s = (p.scale * v["by"].as_f64().unwrap_or(1.)).clamp(0.01, 8.);
                if s * p.w.max(p.h) as f64 > 8000. {
                    return Ok(());
                }
                let (w, h) = pin_size(p.w, p.h, s);
                p.view.win.set_inner_size(PhysicalSize::new(w, h));
                p.scale = s;
                p.view.send(json!({"zoom":(s*100.).round()}));
            }
            "copy" => {
                media::copy(&media::decode(&p.src)?)?;
                p.view.send(json!({"tip":"已复制"}));
            }
            "save" => {
                media::save(&p.view.win, &media::decode(&p.src)?)?;
            }
            "ocr" => {
                let src = p.src.clone();
                if self.mode == "home" {
                    self.editor(json!({"type":"image","src":src,"ocr":true}));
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
        let win = &self.view.win;
        win.set_visible(false);
        self.mode = "session";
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
        self.view.send(json!({"type":"session","kind":kind}));
        self.view.show();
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
    fn notify(&self, text: &str) {
        self.view.send(json!({"type":"tip","text":text}));
    }
    fn handle(&mut self, msg: Msg, target: &Target, flow: &mut ControlFlow) -> Result<()> {
        let (id, v) = match msg {
            Msg::Command(id, v) => (id, v),
            Msg::Hotkey(code) => {
                let Some(name) = self.keys.action(code) else {
                    return Ok(());
                };
                (None, json!({"cmd":name}))
            }
            Msg::Shot(result) => {
                if self.mode == "loading" {
                    self.editor(result?);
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
                    session::Output::Cancelled => self.home(self.restore),
                    session::Output::Image(img) => {
                        self.editor(json!({"type":"image","src":media::encode(&img)?}))
                    }
                    session::Output::File(path) => {
                        self.home(true);
                        let ext = path.extension().unwrap().to_string_lossy();
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_parent(&self.view.win)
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
                            self.notify("录制已保存");
                        } else {
                            fs::remove_file(path)?;
                            self.notify("已取消保存");
                        }
                    }
                }
                return Ok(());
            }
        };
        let cmd = v["cmd"].as_str().unwrap_or("");
        if self.mode == "session" && id.is_none() && cmd == "clipPin" {
            return Ok(());
        }
        if let Some(id) = id.filter(|&id| id != self.view.win.id()) {
            return self.pin_command(id, cmd, &v);
        }
        let src = || v["src"].as_str().unwrap_or("");
        match cmd {
            "ready" => {
                self.view.send(json!({"type":"config","config":self.keys.info(),"video":session::ffmpeg().is_some()}));
                self.home(true);
            }
            "key" => {
                self.keys.update(
                    v["i"].as_u64().context("无效快捷键")? as usize,
                    v["key"].as_str().unwrap_or(""),
                )?;
                self.view.send(json!({"type":"config","config":self.keys.info(),"video":session::ffmpeg().is_some()}));
                self.notify("快捷键已更新");
            }
            "show" => {
                if self.mode != "loading" {
                    self.view.show();
                }
            }
            "hide" => self.home(false),
            "cancel" => self.home(self.restore),
            "min" => self.view.win.set_minimized(true),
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
            "closePins" => self.pins.clear(),
            "capture" | "full" | "ocr" | "scroll" | "record" => {
                self.start(cmd.to_owned(), v["delay"].as_u64().unwrap_or(0))
            }
            "display" => {
                if self.mode == "editor" {
                    self.view.show();
                }
            }
            "open" => {
                if let Some(uri) = media::open(&self.view.win)? {
                    self.editor(json!({"type":"image","src":uri}));
                }
            }
            "edit" => self.editor(json!({"type":"image","src":src()})),
            "paste" => {
                self.editor(json!({"type":"image","src":media::encode(&media::clipboard()?)?}))
            }
            "clipPin" => self.pin(target, media::encode(&media::clipboard()?)?, None)?,
            "session" => {
                self.begin_session(v["kind"].as_str().unwrap_or("scroll").to_string(), &v)?
            }
            "stop" => self.stop(v["save"].as_bool().unwrap_or(false)),
            "recognize" => {
                let s = src().to_string();
                let token = v["token"].clone();
                let preset = v["preset"].as_str().unwrap_or("auto").to_owned();
                let proxy = self.proxy.clone();
                thread::spawn(move || {
                    let data = match media::decode(&s).and_then(|img| ocr::recognize(&img, &preset))
                    {
                        Ok(text) => json!({"type":"ocr","text":text,"token":token}),
                        Err(e) => json!({"type":"ocr","error":format!("{e:#}"),"token":token}),
                    };
                    let _ = proxy.send_event(Msg::Reply(data));
                });
            }
            "text" | "color" => {
                arboard::Clipboard::new()?.set_text(v["text"].as_str().unwrap_or(""))?;
                self.view.send(json!({"type":"success","cmd":cmd}));
            }
            "pin" | "copy" | "save" => {
                if cmd == "pin" {
                    let at = serde_json::from_value(v["area"].clone()).ok();
                    self.pin(target, src().to_string(), at)?;
                } else if cmd == "copy" {
                    media::copy(&media::decode(src())?)?;
                } else if !media::save(&self.view.win, &media::decode(src())?)? {
                    self.view.send(json!({"type":"abort"}));
                    return Ok(());
                }
                self.view.send(json!({"type":"success","cmd":cmd}));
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
    unsafe {
        if let Ok(hwnd) = FindWindowW(None, w!("RongPin")) {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            return Ok(());
        }
    }
    let ev = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = ev.create_proxy();
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("缺少本地数据目录")?)
        .join("RongPin");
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
        keys,
        pins: HashMap::new(),
        _tray: tray(&proxy)?,
        proxy,
        mode: "init",
        restore: true,
        stop: None,
        screen: capture::desktop(),
        home_pos: None,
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
                        app.home(false);
                    }
                } else {
                    app.pins.remove(&window_id);
                }
            }
            Event::UserEvent(msg) => {
                if let Err(e) = app.handle(msg, target, flow) {
                    if app.mode == "loading" || (app.mode == "session" && app.stop.is_none()) {
                        app.home(true);
                    }
                    if !app.view.win.is_visible() {
                        app.view.show();
                    }
                    app.view
                        .send(json!({"type":"error","text":format!("{e:#}")}));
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
