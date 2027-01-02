#![windows_subsystem = "windows"]
mod capture;
mod history;
mod keys;
#[cfg(target_os = "macos")]
mod mac;
mod media;
mod ocr;
mod pins;
mod session;
mod tray;
use std::sync::Arc;
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
mod annotation;
mod editor;
mod platform;
mod render;
mod selection;
mod toolbar;
use anyhow::{ensure, Context, Result};
use capture::{Area, Desktop};
use editor::Editor;
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use media::Photo;
use pins::Pin;
use platform::{Input, View};
use render::{Canvas, HOT, INK, P, R, WHITE};
use std::time::Instant;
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
use tao::{event::MouseButton, keyboard::KeyCode, window::CursorIcon};
#[cfg(windows)]
use windows::{
    core::w,
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::{
            DwmFlush, DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWINDOWATTRIBUTE,
        },
        UI::WindowsAndMessaging::*,
    },
};
enum SaveSource {
    Editor(Photo, Option<Area>),
    Pin(WindowId),
}

enum Msg {
    ImageSaved(Result<()>),
    Command(String),
    Hotkey(u32),
    Detected(WindowId, u64, Vec<rongpin_ocr::Rect>),
    Recognized(WindowId, u64, Result<Vec<rongpin_ocr::Line>>),
    Shot(String, Result<(Photo, Vec<Area>)>),
    Done(Result<session::Output>),
    Saved(Result<bool>),
    Progress(String),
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
    Msg::Command(name.to_owned())
}

fn icon() -> &'static image::RgbaImage {
    static ICON: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        image::load_from_memory(include_bytes!("../assets/rongpin.ico"))
            .unwrap()
            .into_rgba8()
    })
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

fn arrow(k: KeyCode) -> Option<(i32, i32)> {
    use KeyCode::*;
    Some(match k {
        ArrowLeft => (-1, 0),
        ArrowRight => (1, 0),
        ArrowUp => (0, -1),
        ArrowDown => (0, 1),
        _ => return None,
    })
}
struct App {
    view: View,
    pins: HashMap<WindowId, Pin>,
    menu_pin: Option<WindowId>,
    editor: Option<Editor>,
    panel: String,
    binding: usize,
    proxy: Proxy,
    keys: keys::Keys,
    tray: tray::Tray,
    worker: mpsc::Sender<ocr::Job>,
    serial: u64,
    history: history::History,
    config: PathBuf,

    last_area: Option<Area>,
    quick_dir: Option<PathBuf>,
    writing: Option<(SaveSource, bool)>,
    quit_requested: bool,
    recent_index: Option<usize>,
    dismiss: Option<Instant>,
    retry: Option<Instant>,
    mode: &'static str,

    stop: Option<mpsc::Sender<bool>>,
    desktop: Desktop,
}

impl App {
    fn hide(&mut self) {
        self.dismiss = None;
        self.editor = None;
        self.mode = "idle";
        self.recent_index = None;
        self.view.conceal();
        self.view.win.set_cursor_icon(CursorIcon::Default);
        self.view.win.set_content_protection(false);
    }
    fn popup(&mut self, target: &Target, text: &str, bind: bool) -> Result<()> {
        let m = target.primary_monitor().context("未找到屏幕")?;
        let d = m.scale_factor();
        let (w, h) = (
            (405. * d) as u32,
            (if bind { 108. } else { 84. } * d) as u32,
        );
        self.mode = if bind { "bind" } else { "notice" };
        self.panel = text.into();
        self.view.place(Area {
            x: m.position().x + (m.size().width as i32 - w as i32) / 2,
            y: m.position().y + (m.size().height as i32 - h as i32) / if bind { 2 } else { 6 },
            w,
            h,
        });
        self.draw()?;
        self.view.show(bind);
        self.dismiss = Some(Instant::now() + Duration::from_secs(if bind { 30 } else { 4 }));
        Ok(())
    }
    fn notice(&mut self, target: &Target, text: &str) {
        if self.popup(target, text, false).is_err() {
            self.hide()
        }
    }
    fn draw(&mut self) -> Result<()> {
        if let Some(e) = &mut self.editor {
            return self.view.paint(e.draw(&self.view.pointer)?, 255, false);
        }
        let c = if matches!(self.mode, "bind" | "notice" | "session") {
            let size = self.view.win.inner_size();
            let mut c = Canvas::new(size.width, size.height)?;
            let R(_, _, w, h) = c.bounds();
            let d = self.view.win.scale_factor() as f32;
            c.round(c.bounds(), 11. * d, INK, 251);
            c.round(
                R(11. * d, h / 2. - 4. * d, 8. * d, 8. * d),
                4. * d,
                HOT,
                255,
            );
            let label = |s: &str, limit: f32| {
                let mut out = String::new();
                for ch in s.chars() {
                    if render::width(&out, 14. * d) > limit {
                        out.push('…');
                        break;
                    }
                    out.push(ch)
                }
                out
            };
            if self.mode == "session" {
                let r = R(w - 115. * d, 9. * d, 67. * d, h - 18. * d);
                c.round(r, 6. * d, HOT, 255);
                c.label(r, "完成", 15. * d, WHITE);
                c.text(
                    P(28. * d, h / 2.),
                    &label(&self.panel, w - 166. * d),
                    14. * d,
                    WHITE,
                )
            } else {
                c.text(
                    P(30. * d, 23. * d),
                    if self.mode == "bind" {
                        "按下新的组合键"
                    } else {
                        "RongPin"
                    },
                    15. * d,
                    0xff976b,
                );
                c.text(
                    P(30. * d, 55. * d),
                    &label(&self.panel, w - 65. * d),
                    14. * d,
                    WHITE,
                );
                if self.mode == "bind" {
                    c.text(
                        P(30. * d, 83. * d),
                        "支持功能键或组合键，按 Esc 取消",
                        13. * d,
                        0xadbacf,
                    )
                }
            }
            c.label(
                R(
                    w - 44. * d,
                    0.,
                    44. * d,
                    if self.mode == "session" { h } else { 42. * d },
                ),
                "×",
                22. * d,
                WHITE,
            );
            c
        } else {
            return Ok(());
        };
        self.view.paint(&c, 255, false)
    }
    fn capture_desktop(&self) -> Result<Desktop> {
        #[cfg(not(target_os = "macos"))]
        if self.tray.single_screen() {
            return Desktop::at_cursor(&self.view.win);
        }
        Desktop::current()
    }
    fn start(&mut self, kind: String, delay: Duration) -> Result<()> {
        #[cfg(target_os = "macos")]
        if !mac::authorize() {
            return Ok(());
        }
        let desktop = self.capture_desktop()?;
        self.desktop = desktop;
        self.mode = "loading";
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            if !delay.is_zero() {
                thread::sleep(delay);
            }
            let shot = desktop
                .grab(desktop.bounds)
                .map(|img| (Arc::new(img), capture::windows_on_screen()));
            let _ = proxy.send_event(Msg::Shot(kind, shot));
        });
        Ok(())
    }
    fn file(&mut self, img: Photo) -> Result<()> {
        self.editor(img, vec![], "file".into())
    }
    fn editor(&mut self, img: Photo, windows: Vec<Area>, kind: String) -> Result<()> {
        if self.mode == "idle" {
            self.desktop = self.capture_desktop()?
        }
        if self.mode == "session" {
            self.view.conceal()
        }
        self.view.win.set_content_protection(false);
        let screen = self.desktop.bounds;
        self.view.cover(self.desktop);
        #[cfg(target_os = "macos")]
        {
            let (x, y) = self.desktop.cursor();
            self.view.pointer.pos = P(x, y);
        }
        #[cfg(not(target_os = "macos"))]
        if let Ok(pos) = self.view.win.cursor_position() {
            self.view.pointer.pos = P(
                pos.x as f32 - screen.x as f32,
                pos.y as f32 - screen.y as f32,
            );
        }
        self.editor = Some(Editor::new(
            img,
            screen,
            windows,
            kind,
            self.view.win.scale_factor() as _,
        ));
        self.mode = "editor";
        self.view.win.set_cursor_icon(CursorIcon::Crosshair);
        if let Err(e) = self.draw() {
            self.hide();
            return Err(e);
        }
        self.view.show(true);
        Ok(())
    }
    #[cfg(target_os = "macos")]
    fn check_overlay(&mut self) -> Result<()> {
        // Exercise the real window and crop path without recording the CI desktop.
        let desktop = self.desktop;
        let Area { w, h, .. } = desktop.bounds;
        ensure!(w >= 200 && h >= 200, "Invalid display dimensions");
        let mut img = image::RgbaImage::new(w, h);
        let marker = image::Rgba([80, 110, 140, 255]);
        img.put_pixel(w - 101, h - 83, marker);
        self.mode = "loading";
        self.editor(Arc::new(img), vec![], "capture".into())?;
        let actual = self.view.native_window().frame();
        ensure!(
            actual == desktop.frame,
            "Overlay frame {actual:?} does not match {:?}",
            desktop.frame
        );
        ensure!(
            self.view.win.inner_size() == PhysicalSize::new(w, h),
            "Overlay backing size mismatch"
        );
        let editor = self.editor.as_mut().context("Missing capture editor")?;
        self.view.pointer.pos = P((w - 101) as f32, (h - 83) as f32);
        editor.input(Input::Down(MouseButton::Left, false), &self.view, None)?;
        self.view.pointer.pos = P((w - 4) as f32, (h - 2) as f32);
        editor.input(Input::Move, &self.view, None)?;
        editor.input(Input::Up(MouseButton::Left), &self.view, None)?;
        let (crop, _) = editor.export()?;
        ensure!(
            crop.dimensions() == (97, 81) && *crop.get_pixel(0, 0) == marker,
            "Incorrect bottom-right crop"
        );
        editor.draft = Some(annotation::Mark {
            tool: "text",
            color: INK,
            size: 18.,
            points: vec![P(5., 5.)],
            text: String::new(),
        });
        for (key, digit) in [
            (KeyCode::Digit1, "1"),
            (KeyCode::Digit1, "1"),
            (KeyCode::Digit2, "2"),
            (KeyCode::Digit3, "3"),
        ] {
            editor.input(Input::Text(digit.into()), &self.view, None)?;
            editor.input(Input::Key(key, digit.into()), &self.view, None)?;
        }
        editor.check_composition()?;
        ensure!(
            editor.draft.as_ref().unwrap().text == "1123",
            "Unconfirmed text entered the annotation"
        );
        // AppKit queued a real ReceivedImeText event. Check the annotation after
        // Tao drains the next batch, including any accidental duplicates.
        self.view.win.request_redraw();
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn check_overlay_commit(&mut self, target: &Target) -> Result<()> {
        let desktop = self.desktop;
        let Area { w, h, .. } = desktop.bounds;
        let editor = self
            .editor
            .as_ref()
            .context("Editor closed during composition")?;
        ensure!(
            editor.draft.as_ref().unwrap().text == "1123测试",
            "Missing or duplicate IME commit"
        );
        let (emoji, _) = render::card("😀")?;
        ensure!(
            emoji
                .enumerate_pixels()
                .any(|(x, _, p)| x > 10 && p[0] > 170 && p[1] > 100 && p[2] < 95),
            "Missing color emoji"
        );
        self.hide();
        self.check_pin(target)?;
        ui_trace("IME, color emoji, pin movement and rotated bounds verified");
        ui_trace(&format!(
            "Full display {w}x{h} at {}x and bottom-right crop verified",
            desktop.scale
        ));
        Ok(())
    }

    fn begin_session(&mut self, kind: String, mut a: Area) -> Result<()> {
        let desktop = self.desktop;
        let screen = desktop.bounds;
        #[cfg(target_os = "macos")]
        if !mac::authorize() {
            self.hide();
            return Ok(());
        }
        a.x += screen.x;
        a.y += screen.y;
        ensure!(a.w >= 8 && a.h >= 8, "选区过小");
        if kind == "scroll" {
            ensure!(a.w >= 80 && a.h >= 100, "长截图选区至少需要 80 × 100 像素");
        }
        if kind != "scroll" {
            ensure!(
                session::ffmpeg().is_some(),
                "录制需要 FFmpeg，请先安装或放在程序旁边"
            );
        }
        self.view.conceal();
        let win = &self.view.win;
        self.mode = "session";
        self.editor = None;
        win.set_cursor_icon(CursorIcon::Default);
        win.set_content_protection(true);
        let s = win.scale_factor();
        let (w, h) = ((394. * s) as u32, (58. * s) as u32);
        let right = screen.x + (screen.w.saturating_sub(w)) as i32;
        let bottom = screen.y + (screen.h.saturating_sub(h)) as i32;
        let below = a.y + a.h as i32 + 12;
        let y = if below <= bottom {
            below
        } else {
            (a.y - h as i32 - 12).max(screen.y + 8)
        };
        self.view.place_on(
            desktop,
            Area {
                x: a.x.clamp(screen.x, right),
                y,
                w,
                h,
            },
        );
        self.panel = if kind == "scroll" {
            "请缓慢向下滚动"
        } else {
            "准备录制"
        }
        .into();
        self.draw()?;
        self.view.show(false);
        let (tx, rx) = mpsc::channel();
        self.stop = Some(tx);
        let p = self.proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(320));
            let report = |text: String| {
                let _ = p.send_event(Msg::Progress(text));
            };
            let result = if kind == "scroll" {
                session::scroll(desktop, a, rx, report)
            } else {
                session::record(desktop, a, kind == "gif", rx, report)
            };
            let _ = p.send_event(Msg::Done(result));
        });
        Ok(())
    }
    fn stop(&mut self, save: bool) {
        if let Some(tx) = self.stop.take() {
            self.panel = if save {
                "正在完成…"
            } else {
                "正在取消…"
            }
            .into();
            self.view.win.request_redraw();
            let _ = tx.send(save);
        }
    }
    fn output(&mut self, target: &Target, cmd: &str) -> Result<()> {
        if cmd == "close" {
            self.hide();
            return Ok(());
        }
        if matches!(cmd, "older" | "newer") {
            let prev = cmd == "older";
            let i = match self.recent_index {
                None if prev => 0,
                Some(n) if prev => n + 1,
                Some(n) if n > 0 => n - 1,
                _ => self.history.photos.len(),
            };
            if let Some(src) = self.history.photos.get(i).cloned() {
                self.recent_index = Some(i);
                self.file(src)?;
            } else if let Some(e) = &mut self.editor {
                e.tip = "没有更多记录".into();
            }
            return Ok(());
        }
        let Some(e) = self.editor.as_mut() else {
            return Ok(());
        };
        if e.area.is_none() {
            return Ok(());
        }
        e.finish();
        if matches!(cmd, "gif" | "mp4" | "scroll") {
            let a = e.area.unwrap().area();
            return self.begin_session(cmd.to_owned(), a);
        }
        let (src, at) = e.export()?;
        match cmd {
            "pin" | "ocr" => {
                self.pin(target, src.clone(), at, cmd == "ocr")?;
                #[cfg(windows)]
                unsafe {
                    let _ = DwmFlush();
                }
            }
            "copy" => media::copy(&src)?,
            "save" | "quickSave" => {
                return self.save_image(SaveSource::Editor(src, at), cmd == "quickSave");
            }
            _ => return Ok(()),
        }
        self.hide();
        if at.is_some() {
            self.last_area = at
        }
        self.history.remember(src);
        self.tray.history(&self.history.photos)?;
        Ok(())
    }
    // Keep the file chooser on the UI thread. Limit concurrent full-resolution
    // encodes to one, and retain the editable draft until the write succeeds.
    fn save_image(&mut self, source: SaveSource, quick: bool) -> Result<()> {
        ensure!(self.writing.is_none(), "正在保存上一张图片");
        let (win, img) = match &source {
            SaveSource::Editor(img, _) => (&self.view.win, img),
            SaveSource::Pin(id) => {
                let p = self.pins.get(id).context("贴图已关闭")?;
                (&p.view.win, &p.src)
            }
        };
        let Some(path) = media::save_path(win, quick, &mut self.quick_dir)? else {
            self.quit_requested = false;
            return Ok(());
        };
        let img = img.clone();
        let proxy = self.proxy.clone();
        thread::Builder::new()
            .name("image-save".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| media::encode(&path, &img, quick))
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("图片编码失败")));
                let _ = proxy.send_event(Msg::ImageSaved(result));
            })?;
        if matches!(&source, SaveSource::Editor(..)) {
            self.mode = "exporting";
            self.view.conceal();
        }
        self.writing = Some((source, quick));
        Ok(())
    }
    fn handle(&mut self, msg: Msg, target: &Target) -> Result<()> {
        let via_hotkey = matches!(&msg, Msg::Hotkey(_));
        let name = match msg {
            Msg::Command(cmd) => cmd,
            Msg::Detected(id, serial, boxes) => {
                if let Some(pin) = self.pins.get_mut(&id).filter(|p| p.serial == serial) {
                    if pin.detected(boxes) {
                        self.pins.remove(&id);
                    }
                }
                return Ok(());
            }
            Msg::Recognized(id, serial, result) => {
                if let Some(pin) = self.pins.get_mut(&id).filter(|p| p.serial == serial) {
                    if pin.recognized(result)? {
                        self.pins.remove(&id);
                    }
                }
                return Ok(());
            }
            Msg::Hotkey(code) => {
                if self.mode == "bind" {
                    return Ok(());
                }
                let Some(cmd) = self.keys.action(code) else {
                    return Ok(());
                };
                cmd.into()
            }
            Msg::Shot(kind, result) => {
                if self.mode == "loading" {
                    let (src, windows) = result?;
                    self.editor(src, windows, kind)?
                }
                return Ok(());
            }
            Msg::Progress(text) => {
                if self.stop.is_some() {
                    self.panel = text;
                    self.view.win.request_redraw();
                }
                return Ok(());
            }
            Msg::ImageSaved(result) => {
                if result.is_err() {
                    self.quit_requested = false;
                }
                match self.writing.take() {
                    Some((SaveSource::Editor(src, at), quick)) => {
                        if let Err(err) = result {
                            self.mode = "editor";
                            self.view.cover(self.desktop);
                            self.draw()?;
                            self.view.show(true);
                            return Err(err);
                        }
                        self.hide();
                        if at.is_some() {
                            self.last_area = at;
                        }
                        self.history.remember(src);
                        self.tray.history(&self.history.photos)?;
                        if quick && !self.quit_requested {
                            self.notice(target, "已保存到快速保存目录");
                        }
                    }
                    Some((SaveSource::Pin(id), _)) => {
                        if let Some(p) = self.pins.get_mut(&id) {
                            match result {
                                Ok(()) => p.note("图片已保存"),
                                Err(e) => p.note(&format!("保存失败 · {e:#}")),
                            }
                        } else if let Err(e) = result {
                            rfd::MessageDialog::new()
                                .set_title("图片保存失败")
                                .set_description(format!("{e:#}"))
                                .show();
                        }
                    }
                    None => {}
                }
                return Ok(());
            }
            Msg::Saved(result) => {
                self.mode = "idle";
                let saved = result?;
                if self.quit_requested {
                    return Ok(());
                }
                self.notice(
                    target,
                    if saved {
                        "录制已保存"
                    } else {
                        "已取消保存"
                    },
                );
                return Ok(());
            }
            Msg::Done(result) => {
                self.stop = None;
                match result? {
                    session::Output::Cancelled => self.hide(),
                    session::Output::Image(img) => {
                        self.file(Arc::new(img))?;
                        if self.quit_requested {
                            self.output(target, "save")?;
                        }
                    }
                    session::Output::File(path) => {
                        self.hide();
                        let ext = path.extension().unwrap().to_string_lossy();
                        let name = format!("RongPin-{}.{ext}", stamp());
                        #[cfg(target_os = "macos")]
                        {
                            self.mode = "saving";
                            mac::recording_panel(self.proxy.clone(), path, name)?;
                        }
                        #[cfg(not(target_os = "macos"))]
                        {
                            let dest = rfd::FileDialog::new()
                                .set_title("保存录制")
                                .add_filter(ext.to_uppercase(), &[&*ext])
                                .set_file_name(name)
                                .save_file();
                            self.mode = "saving";
                            let proxy = self.proxy.clone();
                            thread::spawn(move || {
                                let saved = session::save_recording(&path, dest.as_deref());
                                let _ = proxy.send_event(Msg::Saved(saved));
                            });
                        }
                    }
                }
                return Ok(());
            }
        };
        if self.quit_requested {
            return Ok(());
        }
        let cmd = name.as_str();
        if let Some(cmd) = cmd.strip_prefix("pin:") {
            if let Some(id) = self.menu_pin.take() {
                self.pin_command(id, cmd, target)?
            }
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        if cmd == "quit" && checking_macos_ui() {
            ensure!(
                self.mode == "bind" && self.binding == 2,
                "Status bar binding did not open"
            );
            ui_trace("Status bar shortcut editor opened");
        }
        if matches!(self.mode, "notice" | "bind") {
            self.hide()
        }
        if self.mode != "idle" && !matches!(cmd, "quit" | "closePins") {
            if self.mode == "session" && matches!(cmd, "scroll" | "record") {
                self.stop(true)
            } else if self.mode == "editor" && cmd == "clipPin" {
                self.output(target, "pin")?
            }
            return Ok(());
        }
        let index = |prefix: &str| {
            cmd.strip_prefix(prefix)
                .and_then(|s| s.parse::<usize>().ok())
        };
        if let Some(i) = index("bind").filter(|&i| i < keys::ACTIONS.len()) {
            self.binding = i;
            return self.popup(
                target,
                &format!("{}    {}", tray::LABELS[i], self.keys.label(i)),
                true,
            );
        }
        if let Some(limit) = index("keep").filter(|n| history::LIMITS.contains(n)) {
            self.tray.set_limit(self.history.limit);
            fs::write(self.config.join("history-limit"), limit.to_string())?;
            self.history.resize(limit);
            self.tray.set_limit(limit);
            self.tray.history(&self.history.photos)?;
            return Ok(());
        }
        #[cfg(not(target_os = "macos"))]
        if cmd == "singleScreen" {
            fs::write(
                self.config.join("single-screen"),
                self.tray.single_screen().to_string(),
            )?;
            self.last_area = None;
            return Ok(());
        }
        if let Some(i) = index("delay") {
            self.tray.set_delay(i);
            return Ok(());
        }
        if let Some(i) = index("recent") {
            if let Some(src) = self.history.photos.get(i) {
                self.recent_index = Some(i);
                self.file(src.clone())?
            }
            return Ok(());
        }
        match cmd {
            "quit" => {
                #[cfg(target_os = "macos")]
                ui_trace("Quit event received");
                self.quit_requested = true;
                if self.mode == "session" {
                    self.stop(true);
                }
            }
            "togglePins" => self.toggle_pins(),
            "recover" => {
                if let Some(src) = self.history.closed.clone() {
                    self.pin(target, src, None, false)?;
                    self.history.closed = None;
                }
            }
            "unlock" => {
                for p in self.pins.values_mut() {
                    if p.through {
                        p.through = false;
                        #[cfg(not(windows))]
                        p.view.win.set_ignore_cursor_events(false)?;
                        p.draw()?;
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
            "closePins" => {
                self.pins.clear();
                self.history.closed = None;
            }
            "clear" => {
                self.history.clear();
                self.last_area = None;
                self.tray.history(&self.history.photos)?;
            }
            "capture" | "quickCopy" | "full" | "ocr" | "scroll" | "record" => {
                // Only the tray needs time to dismiss its menu before grabbing.
                let delay = if self.tray.delay == 0 && !via_hotkey {
                    Duration::from_millis(145)
                } else {
                    Duration::from_secs(self.tray.delay)
                };
                self.start(cmd.to_owned(), delay)?
            }
            "open" | "openPin" => {
                if let Some(uri) = media::open()? {
                    if cmd == "openPin" {
                        self.pin(target, uri, None, false)?;
                    } else {
                        self.file(uri)?;
                    }
                }
            }
            "paste" => self.file(Arc::new(media::clipboard()?))?,
            "clipPin" => self.paste_pin(target)?,
            _ => {}
        }
        Ok(())
    }

    fn input(&mut self, id: WindowId, event: WindowEvent<'_>, target: &Target) -> Result<()> {
        if id != self.view.win.id() {
            if let Some(p) = self.pins.get_mut(&id) {
                if let Some(input) = p.view.pointer.event(event) {
                    let r = p
                        .input(input)
                        .and_then(|cmd| self.pin_command(id, cmd, target));
                    if let Err(e) = r {
                        if let Some(p) = self.pins.get_mut(&id) {
                            p.note(&format!("{e:#}"))
                        }
                    }
                }
            }
            return Ok(());
        }
        let Some(input) = self.view.pointer.event(event) else {
            return Ok(());
        };
        let ptr = &self.view.pointer;
        let right = self.view.win.inner_size().width as f32 - ptr.pos.0;
        let d = self.view.win.scale_factor() as f32;
        match self.mode {
            "editor" => {
                let cmd = self
                    .editor
                    .as_mut()
                    .unwrap()
                    .input(input, &self.view, self.last_area)?;
                self.view.win.request_redraw();
                if !cmd.is_empty() {
                    self.output(target, cmd)?
                }
            }
            "session" => match input {
                Input::Down(MouseButton::Left, _) if right < 115. * d => self.stop(right > 46. * d),
                Input::Down(MouseButton::Left, _) => {
                    let _ = self.view.win.drag_window();
                }
                Input::Key(KeyCode::Escape, _) => self.stop(false),
                Input::Close | Input::Key(KeyCode::Enter, _) => self.stop(true),
                _ => {}
            },
            "bind" => match input {
                Input::Close | Input::Key(KeyCode::Escape, _) => self.hide(),
                Input::Down(_, _) if right < 46. * d => self.hide(),
                Input::Key(k, _) => {
                    use KeyCode::*;
                    if matches!(
                        k,
                        ControlLeft
                            | ControlRight
                            | ShiftLeft
                            | ShiftRight
                            | AltLeft
                            | AltRight
                            | SuperLeft
                            | SuperRight
                    ) {
                        return Ok(());
                    }
                    let mut name = String::new();
                    if ptr.mods.control_key() {
                        name.push_str("Ctrl+")
                    }
                    if ptr.shift() {
                        name.push_str("Shift+")
                    }
                    if ptr.alt() {
                        name.push_str("Alt+")
                    }
                    if ptr.mods.super_key() {
                        name.push_str("Super+")
                    }
                    let key = format!("{k:?}");
                    name.push_str(
                        key.strip_prefix("Key")
                            .or_else(|| key.strip_prefix("Digit"))
                            .unwrap_or(&key),
                    );
                    self.keys.update(self.binding, &name)?;
                    self.tray.refresh(&self.keys);
                    self.hide();
                    self.notice(target, "快捷键已更新")
                }
                _ => {}
            },
            "notice" if matches!(input, Input::Close | Input::Down(..) | Input::Key(..)) => {
                self.hide()
            }
            _ => {}
        }
        Ok(())
    }
    fn event(&mut self, event: Event<'_, Msg>, target: &Target) -> Result<()> {
        match event {
            #[cfg(target_os = "macos")]
            Event::MainEventsCleared => {
                if let Some(e) = self.editor.as_mut() {
                    e.end_input_batch();
                }
            }
            Event::UserEvent(msg) => self.handle(msg, target)?,
            Event::WindowEvent {
                window_id, event, ..
            } => self.input(window_id, event, target)?,
            Event::RedrawRequested(id) => {
                if id == self.view.win.id() {
                    self.draw()?
                } else if let Some(p) = self.pins.get_mut(&id) {
                    p.draw()?
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn timers(&mut self, flow: &mut ControlFlow) {
        if matches!(flow, ControlFlow::ExitWithCode(_)) {
            return;
        }
        if ready_to_exit(self.quit_requested, self.mode, self.writing.is_some()) {
            *flow = ControlFlow::Exit;
            return;
        }
        let now = Instant::now();
        if self.dismiss.is_some_and(|at| at <= now) {
            self.dismiss = None;
            if matches!(self.mode, "notice" | "bind") {
                self.hide();
            }
        }
        if self.retry.is_some_and(|at| at <= now) {
            if self.keys.retry() {
                self.tray.refresh(&self.keys);
            }
            self.retry = self
                .keys
                .has_conflict()
                .then(|| now + Duration::from_secs(5));
        }
        let mut next = self.dismiss.into_iter().chain(self.retry).min();
        for p in self.pins.values_mut() {
            if let Some(t) = p.release_at {
                if now >= t {
                    p.release_frame();
                } else if next.is_none_or(|n| t < n) {
                    next = Some(t);
                }
            }
            if let Some((t, _)) = p.tip {
                if t <= now {
                    p.tip = None;
                    p.view.win.request_redraw()
                } else if next.is_none_or(|n| t < n) {
                    next = Some(t)
                }
            }
        }
        *flow = next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
    }
}
fn ready_to_exit(requested: bool, mode: &str, writing: bool) -> bool {
    requested && !writing && !matches!(mode, "session" | "saving" | "exporting")
}

#[test]
fn exit_waits_for_outputs() {
    for mode in ["session", "saving", "exporting"] {
        assert!(!ready_to_exit(true, mode, false));
    }
    assert!(!ready_to_exit(true, "idle", true));
    assert!(!ready_to_exit(false, "idle", false));
    assert!(ready_to_exit(true, "idle", false));
}

fn pin_size(w: u32, h: u32, s: f64) -> (u32, u32) {
    (
        ((w as f64 * s) as u32).max(64),
        ((h as f64 * s) as u32).max(42),
    )
}

fn new_app(target: &Target, proxy: Proxy) -> Result<App> {
    #[cfg(windows)]
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("缺少本地数据目录")?)
        .join("RongPin");
    #[cfg(not(windows))]
    let dir =
        PathBuf::from(std::env::var_os("HOME").context("HOME 未设置")?).join(".config/RongPin");
    fs::create_dir_all(&dir)?;
    #[cfg(target_os = "macos")]
    ui_trace("Registering shortcuts");
    let limit = fs::read_to_string(dir.join("history-limit"))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .filter(|n| history::LIMITS.contains(n))
        .unwrap_or(5);
    let keys = keys::Keys::new(dir.clone())?;
    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed {
            let _ = p.send_event(Msg::Hotkey(e.id));
        }
    }));
    #[cfg(target_os = "macos")]
    ui_trace("Creating hidden capture window");
    let view = View::new(target, false)?;
    #[cfg(target_os = "macos")]
    ui_trace("Creating menus");
    let app = App {
        view,

        tray: tray::Tray::new(&proxy, &keys)?,
        worker: ocr::worker(proxy.clone()),
        serial: 0,
        history: history::History::new(limit),
        config: dir,
        editor: None,
        panel: String::new(),
        binding: 0,
        last_area: None,
        quick_dir: None,
        writing: None,
        quit_requested: false,
        recent_index: None,
        dismiss: None,
        retry: keys
            .has_conflict()
            .then(|| Instant::now() + Duration::from_secs(5)),
        keys,
        pins: HashMap::new(),
        menu_pin: None,

        proxy,
        mode: "idle",
        stop: None,
        desktop: Desktop::current()?,
    };
    app.tray.set_limit(limit);
    #[cfg(not(target_os = "macos"))]
    app.tray.set_single_screen(
        fs::read_to_string(app.config.join("single-screen")).is_ok_and(|s| s.trim() == "true"),
    );
    #[cfg(feature = "pin-demo")]
    let app = {
        let mut app = app;
        app.file(Arc::new(
            image::load_from_memory(include_bytes!("../tests/ocr.png"))?.into_rgba8(),
        ))?;
        app
    };
    Ok(app)
}

#[cfg(target_os = "macos")]
fn checking_macos_ui() -> bool {
    matches!(
        std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(std::ffi::OsStr::to_str),
        Some("--check-macos-ui" | "--check-macos-overlay")
    )
}

#[cfg(target_os = "macos")]
fn ui_trace(text: &str) {
    if checking_macos_ui() {
        eprintln!("::notice::Mac UI: {text}");
    }
}

fn run() -> Result<()> {
    #[cfg(windows)]
    unsafe {
        if FindWindowW(None, w!("RongPin · 捕获")).is_ok() {
            return Ok(());
        }
    }
    #[cfg(target_os = "macos")]
    ui_trace("Launching event loop");
    let ev = EventLoopBuilder::<Msg>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let ev = {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        let mut ev = ev;
        ev.set_activation_policy(ActivationPolicy::Accessory);
        ev.set_dock_visibility(false);
        ev
    };
    let proxy = ev.create_proxy();
    #[cfg(not(target_os = "macos"))]
    let mut app = new_app(&ev, proxy)?;
    #[cfg(target_os = "macos")]
    let mut state = None;
    #[cfg(target_os = "macos")]
    let mut check_ui = checking_macos_ui();
    #[cfg(target_os = "macos")]
    let mut check_commit = false;
    ev.run(move |event, target, flow| {
        // AppKit must finish launching before we install the status item.
        #[cfg(target_os = "macos")]
        if matches!(event, Event::NewEvents(tao::event::StartCause::Init)) {
            match new_app(target, proxy.clone()) {
                Ok(app) => state = Some(app),
                Err(e) => {
                    if check_ui {
                        eprintln!("::error::{e:#}");
                    } else {
                        startup_error(e);
                    }
                    *flow = ControlFlow::ExitWithCode(1);
                    return;
                }
            }
        }
        #[cfg(target_os = "macos")]
        let Some(app) = state.as_mut() else {
            return;
        };
        #[cfg(target_os = "macos")]
        if check_commit && matches!(event, Event::MainEventsCleared) {
            *flow = match app.check_overlay_commit(target) {
                Ok(()) => ControlFlow::Exit,
                Err(e) => {
                    eprintln!("::error::{e:#}");
                    ControlFlow::ExitWithCode(1)
                }
            };
            return;
        }
        #[cfg(target_os = "macos")]
        if check_ui && matches!(event, Event::MainEventsCleared) {
            check_ui = false;
            // Keep AppKit's synchronous menu highlighting out of the overlay's
            // display transaction. Packaging starts each check in its own process.
            if std::env::args_os().nth(1).as_deref()
                == Some(std::ffi::OsStr::new("--check-macos-overlay"))
            {
                *flow = match app.check_overlay() {
                    Ok(()) => {
                        check_commit = true;
                        ControlFlow::Poll
                    }
                    Err(e) => {
                        eprintln!("::error::{e:#}");
                        ControlFlow::ExitWithCode(1)
                    }
                };
                return;
            }
            ui_trace("Checking hidden Dock, status item and application menu");
            if app.keys.has_conflict() {
                eprintln!(
                    "::error::Mac hotkey registration failed: {:?}",
                    (0..keys::ACTIONS.len())
                        .map(|i| app.keys.label(i))
                        .collect::<Vec<_>>()
                );
                *flow = ControlFlow::ExitWithCode(1);
                return;
            }
            ui_trace("All six global shortcuts registered");
            if let Err(e) = app.tray.check_macos_ui() {
                eprintln!("::error::{e:#}");
                *flow = ControlFlow::ExitWithCode(1);
                return;
            }
            ui_trace("Quit command sent");
        }
        if let Err(e) = app.event(event, target) {
            app.quit_requested = false;
            #[cfg(target_os = "macos")]
            if checking_macos_ui() {
                eprintln!("::error::{e:#}");
                *flow = ControlFlow::ExitWithCode(1);
                return;
            }
            if let Some(ed) = app.editor.as_mut() {
                ed.tip = format!("{e:#}");
                app.view.win.request_redraw()
            } else if app.mode == "session" && app.stop.is_some() {
                app.panel = format!("{e:#}");
                app.view.win.request_redraw()
            } else {
                app.hide();
                app.notice(target, &format!("{e:#}"))
            }
        }
        app.timers(flow);
        #[cfg(target_os = "macos")]
        if check_commit && matches!(flow, ControlFlow::Wait) {
            *flow = ControlFlow::Poll;
        }
    })
}
fn startup_error(e: anyhow::Error) {
    rfd::MessageDialog::new()
        .set_title("RongPin 启动失败")
        .set_description(format!("{e:#}"))
        .show();
}

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--check-ocr")) {
        if let Err(e) = ocr::check_installation() {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = run() {
        startup_error(e);
    }
}
