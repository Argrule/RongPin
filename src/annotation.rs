use crate::render::*;
use image::{imageops, RgbaImage};
#[derive(Clone)]
pub struct Mark {
    pub tool: &'static str,
    pub color: u32,
    pub size: f32,
    pub points: Vec<P>,
    pub text: String,
}
impl Mark {
    pub fn start(&self) -> P {
        self.points[0]
    }
    fn ends(&self) -> (P, P) {
        (self.start(), *self.points.last().unwrap())
    }
    pub fn hit(&self, p: P) -> bool {
        let (a, b) = self.ends();
        let r = R::between(a, b);
        let tol = self.size / 2. + 5.;
        match self.tool {
            "box" | "ellipse" => r.pad(tol).has(p) && !r.pad(-tol).has(p),
            "mosaic" | "blur" => r.has(p),
            "text" => self.text.lines().enumerate().any(|(i, l)| {
                R(
                    a.0,
                    a.1 + i as f32 * self.size * 1.35,
                    width(l, self.size),
                    self.size * 1.35,
                )
                .has(p)
            }),
            "number" => p.dist(a) < self.size + 14.,
            _ => self.points.windows(2).any(|l| {
                let (a, b) = (l[0], l[1]);
                let (x, y) = (b.0 - a.0, b.1 - a.1);
                let d =
                    (((p.0 - a.0) * x + (p.1 - a.1) * y) / (x * x + y * y).max(0.01)).clamp(0., 1.);
                a.add(x * d, y * d).dist(p)
                    <= tol
                        + if self.tool == "highlighter" {
                            self.size * 2.
                        } else {
                            0.
                        }
            }),
        }
    }
    pub fn update(&mut self, p: P) {
        if self.points.len() > 1 && !matches!(self.tool, "highlighter" | "pen") {
            self.points.pop();
        }
        self.points.push(p);
    }
    pub fn caret(&self) -> P {
        let mut lines = self.text.split('\n');
        let count = lines.clone().count() - 1;
        self.start().add(
            width(lines.next_back().unwrap_or(""), self.size),
            count as f32 * self.size * 1.35,
        )
    }
    pub fn draw(&self, c: &mut Canvas, img: &RgbaImage, m: Map) {
        let (from, to) = self.ends();
        let (a, b) = (m.p(from), m.p(to));
        let col = self.color;
        let size = (self.size * m.2).max(0.3);
        let r = R::between(a, b);
        match self.tool {
            "box" | "ellipse" => c.frame(r, col, size, self.tool == "ellipse"),
            "line" | "arrow" => {
                c.path(&[a, b], col, 255, size);
                if self.tool == "arrow" {
                    let angle = (a.1 - b.1).atan2(a.0 - b.0);
                    let len = (size * 4.5 + 6. * m.2).min(a.dist(b) * 0.65);
                    let tip = |v: f32| b.add(v.cos() * len, v.sin() * len);
                    c.path(&[tip(angle - 0.47), b, tip(angle + 0.47)], col, 255, size);
                }
            }
            "text" => {
                for (i, l) in self.text.lines().enumerate() {
                    c.text(a.add(0., (i as f32 * 1.35 + 0.6) * size), l, size, col)
                }
            }
            "number" => {
                let n = 12. * m.2 + size;
                let b = R(a.0 - n, a.1 - n, 2. * n, 2. * n);
                c.round(b, n, col, 255);
                c.label(b, &self.text, n, if col == WHITE { INK } else { WHITE })
            }
            "mosaic" | "blur" => {
                if r.2 < 0.5 || r.3 < 0.5 {
                    return;
                }
                let cut = R::between(from, to).area();
                let x = cut.x.max(0) as u32;
                let y = cut.y.max(0) as u32;
                let w = cut.w.min(img.width().saturating_sub(x));
                let h = cut.h.min(img.height().saturating_sub(y));
                if w == 0 || h == 0 {
                    return;
                }
                let block = (self.size * 2. + 4.) as u32;
                let tile = imageops::thumbnail(
                    &*imageops::crop_imm(img, x, y, w, h),
                    w.div_ceil(block),
                    h.div_ceil(block),
                );
                let blur = self.tool == "blur";
                let tile = if blur {
                    imageops::blur(&tile, 1.1)
                } else {
                    tile
                };
                let mut pm = tiny_skia::Pixmap::new(tile.width(), tile.height()).unwrap();
                for (dst, p) in pm.data_mut().chunks_exact_mut(4).zip(tile.pixels()) {
                    dst.copy_from_slice(&[p[0], p[1], p[2], 255]);
                }
                let paint = tiny_skia::PixmapPaint {
                    quality: if blur {
                        tiny_skia::FilterQuality::Bilinear
                    } else {
                        tiny_skia::FilterQuality::Nearest
                    },
                    ..Default::default()
                };
                let t = tiny_skia::Transform::from_row(
                    r.2 / tile.width() as f32,
                    0.,
                    0.,
                    r.3 / tile.height() as f32,
                    r.0,
                    r.1,
                );
                c.0.draw_pixmap(0, 0, pm.as_ref(), &paint, t, None);
            }
            _ => {
                let high = self.tool == "highlighter";
                let mut pts: Vec<_> = self.points.iter().map(|&p| m.p(p)).collect();
                if pts.len() == 1 || pts.iter().all(|p| p.dist(a) < 0.1) {
                    pts.push(a.add(0.1, 0.))
                }
                c.path(
                    &pts,
                    col,
                    if high { 95 } else { 255 },
                    if high { size * 5. } else { size },
                );
            }
        }
    }
}
// Record insertions and removals so erasing can be undone without copying bitmaps.
#[derive(Default)]
pub struct Marks {
    pub list: Vec<Mark>,
    undo: Vec<(usize, Option<Mark>)>,
    redo: Vec<(usize, Option<Mark>)>,
}
impl Marks {
    pub fn push(&mut self, m: Mark) {
        self.undo.push((self.list.len(), None));
        self.list.push(m);
        self.redo.clear()
    }
    pub fn erase(&mut self, p: P) {
        if let Some(i) = self.list.iter().rposition(|m| m.hit(p)) {
            self.undo.push((i, Some(self.list.remove(i))));
            self.redo.clear()
        }
    }
    pub fn undo(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some((i, m)) = from.pop() {
            if let Some(m) = m {
                self.list.insert(i, m);
                to.push((i, None))
            } else {
                to.push((i, Some(self.list.remove(i))))
            }
        }
    }
}
