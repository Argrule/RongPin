use super::*;
use crate::{
    annotation::{Mark, Marks},
    render::*,
    toolbar::{Bar, COLORS},
};
#[derive(Clone, Copy)]
enum Drag {
    New(P),
    Move(P, R),
    Resize(P),
    Draw,
    Pan(P, Map),
    Erase,
}
pub struct Editor {
    pub src: Photo,
    #[cfg(target_os = "macos")]
    committed: bool,
    #[cfg(target_os = "macos")]
    composition: Option<mac::Composition>,
    frame: Option<Canvas>,
    pub file: bool,
    pub mode: String,
    screen: R,
    whole: R,
    map: Map,
    windows: Vec<R>,
    pub area: Option<R>,
    edge: Option<usize>,
    drag: Option<Drag>,
    pub draft: Option<Mark>,
    pub marks: Marks,
    pub tool: &'static str,
    pub color: u32,
    pub more: bool,
    pub sampling: bool,
    weight: f32,
    font: f32,
    pub dpi: f32,
    hidden: bool,
    rgb: bool,
    pub tip: String,
}
impl Editor {
    pub fn new(src: Photo, screen: Area, windows: Vec<Area>, mode: String, dpi: f32) -> Self {
        let file = mode == "file";
        let whole = R(0., 0., src.width() as _, src.height() as _);
        let mut e = Self {
            src,
            frame: None,
            #[cfg(target_os = "macos")]
            committed: false,
            #[cfg(target_os = "macos")]
            composition: None,
            file,
            mode,
            whole,
            screen: R(0., 0., screen.w as _, screen.h as _),
            map: Map(0., 0., 1.),
            windows: windows
                .into_iter()
                .filter_map(|w| {
                    let r = R(
                        (w.x - screen.x) as _,
                        (w.y - screen.y) as _,
                        w.w as _,
                        w.h as _,
                    );
                    let a = whole.clamp(P(r.0, r.1));
                    let b = whole.clamp(P(r.right(), r.bottom()));
                    (b.0 > a.0 && b.1 > a.1).then(|| R::between(a, b))
                })
                .collect(),
            area: None,
            edge: None,
            drag: None,
            draft: None,
            marks: Marks::default(),
            tool: "move",
            color: COLORS[0],
            more: false,
            sampling: false,
            weight: 3.,
            font: 24.,
            dpi,
            hidden: false,
            rgb: false,
            tip: String::new(),
        };
        if file {
            e.fit()
        }
        if file || e.mode == "full" {
            e.area = Some(whole)
        }
        e
    }
    fn fit(&mut self) {
        let R(_, _, w, h) = self.screen;
        let mut m = Map::fit(w * 0.92, h * 0.84, &self.src, 1.);
        m.0 = (w - self.whole.2 * m.2).round() / 2.;
        m.1 = (h - self.whole.3 * m.2).round() / 2.;
        self.map = m;
    }
    pub fn export(&self) -> Result<(Photo, Option<Area>)> {
        let a = self.area.context("请先选择截图区域")?.area();
        let crop = media::crop(&self.src, a)?;
        let at = (!self.file).then_some(a);
        if self.marks.list.is_empty() {
            return Ok((crop, at));
        }
        let mut c = Canvas::new(a.w, a.h)?;
        c.image(&crop, Map(0., 0., 1.), !self.file);
        let m = Map(-a.x as f32, -a.y as f32, 1.);
        for mark in &self.marks.list {
            mark.draw(&mut c, &self.src, m)
        }
        Ok((Arc::new(c.into_image()), at))
    }
    pub fn size(&self) -> f32 {
        if self.tool == "text" {
            self.font
        } else {
            self.weight
        }
    }
    fn adjust(&mut self, increase: bool) {
        let n = if increase { 1. } else { -1. };
        if self.tool == "text" {
            self.font = (self.font + n * 2.).clamp(10., 120.)
        } else {
            self.weight = (self.weight + n).clamp(1., 32.)
        }
    }
    fn hover(&self, p: P) -> R {
        self.windows
            .iter()
            .find(|r| r.has(p))
            .copied()
            .unwrap_or(self.whole)
    }
    fn handles(r: R) -> [P; 8] {
        let (x, y, u, v) = (r.0, r.1, r.right(), r.bottom());
        let P(cx, cy) = r.center();
        [
            P(x, y),
            P(cx, y),
            P(u, y),
            P(u, cy),
            P(u, v),
            P(cx, v),
            P(x, v),
            P(x, cy),
        ]
    }
    fn handle(&self, p: P) -> Option<usize> {
        let r = self.map.r(self.area?);
        Self::handles(r)
            .iter()
            .position(|q| q.dist(p) < 6. * self.dpi)
    }
    fn bar(&self) -> Option<Bar> {
        if self.hidden || self.drag.is_some() {
            return None;
        }
        Some(Bar::new(self, self.map.r(self.area?), self.screen))
    }
    pub fn draw(&mut self, ptr: &platform::Pointer) -> Result<&Canvas> {
        // The editor owns one screen-sized buffer for this capture only.
        let mut c = match self.frame.take() {
            Some(frame) => frame,
            None => Canvas::new(self.screen.2 as _, self.screen.3 as _)?,
        };
        let m = self.map;
        let p = ptr.pos;
        let d = self.dpi;
        if self.file {
            c.fill(self.screen, INK, 255);
            c.fill(m.r(self.whole), WHITE, 255)
        }
        c.image(&self.src, m, !self.file);
        for mark in self.marks.list.iter().chain(self.draft.iter()) {
            mark.draw(&mut c, &self.src, m)
        }
        if let Some(mark) = self.writing() {
            let a = m.p(mark.caret());
            c.path(&[a, a.add(0., mark.size * m.2 * 1.15)], mark.color, 255, 2.);
        }
        let area = self.area.unwrap_or_else(|| self.hover(p));
        let r = m.r(area);
        c.shade(r);
        c.frame(
            r,
            if self.area.is_some() { HOT } else { BLUE },
            1.5 * d,
            false,
        );
        if self.area.is_some() && self.drag.is_none() {
            for P(x, y) in Self::handles(r) {
                let a = R(x - 3. * d, y - 3. * d, 6. * d, 6. * d);
                c.fill(a, WHITE, 255);
                c.frame(a, HOT, 1.3 * d, false)
            }
        }
        if !self.file || self.drag.is_some() {
            let size = format!("{} × {}", area.2.round(), area.3.round());
            c.badge(
                P(
                    r.0.max(0.) + 49. * d,
                    if r.1 > 36. * d {
                        r.1 - 34. * d
                    } else {
                        r.1 + 6. * d
                    },
                ),
                &size,
                13. * d,
            )
        }
        if self.area.is_none()
            || self.sampling
            || matches!(self.drag, Some(Drag::New(_) | Drag::Resize(_)))
        {
            loupe(&mut c, &self.src, m, p, self.rgb, d)
        }
        if let Some(bar) = self.bar() {
            bar.draw(&mut c, self, p)
        }
        if !self.tip.is_empty() {
            c.badge(P(self.screen.2 / 2., 16. * d), &self.tip, 14. * d)
        }
        Ok(self.frame.insert(c))
    }
    fn writing(&self) -> Option<&Mark> {
        self.draft.as_ref().filter(|m| m.tool == "text")
    }
    #[cfg(target_os = "macos")]
    pub fn end_input_batch(&mut self) {
        self.committed = false;
    }
    #[cfg(target_os = "macos")]
    pub fn check_composition(&self) -> Result<()> {
        self.composition
            .as_ref()
            .context("Missing native IME client")?
            .check()
    }
    pub fn finish(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.composition = None;
            self.committed = false;
        }
        if let Some(m) = self.draft.take() {
            if m.tool != "text" || !m.text.trim().is_empty() {
                self.marks.push(m)
            }
        }
        self.drag = None
    }
    fn button(&mut self, id: &'static str, color: Option<u32>) -> &'static str {
        self.finish();
        match id {
            "pin" | "save" | "copy" | "close" | "ocr" | "gif" | "mp4" | "scroll" => return id,
            "back" => self.mode = "capture".into(),
            "scrollMode" => self.mode = "scroll".into(),
            "video" => self.mode = "record".into(),
            "undo" | "redo" => self.marks.undo(id == "redo"),
            "more" => {
                self.more = !self.more;
                if !self.more
                    && matches!(
                        self.tool,
                        "line" | "blur" | "highlighter" | "eraser" | "number"
                    )
                {
                    self.tool = "move"
                }
            }
            "color" => self.color = color.unwrap(),
            "sample" => self.sampling = !self.sampling,
            "smaller" | "larger" => self.adjust(id == "larger"),
            "size" => {}
            _ => {
                self.tool = if self.tool == id { "move" } else { id };
                self.sampling = false
            }
        }
        ""
    }
    fn done(&mut self) -> &'static str {
        self.hidden = false;
        match self.mode.as_str() {
            "quickCopy" => "copy",
            "ocr" => "ocr",
            _ => "",
        }
    }
    fn cancel(&mut self) -> &'static str {
        if self.sampling {
            self.sampling = false
        } else if self.draft.is_some() {
            self.draft = None;
            #[cfg(target_os = "macos")]
            {
                self.composition = None;
                self.committed = false;
            }
            self.drag = None
        } else if self.drag.take().is_some() {
            if self.area.is_some_and(|r| r.2 < 1. || r.3 < 1.) {
                self.area = None
            }
        } else if self.tool != "move" {
            self.tool = "move"
        } else if self.area.is_some() && !self.file {
            self.area = None;
            self.marks = Marks::default()
        } else {
            return "close";
        }
        ""
    }
    fn start(&mut self, p: P, ptr: &platform::Pointer, dbl: bool) -> &'static str {
        if let Some(bar) = self.bar() {
            if let Some(b) = bar.hit(ptr.pos) {
                return self.button(b.1, b.3);
            }
            if bar.has(ptr.pos) {
                return "";
            }
        }
        self.finish();
        if self.sampling {
            let [r, g, b, _] = self
                .src
                .get_pixel(
                    (p.0 as u32).min(self.src.width() - 1),
                    (p.1 as u32).min(self.src.height() - 1),
                )
                .0;
            self.color = u32::from_be_bytes([0, r, g, b]);
            self.sampling = false;
        } else if self.file && ptr.alt() {
            self.drag = Some(Drag::Pan(ptr.pos, self.map))
        } else if let Some(i) = self.handle(ptr.pos) {
            let r = self.area.unwrap();
            self.drag = Some(Drag::Resize(Self::handles(r)[(i + 4) % 8]));
            self.edge = Some(i);
        } else if let Some(r) = self.area.filter(|r| r.has(p)) {
            match self.tool {
                "move" if dbl => return "copy",
                "move" => self.drag = Some(Drag::Move(p, r)),
                "eraser" => {
                    self.marks.erase(p);
                    self.drag = Some(Drag::Erase)
                }
                _ => {
                    let mut mark = Mark {
                        tool: self.tool,
                        color: self.color,
                        size: self.size(),
                        points: vec![p],
                        text: String::new(),
                    };
                    if self.tool == "number" {
                        mark.text = (self
                            .marks
                            .list
                            .iter()
                            .filter(|m| m.tool == "number")
                            .count()
                            + 1)
                        .to_string();
                        self.marks.push(mark);
                    } else {
                        self.draft = Some(mark);
                        if self.tool != "text" {
                            self.drag = Some(Drag::Draw)
                        }
                    }
                }
            }
        } else if self.whole.has(self.map.inv(ptr.pos)) {
            self.area = None;
            self.drag = Some(Drag::New(p));
        }
        ""
    }
    fn moving(&mut self, p: P, ptr: &platform::Pointer) {
        match self.drag {
            Some(Drag::New(a)) => {
                let mut b = p;
                if ptr.shift() {
                    let x = p.0 - a.0;
                    let y = p.1 - a.1;
                    let n = x.abs().min(y.abs());
                    b = a.add(x.signum() * n, y.signum() * n)
                }
                self.area = Some(R::between(a, b))
            }
            Some(Drag::Resize(a)) => {
                let mut r = R::between(a, p);
                let prev = self.area.unwrap();
                match self.edge {
                    Some(1 | 5) => {
                        r.0 = prev.0;
                        r.2 = prev.2
                    }
                    Some(3 | 7) => {
                        r.1 = prev.1;
                        r.3 = prev.3
                    }
                    _ => {}
                }
                if r.2 >= 1. && r.3 >= 1. {
                    self.area = Some(r)
                }
            }
            Some(Drag::Move(a, r)) => self.area = Some(self.translated(r, p.0 - a.0, p.1 - a.1)),
            Some(Drag::Draw) => {
                if let Some(m) = self.draft.as_mut() {
                    m.update(self.area.unwrap().clamp(p))
                }
            }
            Some(Drag::Erase) => self.marks.erase(p),
            Some(Drag::Pan(a, m)) => {
                self.map = Map(m.0 + ptr.pos.0 - a.0, m.1 + ptr.pos.1 - a.1, m.2)
            }
            None => {}
        }
    }
    fn translated(&self, r: R, x: f32, y: f32) -> R {
        R(
            (r.0 + x).clamp(0., (self.whole.2 - r.2).max(0.)),
            (r.1 + y).clamp(0., (self.whole.3 - r.3).max(0.)),
            r.2,
            r.3,
        )
    }

    fn history_key(&mut self, k: KeyCode, shift: bool) {
        if !cfg!(target_os = "macos") && k == KeyCode::KeyZ && shift {
            self.marks = Marks::default();
        } else {
            self.marks.undo(k == KeyCode::KeyY || shift);
        }
    }

    fn key(
        &mut self,
        k: KeyCode,
        text: String,
        ptr: &platform::Pointer,
        last: Option<Area>,
        win: &Window,
    ) -> Result<&'static str> {
        use KeyCode::*;
        let (ctrl, shift) = (ptr.ctrl(), ptr.shift());
        #[cfg(target_os = "macos")]
        if k == KeyW && ptr.mods.super_key() {
            return Ok("close");
        }
        if k == Escape {
            return Ok(self.cancel());
        }
        if self.writing().is_some() {
            let m = self.draft.as_mut().unwrap();
            match k {
                Enter | NumpadEnter if shift => m.text.push('\n'),
                Enter | NumpadEnter => self.finish(),
                Backspace => {
                    use unicode_segmentation::UnicodeSegmentation;
                    if let Some((i, _)) = m.text.grapheme_indices(true).next_back() {
                        m.text.truncate(i);
                    }
                }
                KeyV if ctrl => m.text.extend(
                    arboard::Clipboard::new()?
                        .get_text()?
                        .replace('\r', "")
                        .chars()
                        .take(12000),
                ),
                _ if !ctrl => m.text.extend(text.chars().filter(|c| !c.is_control())),
                _ => {}
            }
            return Ok("");
        }
        if self.drag.is_some() {
            return Ok("");
        }
        let has = self.area.is_some();
        Ok(match k {
            ShiftLeft | ShiftRight if !has || self.sampling => {
                self.rgb = !self.rgb;
                ""
            }
            Comma | Period if !ctrl && self.marks.list.is_empty() => {
                if k == Comma {
                    "older"
                } else {
                    "newer"
                }
            }
            KeyR if !ctrl && !self.file && self.marks.list.is_empty() => {
                if let Some(r) = last
                    .map(R::from)
                    .filter(|r| r.right() <= self.whole.2 && r.bottom() <= self.whole.3)
                {
                    self.area = Some(r);
                    self.done()
                } else {
                    self.tip = "没有可用的上次选区".into();
                    ""
                }
            }
            KeyW | KeyS | KeyA | KeyD if !has && !ctrl => {
                let (x, y) = match k {
                    KeyW => (0., -1.),
                    KeyS => (0., 1.),
                    KeyA => (-1., 0.),
                    _ => (1., 0.),
                };
                let _ = win.set_cursor_position(PhysicalPosition::new(
                    (ptr.pos.0 + x) as i32,
                    (ptr.pos.1 + y) as i32,
                ));
                ""
            }
            KeyC if !has => {
                arboard::Clipboard::new()?.set_text(sample(
                    &self.src,
                    self.map.inv(ptr.pos),
                    self.rgb,
                ))?;
                "close"
            }
            KeyA if ctrl => {
                self.area = Some(self.whole);
                self.done()
            }
            Digit0 if self.file => {
                self.fit();
                ""
            }
            _ if !has => "",
            Space => {
                self.hidden = !self.hidden;
                ""
            }
            Enter | NumpadEnter | KeyC if k != KeyC || ctrl => match &*self.mode {
                "record" => "mp4",
                "scroll" => "scroll",
                _ => "copy",
            },
            KeyS if ctrl => {
                if shift {
                    "quickSave"
                } else {
                    "save"
                }
            }
            KeyV if ctrl && self.tool != "move" => {
                let text = arboard::Clipboard::new()?.get_text().unwrap_or_default();
                if let Some(col) = color(text.trim()) {
                    self.color = col;
                    self.tip = format!("标注颜色  #{col:06X}")
                } else {
                    self.tip = "请复制 HEX 或 RGB 色值".into()
                }
                ""
            }
            #[cfg(target_os = "macos")]
            Backspace if ptr.mods.super_key() && ptr.alt() => {
                self.marks = Marks::default();
                ""
            }
            KeyZ | KeyY if ctrl => {
                self.history_key(k, shift);
                ""
            }
            KeyT | KeyP if ctrl == (k == KeyT) => "pin",
            KeyO if !ctrl => "ocr",
            _ => {
                if let Some((x, y)) = arrow(k) {
                    let mut r = self.area.unwrap();
                    if ctrl {
                        let n = if shift { -1. } else { 1. };
                        if x < 0 {
                            r.0 -= n;
                            r.2 += n
                        }
                        if y < 0 {
                            r.1 -= n;
                            r.3 += n
                        }
                        if x > 0 {
                            r.2 += n
                        }
                        if y > 0 {
                            r.3 += n
                        }
                        if r.0 >= 0.
                            && r.1 >= 0.
                            && r.right() <= self.whole.2
                            && r.bottom() <= self.whole.3
                            && r.2 >= 2.
                            && r.3 >= 2.
                        {
                            self.area = Some(r)
                        }
                    } else {
                        let n = if shift { 10. } else { 1. };
                        self.area = Some(self.translated(r, x as f32 * n, y as f32 * n))
                    }
                }
                ""
            }
        })
    }
    pub fn input(&mut self, e: Input, view: &View, last: Option<Area>) -> Result<&'static str> {
        use MouseButton::*;
        let ptr = &view.pointer;
        let raw = self.map.inv(ptr.pos);
        let p = self.whole.clamp(P(raw.0.round(), raw.1.round()));
        if !matches!(e, Input::Move | Input::Mods) {
            self.tip.clear()
        }
        // Tao on macOS queues insertText before the physical key for the
        // same keystroke. Only consume that paired key, never repeated text.
        #[cfg(target_os = "macos")]
        if std::mem::take(&mut self.committed)
            && self.writing().is_some()
            && matches!(&e, Input::Key(_, _))
            && !ptr.ctrl()
        {
            return Ok("");
        }
        let cmd = match e {
            Input::Close => "close",
            Input::Down(Right, _) => self.cancel(),
            Input::Down(Middle, _) if self.area.is_some() => "pin",
            Input::Down(Left, dbl) => self.start(p, ptr, dbl),
            Input::Move => {
                self.moving(p, ptr);
                let icon = if self.bar().is_some_and(|b| b.has(ptr.pos)) {
                    CursorIcon::Hand
                } else if let Some(i) = self.handle(ptr.pos) {
                    [
                        CursorIcon::NwseResize,
                        CursorIcon::NsResize,
                        CursorIcon::NeswResize,
                        CursorIcon::EwResize,
                    ][i % 4]
                } else if self.tool == "move" && self.area.is_some_and(|r| r.has(p)) {
                    CursorIcon::Move
                } else if self.tool == "text" {
                    CursorIcon::Text
                } else {
                    CursorIcon::Crosshair
                };
                view.win.set_cursor_icon(icon);
                ""
            }
            Input::Up(Left) if self.drag.is_some() => {
                self.moving(p, ptr);
                if let Some(Drag::New(a)) = self.drag {
                    if a.dist(p) < 3. || self.area.is_none_or(|r| r.2 < 1. || r.3 < 1.) {
                        self.area = Some(self.hover(a))
                    }
                    self.drag = None;
                    self.done()
                } else {
                    self.finish();
                    ""
                }
            }
            Input::Wheel(y) if self.file && (ptr.ctrl() || self.tool == "move") => {
                let s = (self.map.2 * if y > 0. { 1.12 } else { 1. / 1.12 }).clamp(0.005, 12.);
                self.map = Map(ptr.pos.0 - raw.0 * s, ptr.pos.1 - raw.1 * s, s);
                ""
            }
            Input::Wheel(y) if self.tool != "move" => {
                self.adjust(y > 0.);
                ""
            }
            Input::Key(k, text) => self.key(k, text, ptr, last, &view.win)?,
            Input::Text(s) => {
                if let Some(m) = self.draft.as_mut().filter(|m| m.tool == "text") {
                    #[cfg(target_os = "macos")]
                    {
                        let committed: String = s.chars().filter(|c| !c.is_control()).collect();
                        if !ptr.ctrl() && !committed.is_empty() {
                            m.text.push_str(&committed);
                            self.committed = true;
                        }
                    }
                    #[cfg(not(target_os = "macos"))]
                    m.text.push_str(&s)
                }
                ""
            }
            Input::Lost if self.drag.is_some() => {
                self.finish();
                ""
            }
            _ => "",
        };
        if let Some(m) = self.writing() {
            let p = self.map.p(m.caret());
            #[cfg(target_os = "macos")]
            {
                let size = m.size * self.map.2;
                if self.composition.is_none() {
                    self.composition = mac::Composition::open(&view.win);
                }
                if let Some(input) = &self.composition {
                    input.place(p, size);
                    return Ok(cmd);
                }
            }
            view.win
                .set_ime_position(PhysicalPosition::new(p.0 as i32, p.1 as i32))
        }
        Ok(cmd)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    fn sample_editor() -> Editor {
        let img = Arc::new(RgbaImage::from_fn(1080, 660, |x, y| {
            Rgba([(230 + x / 60) as u8, (240 + y / 70) as u8, 247, 255])
        }));
        Editor::new(
            img,
            Area {
                x: -1080,
                y: 0,
                w: 1080,
                h: 660,
            },
            vec![Area {
                x: -1100,
                y: 10,
                w: 500,
                h: 310,
            }],
            "capture".into(),
            1.25,
        )
    }
    #[test]
    fn pin_is_immediately_left_of_cancel() {
        let mut e = sample_editor();
        e.area = Some(R(60., 40., 910., 378.));
        for (more, tool, dpi) in [(false, "move", 1.), (true, "text", 2.)] {
            e.more = more;
            e.tool = tool;
            e.dpi = dpi;
            let bar = e.bar().unwrap();
            let mut ids = Vec::new();
            for x in 0..1080 {
                if let Some(button) = bar.hit(P(x as f32, 451.)) {
                    if ids.last() != Some(&button.1) {
                        ids.push(button.1);
                    }
                }
            }
            assert!(ids.ends_with(&["save", "pin", "close", "copy"]), "{ids:?}");
        }
    }

    #[test]
    fn select_window_and_export_marks() {
        let mut e = sample_editor();
        let r = e.hover(P(200., 20.));
        assert_eq!((r.0, r.1, r.2, r.3), (0., 10., 480., 310.));
        e.area = Some(R(60., 40., 780., 378.));
        let (original, at) = e.export().unwrap();
        assert_eq!(at.unwrap().x, 60);
        assert_eq!(original.dimensions(), (780, 378));
        e.marks.push(Mark {
            tool: "box",
            color: HOT,
            size: 5.,
            points: vec![P(110., 90.), P(310., 210.)],
            text: String::new(),
        });
        let (after, _) = e.export().unwrap();
        assert_ne!(after, original);
        assert_eq!(after.get_pixel(50, 55).0, [241, 90, 40, 255]);
        e.marks.erase(P(110., 120.));
        assert_eq!(e.export().unwrap().0, original);
        e.marks.undo(false);
        assert_eq!(e.export().unwrap().0, after);
        e.marks.undo(true);
        assert_eq!(e.export().unwrap().0, original);
    }
    #[test]
    fn annotation_history_shortcuts() {
        let mut e = sample_editor();
        e.marks.push(Mark {
            tool: "box",
            color: HOT,
            size: 3.,
            points: vec![P(2., 3.), P(9., 8.)],
            text: String::new(),
        });
        e.history_key(KeyCode::KeyZ, false);
        assert!(e.marks.list.is_empty());
        e.history_key(KeyCode::KeyY, false);
        assert_eq!(e.marks.list.len(), 1);
        #[cfg(target_os = "macos")]
        e.history_key(KeyCode::KeyZ, false);
        e.history_key(KeyCode::KeyZ, true);
        assert_eq!(e.marks.list.len(), usize::from(cfg!(target_os = "macos")));
    }

    #[test]
    fn rendering_and_toolbar() {
        let mut e = sample_editor();
        e.area = Some(R(45., 52., 974., 381.));
        e.tool = "arrow";
        e.more = true;
        let mut ptr = platform::Pointer::default();
        ptr.pos = P(400., 300.);
        for (i, tool) in [
            "box",
            "ellipse",
            "arrow",
            "pen",
            "text",
            "number",
            "highlighter",
            "mosaic",
            "blur",
            "line",
        ]
        .into_iter()
        .enumerate()
        {
            let a = P(110. + (i % 5) as f32 * 176., 110. + (i / 5) as f32 * 172.);
            e.marks.push(Mark {
                tool,
                color: COLORS[i % 5],
                size: if tool == "text" { 22. } else { 4. },
                points: vec![a, a.add(110., 64.)],
                text: if tool == "number" {
                    "1"
                } else {
                    "截图 · Pin"
                }
                .into(),
            });
        }
        e.draw(&ptr).unwrap();
        let frame = e.frame.take().unwrap().into_image();
        assert_eq!(frame.dimensions(), (1080, 660));
        assert!(frame.get_pixel(500, 650)[0] < 200);
        if let Ok(path) = std::env::var("RONGPIN_TEST_PREVIEW") {
            frame.save(path).unwrap()
        }
        let (img, _) = e.export().unwrap();
        assert_eq!(frame.get_pixel(300, 120), img.get_pixel(255, 68));
        e.mode = "record".into();
        e.draw(&ptr).unwrap();
        e.mode = "scroll".into();
        e.draw(&ptr).unwrap();
    }
    #[test]
    fn reused_frame_matches_fresh_after_drag_and_annotation() {
        let mut e = sample_editor();
        let mut ptr = platform::Pointer::default();
        ptr.pos = P(25., 80.);
        e.start(ptr.pos, &ptr, false);
        ptr.pos = P(702., 551.);
        e.moving(ptr.pos, &ptr);
        let buffer = e.draw(&ptr).unwrap().0.data().as_ptr();
        e.finish();
        e.marks.push(Mark {
            tool: "arrow",
            color: HOT,
            size: 4.,
            points: vec![P(40., 120.), P(390., 440.)],
            text: String::new(),
        });
        ptr.pos = P(404., 301.);
        let reused = e.draw(&ptr).unwrap();
        assert_eq!(buffer, reused.0.data().as_ptr());
        let rendered = e.frame.take().unwrap();
        assert_eq!(rendered.0, e.draw(&ptr).unwrap().0);
    }
    #[test]
    fn drag_and_quick_copy() {
        let mut e = sample_editor();
        e.mode = "quickCopy".into();
        let mut ptr = platform::Pointer::default();
        ptr.pos = P(17., 16.);
        e.start(ptr.pos, &ptr, false);
        ptr.pos = P(207., 120.);
        e.moving(ptr.pos, &ptr);
        assert_eq!(e.done(), "copy");
        assert_eq!(e.export().unwrap().0.dimensions(), (190, 104));
    }
}
