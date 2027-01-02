use super::*;
use image::imageops;
use render::*;
use selection::Selection;
use std::time::Instant;
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
#[derive(Copy, Clone)]
enum Drag {
    Move(P),
    Text,
    Crop(P),
}
struct Snapshot {
    src: Photo,
    scale: f64,
    text: Option<Vec<rongpin_ocr::Line>>,
}
pub struct Pin {
    pub view: View,
    pub src: Photo,
    opaque: bool,
    frame: PinFrame,
    pub release_at: Option<Instant>,
    pub serial: u64,
    lifetime: Arc<()>,
    undo: Option<Snapshot>,
    boxes: Option<Vec<rongpin_ocr::Rect>>,
    pub through: bool,
    top: bool,
    thumbnail: bool,
    scale: f64,
    w: u32,
    h: u32,
    opacity: u8,
    select_all: bool,
    pending: bool,
    copy_pending: bool,
    deferred: Option<P>,
    selection: Selection,
    crop: bool,
    drag: Option<Drag>,
    rgb: bool,
    pub tip: Option<(Instant, String)>,
    menu: Option<Menu>,
}
impl App {
    #[cfg(target_os = "macos")]
    pub(super) fn check_pin(&mut self, target: &Target) -> Result<()> {
        let screen = self.desktop.bounds;
        let area = Area {
            x: 24,
            y: (screen.h / 2) as i32,
            w: screen.w - 48,
            h: 96,
        };
        self.place_pin(
            target,
            Arc::new(image::RgbaImage::new(area.w, area.h)),
            Some(area),
            false,
            Some(vec![]),
        )?;
        let pin = self.pins.values_mut().next().context("Missing pin")?;
        pin.opacity = 128;
        pin.draw()?;
        ensure!(
            (pin.view.native_window().alphaValue() - 128. / 255.).abs() < 0.01,
            "Pin opacity not applied"
        );
        pin.opacity = 255;
        pin.draw()?;
        pin.selection.lines = vec![rongpin_ocr::Line {
            text: "A".into(),
            x: 1,
            y: 1,
            w: 10,
            h: 10,
            edges: vec![1., 11.],
        }];
        pin.transform("invert")?;
        ensure!(
            !pin.pending && pin.selection.lines.len() == 1,
            "Lost OCR during inversion"
        );
        pin.transform("undo")?;
        ensure!(
            !pin.pending && pin.selection.lines.len() == 1,
            "Lost OCR during undo"
        );
        let start = pin.view.native_window().frame().origin;
        for key in [KeyCode::ArrowRight, KeyCode::ArrowUp] {
            pin.input(Input::Key(key, String::new()))?;
        }
        let end = pin.view.native_window().frame().origin;
        ensure!(
            end.x == start.x + 1. && end.y == start.y + 1.,
            "Pin did not move right and up"
        );
        pin.transform("rotateRight")?;
        let win = pin.view.native_window();
        let work = win.screen().context("Missing pin screen")?.visibleFrame();
        let frame = win.frame();
        ensure!(
            frame.origin.x >= work.origin.x
                && frame.origin.y >= work.origin.y
                && frame.origin.x + frame.size.width <= work.origin.x + work.size.width
                && frame.origin.y + frame.size.height <= work.origin.y + work.size.height,
            "Rotated pin {frame:?} outside {work:?}"
        );
        Ok(())
    }

    pub(super) fn toggle_pins(&mut self) {
        let show = !self.pins.values().any(|p| p.view.win.is_visible());
        for p in self.pins.values() {
            if show {
                p.view.show(false)
            } else {
                #[cfg(windows)]
                unsafe {
                    let _ = ShowWindow(HWND(p.view.win.hwnd() as _), SW_HIDE);
                }
                #[cfg(not(windows))]
                p.view.win.set_visible(false);
            }
        }
    }
    pub(super) fn paste_pin(&mut self, target: &Target) -> Result<()> {
        if let Ok(img) = media::clipboard() {
            return self.pin(target, Arc::new(img), None, false);
        }
        let mut clipboard = arboard::Clipboard::new()?;
        let text = if let Ok(paths) = clipboard.get().file_list() {
            if let [path] = paths.as_slice() {
                if path.extension().is_some_and(|e| {
                    matches!(
                        e.to_string_lossy().to_lowercase().as_str(),
                        "jpg" | "jpeg" | "bmp" | "png"
                    )
                }) {
                    return self.pin(target, media::load(path)?, None, false);
                }
            }
            paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            clipboard
                .get_text()
                .context("剪贴板中没有图片、文件或文字")?
        };
        ensure!(
            !text.trim().is_empty() && text.chars().count() <= 12000,
            "请复制 1 至 12000 个字符"
        );
        let (src, lines) = card(&text)?;
        self.place_pin(target, src, None, false, Some(lines))
    }
    pub(super) fn pin(
        &mut self,
        target: &Target,
        src: Photo,
        at: Option<Area>,
        select_all: bool,
    ) -> Result<()> {
        self.place_pin(target, src, at, select_all, None)
    }
    fn place_pin(
        &mut self,
        target: &Target,
        src: Photo,
        at: Option<Area>,
        select_all: bool,
        lines: Option<Vec<rongpin_ocr::Line>>,
    ) -> Result<()> {
        let (w, h) = src.dimensions();
        let view = View::new(target, true)?;
        let desktop = if at.is_some() {
            self.desktop
        } else {
            #[cfg(target_os = "macos")]
            let current = Desktop::current()?;
            #[cfg(not(target_os = "macos"))]
            let current = Desktop::at_cursor(&self.view.win)?;
            current
        };
        let bounds = desktop.bounds;
        let scale = if at.is_some() {
            1.
        } else {
            (bounds.w as f64 * 0.7 / w as f64)
                .min(bounds.h as f64 * 0.7 / h as f64)
                .min(1.)
        };
        let (width, height) = pin_size(w, h, scale);
        let offset = (self.pins.len() % 6) as i32 * 18;
        let center = |screen: u32, size: u32| {
            let available = screen.saturating_sub(size) as i32;
            (available / 2 + offset).min(available)
        };
        view.place_on(
            desktop,
            Area {
                x: bounds.x + at.map_or_else(|| center(bounds.w, width), |a| a.x),
                y: bounds.y + at.map_or_else(|| center(bounds.h, height), |a| a.y),
                w: width,
                h: height,
            },
        );

        let id = view.win.id();
        let mut p = Pin {
            view,
            opaque: is_opaque(&src),
            frame: PinFrame::default(),
            release_at: None,
            src,
            serial: 0,
            select_all,
            lifetime: Arc::new(()),
            undo: None,
            boxes: None,
            w,
            h,
            scale,
            thumbnail: false,
            through: false,
            top: true,
            pending: lines.is_none(),
            selection: Selection {
                lines: lines.unwrap_or_default(),
                range: None,
            },
            opacity: 255,
            copy_pending: false,
            deferred: None,
            crop: false,
            drag: None,
            rgb: false,
            tip: None,
            menu: None,
        };
        p.draw()?;
        p.release_frame();
        p.view.show(true);
        self.pins.insert(id, p);
        if self.pins[&id].pending {
            self.recognize(id)?
        }
        Ok(())
    }
    fn recognize(&mut self, id: WindowId) -> Result<()> {
        let p = self.pins.get_mut(&id).unwrap();
        self.serial += 1;
        p.serial = self.serial;
        p.lifetime = Arc::new(());
        self.worker
            .send(ocr::Job {
                id,
                serial: p.serial,
                image: Arc::downgrade(&p.src),
                lifetime: Arc::downgrade(&p.lifetime),
            })
            .map_err(|_| anyhow::anyhow!("识别线程已停止"))
    }
    pub(super) fn pin_command(&mut self, id: WindowId, cmd: &str, target: &Target) -> Result<()> {
        let Some(p) = self.pins.get_mut(&id) else {
            return Ok(());
        };
        match cmd {
            "close" | "destroy" => {
                let p = self.pins.remove(&id).unwrap();
                if cmd == "close" {
                    self.history.recoverable(p.src)
                }
            }
            "menu" => {
                self.menu_pin = Some(id);
                p.menu()?
            }
            "edit" if self.mode == "idle" => {
                let img = p.src.clone();
                self.file(img)?
            }
            "save" | "quickSave" => self.save_image(SaveSource::Pin(id), cmd == "quickSave")?,
            "copy" => {
                media::copy(&p.src)?;
                p.note("图片已复制")
            }
            "copyText" => p.copy_text()?,
            "all" => p.all(),
            "through" => {
                #[cfg(not(windows))]
                p.view.win.set_ignore_cursor_events(!p.through)?;
                p.through = !p.through;
                p.note(if p.through {
                    "已穿透 · 右键托盘可取消"
                } else {
                    "鼠标穿透已取消"
                });
            }
            "top" => {
                p.view.topmost(!p.top)?;
                p.top = !p.top;
            }
            "reset" => {
                p.thumbnail = false;
                p.opacity = 255;
                p.scale = 1.;
                p.resize();
                p.view.win.request_redraw();
            }
            "thumb" => {
                p.thumbnail = !p.thumbnail;
                p.resize();
                p.view.win.request_redraw();
            }
            "startCrop" => {
                p.crop = true;
                p.selection.range = None;
                p.note("拖动裁剪 · Esc 取消")
            }
            "replace" | "rotateRight" | "rotateLeft" | "flipX" | "flipY" | "gray" | "invert"
            | "crop" | "undo" => {
                p.transform(cmd)?;
                p.selection.range = None;
                p.boxes = None;
                p.lifetime = Arc::new(());
                p.serial = 0;
                p.select_all = false;
                p.copy_pending = false;
                p.deferred = None;
                p.crop = false;
                p.drag = None;
                p.tip = None;
                p.view.win.request_redraw();
                if p.pending {
                    self.recognize(id)?;
                }
            }
            "rescue" => p.rescue(target),
            _ => {}
        }
        Ok(())
    }
}
impl Pin {
    pub fn note(&mut self, text: &str) {
        self.tip = Some((
            Instant::now() + Duration::from_millis(if text.len() > 38 { 3200 } else { 1100 }),
            text.into(),
        ));
        self.view.win.request_redraw()
    }
    fn known_blank(&self, at: P) -> bool {
        let tol = 1. / self.map().2;
        self.boxes.as_ref().is_some_and(|boxes| {
            !boxes.iter().any(|r| {
                R(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
                    .pad(tol)
                    .has(at)
            })
        })
    }
    pub fn detected(&mut self, boxes: Vec<rongpin_ocr::Rect>) -> bool {
        self.boxes = Some(boxes);
        self.deferred.is_some_and(|p| self.known_blank(p))
    }
    pub fn recognized(&mut self, result: Result<Vec<rongpin_ocr::Line>>) -> Result<bool> {
        self.pending = false;
        self.boxes = None;
        let redraw = self.tip.take().is_some() || self.select_all || self.deferred.is_some();
        match result {
            Ok(lines) => self.selection.lines = lines,
            Err(e) => {
                self.note(&format!("识别失败 · {e:#}"));
                return Ok(false);
            }
        }
        if let Some(at) = self.deferred.take() {
            if let Some(hit) = self.selection.hit(at, 1. / self.map().2) {
                self.selection.start(hit, false, true)
            } else {
                return Ok(true);
            }
        } else if self.select_all {
            self.all()
        }
        if self.copy_pending {
            self.copy_text()?;
        }
        if redraw {
            self.view.win.request_redraw();
        }
        Ok(false)
    }
    fn all(&mut self) {
        if self.pending {
            self.select_all = true;
            self.note("正在识别文字")
        } else if self.selection.lines.is_empty() {
            self.note("未识别到文字")
        } else {
            self.selection.all();
            self.view.win.request_redraw()
        }
    }
    fn copy_text(&mut self) -> Result<()> {
        if self.pending {
            self.copy_pending = true;
            self.select_all = true;
            self.note("识别后自动复制");
            return Ok(());
        }
        let text = self.selection.text();
        if !text.is_empty() {
            arboard::Clipboard::new()?.set_text(text)?;
            self.note("文字已复制")
        }
        Ok(())
    }
    fn dims(&self) -> (u32, u32) {
        let scale = if self.thumbnail {
            (180. / self.w.max(self.h) as f64).min(self.scale)
        } else {
            self.scale
        };
        pin_size(self.w, self.h, scale)
    }
    fn map(&self) -> Map {
        let (w, h) = self.dims();
        Map::fit(w as _, h as _, &self.src, f32::MAX)
    }
    fn resize(&self) {
        // UpdateLayeredWindow changes size and pixels together on Windows.
        #[cfg(not(windows))]
        {
            let (w, h) = self.dims();
            self.view.win.set_inner_size(PhysicalSize::new(w, h));
        }
    }
    fn zoom(&mut self, inward: bool) {
        if self.view.pointer.ctrl() {
            self.opacity = if inward {
                self.opacity.saturating_add(20)
            } else {
                self.opacity.saturating_sub(20).max(35)
            };
            self.note(&format!(
                "不透明度  {}%",
                (self.opacity as f32 / 2.55).round()
            ))
        } else {
            let old = self.map();
            let pos = self.view.pointer.pos;
            self.thumbnail = false;
            self.scale = (self.scale * if inward { 1.1 } else { 1. / 1.1 })
                .clamp(0.001, 8.)
                .min(8000. / self.w.max(self.h) as f64);
            self.resize();
            let new = self.map().p(old.inv(pos));
            if let Ok(p) = self.view.win.outer_position() {
                self.view.win.set_outer_position(PhysicalPosition::new(
                    p.x + (pos.0 - new.0).round() as i32,
                    p.y + (pos.1 - new.1).round() as i32,
                ))
            }
            self.note(&format!("{}%", (self.scale * 100.).round()));
        }
    }
    fn region(&self) -> Option<R> {
        let Some(Drag::Crop(start)) = self.drag else {
            return None;
        };
        let r = R(0., 0., self.w as _, self.h as _);
        Some(R::between(
            r.clamp(start),
            r.clamp(self.map().inv(self.view.pointer.pos)),
        ))
    }
    pub fn draw(&mut self) -> Result<()> {
        let (w, h) = self.dims();
        let m = self.map();
        let region = self.region();
        let ptr = &self.view.pointer;
        let dirty = if region.is_some()
            || ptr.alt()
            || self.tip.is_some()
            || self.pending && self.select_all
        {
            (0, h)
        } else {
            self.selection.dirty_rows(m)
        };
        self.release_at = Some(Instant::now() + Duration::from_millis(650));
        let c = self
            .frame
            .prepare(&self.src, m, self.opaque, (w, h), dirty)?;
        self.selection.draw(c, m);
        if let Some(r) = region {
            let r = m.r(r);
            c.shade(r);
            c.frame(r, HOT, 2., false)
        } else if ptr.alt() && self.drag.is_none() {
            loupe(
                c,
                &self.src,
                m,
                ptr.pos,
                self.rgb,
                self.view.win.scale_factor() as f32,
            )
        } else if let Some((_, s)) = &self.tip {
            c.badge(P(w as f32 / 2., 7.), s, 14.)
        } else if self.pending && self.select_all {
            c.badge(P(w as f32 / 2., 7.), "正在识别文字", 14.)
        }
        let result = self.view.paint(c, self.opacity, self.through);
        if u64::from(w) * u64::from(h) > 8 * 1024 * 1024 {
            self.release_frame();
        }
        result
    }
    pub fn release_frame(&mut self) {
        self.release_at = None;
        self.frame = PinFrame::default();
        self.view.release_bitmap();
    }
    fn menu(&mut self) -> Result<()> {
        use crate::keys::shortcut;
        let menu = Menu::new();
        let item =
            |id: &str, title: &str| MenuItem::with_id(format!("pin:{id}"), title, true, None);
        if self.selection.range.is_some() {
            menu.append(&item(
                "copyText",
                shortcut("复制选中文字    Ctrl+C", "复制选中文字    ⌘C"),
            ))?
        }
        for (id, label) in [
            (
                "copy",
                shortcut("复制图片    Ctrl+Shift+C", "复制图片    ⇧⌘C"),
            ),
            ("all", shortcut("全选文字    Ctrl+A", "全选文字    ⌘A")),
            ("save", shortcut("另存为…    Ctrl+S", "另存为…    ⌘S")),
            (
                "quickSave",
                shortcut("快速保存    Ctrl+Shift+S", "快速保存    ⇧⌘S"),
            ),
        ] {
            menu.append(&item(id, label))?
        }
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item("edit", "标注副本    空格"))?;
        menu.append(&item("startCrop", "裁剪"))?;
        let sub = Submenu::new("图像变换", true);
        for (id, label) in [
            ("rotateRight", "顺时针旋转    1"),
            ("rotateLeft", "逆时针旋转    2"),
            ("flipX", "水平翻转    3"),
            ("flipY", "垂直翻转    4"),
            ("gray", "灰度    5"),
            ("invert", "反色    6"),
            ("replace", shortcut("替换    Ctrl+V", "替换    ⌘V")),
            ("undo", shortcut("撤销    Ctrl+Z", "撤销    ⌘Z")),
        ] {
            sub.append(&item(id, label))?
        }
        menu.append(&sub)?;
        for (id, label) in [
            ("reset", "还原大小与透明度    0"),
            (
                "thumb",
                if self.thumbnail {
                    "退出缩略图"
                } else {
                    "缩略图"
                },
            ),
            ("top", if self.top { "取消置顶" } else { "置顶" }),
            ("through", "鼠标穿透"),
            ("close", shortcut("关闭    Esc", "关闭    ⌘W")),
        ] {
            menu.append(&item(id, label))?
        }
        self.view.menu(&menu);
        self.menu = Some(menu);
        Ok(())
    }

    pub fn input(&mut self, e: Input) -> Result<&'static str> {
        use KeyCode::*;
        use MouseButton::*;
        let ptr = &self.view.pointer;
        let pos = ptr.pos;
        let m = self.map();
        let at = m.inv(pos);
        let (ctrl, shift, alt) = (ptr.ctrl(), ptr.shift(), ptr.alt());
        let mut cmd = "";
        match e {
            Input::Close => cmd = "close",
            Input::Down(Right, _) if !self.crop => cmd = "menu",
            Input::Down(Middle, _) => cmd = "reset",
            Input::Down(Left, dbl) => {
                self.deferred = None;
                self.tip = None;
                if self.crop {
                    self.drag = Some(Drag::Crop(at))
                } else if dbl && shift {
                    cmd = "thumb"
                } else if alt {
                    self.drag = Some(Drag::Move(pos))
                } else if let Some(hit) = self.selection.hit(at, 1. / m.2) {
                    self.selection.start(hit, shift, dbl);
                    if !dbl {
                        self.drag = Some(Drag::Text)
                    }
                } else if dbl {
                    if self.pending && !self.known_blank(at) {
                        self.deferred = Some(at);
                        self.note("正在确认文字区域")
                    } else {
                        cmd = "destroy"
                    }
                } else {
                    self.selection.range = None;
                    self.drag = Some(Drag::Move(pos))
                }
            }
            Input::Move => {
                let hit = self.selection.hit(at, 1. / m.2);
                self.view.win.set_cursor_icon(if self.crop {
                    CursorIcon::Crosshair
                } else if !alt && hit.is_some() {
                    CursorIcon::Text
                } else {
                    CursorIcon::Move
                });
                match self.drag {
                    Some(Drag::Move(origin)) if pos.dist(origin) > 3. => {
                        self.drag = None;
                        let _ = self.view.win.drag_window();
                    }
                    Some(Drag::Text) => {
                        let old = self.selection.range;
                        self.selection.extend(at);
                        if self.selection.range == old {
                            return Ok("");
                        }
                    }
                    Some(Drag::Crop(_)) => {}
                    _ if !alt => return Ok(""),
                    _ => {}
                }
            }
            Input::Up(Left) => {
                if let Some(r) = self.region() {
                    if r.2 >= 2. && r.3 >= 2. {
                        return Ok("crop");
                    }
                }
                self.drag = None;
            }
            Input::Lost => self.drag = None,
            Input::Wheel(y) if y != 0. => self.zoom(y > 0.),
            Input::Down(Right, _) | Input::Key(Escape, _) if self.crop => {
                self.crop = false;
                self.drag = None;
                self.tip = None
            }
            Input::Key(k, _) => {
                cmd = match k {
                    Escape if shift => "destroy",
                    Escape => "close",
                    KeyA if ctrl => "all",
                    KeyV if ctrl => "replace",
                    KeyZ if ctrl => "undo",
                    KeyW if ctrl => "close",
                    KeyS if ctrl && shift => "quickSave",
                    KeyS if ctrl => "save",
                    KeyC if ctrl
                        && !shift
                        && (self.selection.range.is_some() || self.pending && self.select_all) =>
                    {
                        "copyText"
                    }
                    KeyC if ctrl => "copy",
                    KeyC if alt => {
                        arboard::Clipboard::new()?.set_text(sample(&self.src, at, self.rgb))?;
                        self.note("颜色已复制");
                        ""
                    }
                    ShiftLeft | ShiftRight if alt => {
                        self.rgb = !self.rgb;
                        ""
                    }
                    Equal | Minus | NumpadAdd | NumpadSubtract => {
                        self.zoom(matches!(k, Equal | NumpadAdd));
                        ""
                    }
                    Digit1 => "rotateRight",
                    Digit2 => "rotateLeft",
                    Digit3 => "flipX",
                    Digit4 => "flipY",
                    Digit5 => "gray",
                    Digit6 => "invert",
                    Digit0 => "reset",
                    Space => "edit",
                    _ => {
                        if let Some((x, y)) = arrow(k) {
                            let step = if shift { 10 } else { 1 };
                            #[cfg(target_os = "macos")]
                            {
                                // A physical pixel on Retina is half a point. AppKit
                                // rounds the window origin, so move in whole points.
                                let win = self.view.native_window();
                                let mut frame = win.frame();
                                frame.origin.x += f64::from(x * step);
                                frame.origin.y -= f64::from(y * step);
                                win.setFrame_display(frame, false);
                            }
                            #[cfg(not(target_os = "macos"))]
                            {
                                let p = self.view.win.outer_position()?;
                                self.view.win.set_outer_position(PhysicalPosition::new(
                                    p.x + x * step,
                                    p.y + y * step,
                                ));
                            }
                        }
                        ""
                    }
                }
            }
            _ => {}
        }
        self.view.win.request_redraw();
        Ok(cmd)
    }
    pub(super) fn transform(&mut self, cmd: &str) -> Result<()> {
        let previous = Snapshot {
            src: self.src.clone(),
            scale: self.scale,
            text: (!self.pending && !self.selection.lines.is_empty())
                .then(|| self.selection.lines.clone()),
        };
        let mut reused = None;
        if cmd == "undo" {
            let saved = self.undo.take().context("没有可撤销的图像操作")?;
            self.src = saved.src;
            self.scale = saved.scale;
            reused = saved.text;
        } else if cmd == "crop" {
            let area = self.region().context("请选择裁剪区域")?.area();
            self.src = media::crop(&self.src, area)?;
            reused = selection::cropped(&self.selection.lines, area);
        } else {
            let img = &*self.src;
            let next = match cmd {
                "replace" => media::clipboard()?,
                "rotateRight" => imageops::rotate90(img),
                "rotateLeft" => imageops::rotate270(img),
                "flipX" => imageops::flip_horizontal(img),
                "flipY" => imageops::flip_vertical(img),
                "gray" => {
                    image::DynamicImage::ImageLumaA8(imageops::grayscale_alpha(img)).into_rgba8()
                }
                "invert" => {
                    let mut out = img.clone();
                    imageops::invert(&mut out);
                    out
                }
                _ => anyhow::bail!("未知图像操作"),
            };
            if cmd == "replace" {
                let size = self.view.win.inner_size();
                self.scale = (size.width as f64 / next.width() as f64)
                    .min(size.height as f64 / next.height() as f64);
                self.thumbnail = false;
            }
            self.src = Arc::new(next);
        }
        if matches!(cmd, "gray" | "invert") && previous.text.is_some() {
            reused = Some(std::mem::take(&mut self.selection.lines));
        }
        self.pending = reused.is_none();
        self.selection.lines = reused.unwrap_or_default();
        self.undo = Some(previous);
        self.release_frame();
        self.opaque = is_opaque(&self.src);
        (self.w, self.h) = self.src.dimensions();
        #[cfg(target_os = "macos")]
        if matches!(cmd, "rotateRight" | "rotateLeft" | "undo") {
            let win = self.view.native_window();
            if let Some(screen) = win.screen() {
                let work = screen.visibleFrame();
                let dpi = screen.backingScaleFactor();
                if !self.thumbnail {
                    self.scale = self
                        .scale
                        .min(work.size.width * dpi / self.w as f64)
                        .min(work.size.height * dpi / self.h as f64);
                }
                let (w, h) = self.dims();
                let mut f = win.frame();
                let centered = |origin: f64, length: f64, new: f64, min: f64, available: f64| {
                    (origin + (length - new) / 2.).clamp(min, min + (available - new).max(0.))
                };
                let width = w as f64 / dpi;
                let height = h as f64 / dpi;
                f.origin.x = centered(
                    f.origin.x,
                    f.size.width,
                    width,
                    work.origin.x,
                    work.size.width,
                );
                f.origin.y = centered(
                    f.origin.y,
                    f.size.height,
                    height,
                    work.origin.y,
                    work.size.height,
                );
                f.size = objc2_foundation::NSSize::new(width, height);
                win.setFrame_display(f, false);
                return Ok(());
            }
        }
        self.resize();
        Ok(())
    }
    pub(super) fn rescue(&self, target: &Target) {
        let win = &self.view.win;
        if let (Ok(pos), Some(primary)) = (win.outer_position(), target.primary_monitor()) {
            let size = win.outer_size();
            if !target.available_monitors().any(|m| {
                let p = m.position();
                let s = m.size();
                pos.x + size.width as i32 > p.x + 30
                    && pos.y + size.height as i32 > p.y + 30
                    && pos.x < p.x + s.width as i32 - 30
                    && pos.y < p.y + s.height as i32 - 30
            }) {
                let p = primary.position();
                win.set_outer_position(PhysicalPosition::new(p.x + 40, p.y + 40));
                self.view.show(false);
            }
        }
    }
}
