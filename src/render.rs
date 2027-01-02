use super::*;
#[cfg(not(target_os = "macos"))]
use ab_glyph::{Font, FontVec, ScaleFont};
use image::RgbaImage;
use tiny_skia::*;
use unicode_segmentation::UnicodeSegmentation;
pub const INK: u32 = 0x202737;
pub const HOT: u32 = 0xf15a28;
pub const WHITE: u32 = 0xffffff;
pub const BLUE: u32 = 0x288aff;
#[derive(Clone, Copy, Debug, Default)]
pub struct P(pub f32, pub f32);
impl P {
    pub fn dist(self, b: P) -> f32 {
        (self.0 - b.0).hypot(self.1 - b.1)
    }
    pub fn add(self, x: f32, y: f32) -> Self {
        P(self.0 + x, self.1 + y)
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct R(pub f32, pub f32, pub f32, pub f32);
impl R {
    pub fn between(a: P, b: P) -> Self {
        R(
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )
    }
    pub fn right(self) -> f32 {
        self.0 + self.2
    }
    pub fn bottom(self) -> f32 {
        self.1 + self.3
    }
    pub fn center(self) -> P {
        P(self.0 + self.2 / 2., self.1 + self.3 / 2.)
    }
    pub fn pad(self, n: f32) -> Self {
        R(self.0 - n, self.1 - n, self.2 + 2. * n, self.3 + 2. * n)
    }
    pub fn has(self, p: P) -> bool {
        p.0 >= self.0 && p.1 >= self.1 && p.0 < self.right() && p.1 < self.bottom()
    }
    pub fn clamp(self, p: P) -> P {
        P(
            p.0.clamp(self.0, self.right()),
            p.1.clamp(self.1, self.bottom()),
        )
    }
    pub fn area(self) -> Area {
        Area {
            x: self.0.round() as _,
            y: self.1.round() as _,
            w: (self.right().round() - self.0.round()).max(1.) as _,
            h: (self.bottom().round() - self.1.round()).max(1.) as _,
        }
    }
    fn rect(self) -> Option<Rect> {
        Rect::from_xywh(self.0, self.1, self.2, self.3)
    }
}
impl From<Area> for R {
    fn from(a: Area) -> Self {
        R(a.x as _, a.y as _, a.w as _, a.h as _)
    }
}
#[derive(Copy, Clone)]
pub struct Map(pub f32, pub f32, pub f32);
impl Map {
    pub fn fit(w: f32, h: f32, img: &RgbaImage, limit: f32) -> Self {
        let s = (w / img.width() as f32)
            .min(h / img.height() as f32)
            .min(limit);
        Map(
            ((w - img.width() as f32 * s) / 2.).round(),
            ((h - img.height() as f32 * s) / 2.).round(),
            s,
        )
    }
    pub fn p(self, p: P) -> P {
        P(p.0 * self.2 + self.0, p.1 * self.2 + self.1)
    }
    pub fn inv(self, p: P) -> P {
        P((p.0 - self.0) / self.2, (p.1 - self.1) / self.2)
    }
    pub fn r(self, r: R) -> R {
        R(
            self.0 + r.0 * self.2,
            self.1 + r.1 * self.2,
            self.2 * r.2,
            self.2 * r.3,
        )
    }
}
fn rgb(color: u32) -> [u8; 3] {
    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
}
fn paint(col: u32, a: u8) -> Paint<'static> {
    let [r, g, b] = rgb(col);
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p
}
pub fn is_opaque(img: &RgbaImage) -> bool {
    img.as_raw().as_chunks::<4>().0.iter().all(|p| p[3] == 255)
}

// Retain the scaled image only while the user is interacting. The frame
// contains the previous overlay. Restore just the rows it touched.
#[derive(Default)]
pub struct PinFrame {
    frame: Option<Canvas>,
    clean: Option<tiny_skia::Pixmap>,
    dirty: (u32, u32),
}
impl PinFrame {
    pub fn prepare(
        &mut self,
        img: &RgbaImage,
        m: Map,
        opaque: bool,
        size: (u32, u32),
        dirty: (u32, u32),
    ) -> Result<&mut Canvas> {
        let (w, h) = size;
        if !self
            .frame
            .as_ref()
            .is_some_and(|c| c.0.width() == w && c.0.height() == h)
        {
            *self = Self::default();
            let mut c = Canvas::new(w, h)?;
            c.pin_image(img, m, opaque);
            c.frame(c.bounds().pad(-0.5), 0x8992a1, 1., false);
            self.frame = Some(c);
        }
        let frame = self.frame.as_mut().unwrap();
        if let Some(clean) = &self.clean {
            let stride = w as usize * 4;
            let (a, b) = self.dirty;
            if a < b && a < h {
                let span = a as usize * stride..b.min(h) as usize * stride;
                frame.0.data_mut()[span.clone()].copy_from_slice(&clean.data()[span]);
            }
        } else if dirty.0 < dirty.1 && frame.0.data().len() <= 32 * 1024 * 1024 {
            self.clean = Some(frame.0.clone());
        }
        self.dirty = dirty;
        Ok(frame)
    }
}

pub struct Canvas(pub Pixmap);
impl Canvas {
    pub fn new(w: u32, h: u32) -> Result<Self> {
        ensure!(u64::from(w) * u64::from(h) <= 100_000_000, "画布尺寸过大");
        Ok(Self(Pixmap::new(w, h).context("无法创建画布")?))
    }
    pub fn bounds(&self) -> R {
        R(0., 0., self.0.width() as _, self.0.height() as _)
    }
    pub fn fill(&mut self, r: R, col: u32, a: u8) {
        if let Some(r) = r.rect() {
            self.0
                .fill_rect(r, &paint(col, a), Transform::identity(), None);
        }
    }
    pub fn round(&mut self, r: R, n: f32, col: u32, a: u8) {
        let R(x, y, w, h) = r;
        let (u, v) = (x + w, y + h);
        let n = n.min(w / 2.).min(h / 2.);
        let mut b = PathBuilder::new();
        b.move_to(x + n, y);
        b.line_to(u - n, y);
        b.quad_to(u, y, u, y + n);
        b.line_to(u, v - n);
        b.quad_to(u, v, u - n, v);
        b.line_to(x + n, v);
        b.quad_to(x, v, x, v - n);
        b.line_to(x, y + n);
        b.quad_to(x, y, x + n, y);
        b.close();
        if let Some(path) = b.finish() {
            self.0.fill_path(
                &path,
                &paint(col, a),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    fn stroke(&mut self, path: Path, col: u32, a: u8, width: f32) {
        let st = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.0
            .stroke_path(&path, &paint(col, a), &st, Transform::identity(), None)
    }
    pub fn frame(&mut self, r: R, col: u32, width: f32, oval: bool) {
        if let Some(r) = r.rect() {
            if oval {
                if let Some(p) = PathBuilder::from_oval(r) {
                    self.stroke(p, col, 255, width)
                }
            } else {
                self.stroke(PathBuilder::from_rect(r), col, 255, width)
            }
        }
    }
    pub fn path(&mut self, points: &[P], col: u32, a: u8, width: f32) {
        if let Some(p) = points.first() {
            let mut b = PathBuilder::new();
            b.move_to(p.0, p.1);
            for p in &points[1..] {
                b.line_to(p.0, p.1)
            }
            if let Some(p) = b.finish() {
                self.stroke(p, col, a, width)
            }
        }
    }
    pub fn shade(&mut self, r: R) {
        let R(_, _, w, h) = self.bounds();
        // Integral selection edges have no partial coverage. Blend directly in
        // premultiplied RGBA, leaving the selected span of each row untouched.
        if r.0 >= 0.
            && r.1 >= 0.
            && r.2 >= 0.
            && r.3 >= 0.
            && r.right() <= w
            && r.bottom() <= h
            && [r.0, r.1, r.2, r.3].iter().all(|v| v.fract() == 0.)
        {
            let stride = self.0.width() as usize * 4;
            let pixels = self.0.data_mut();
            let (top, rest) = pixels.split_at_mut(r.1 as usize * stride);
            let (middle, bottom) = rest.split_at_mut(r.3 as usize * stride);
            dim(top);
            dim(bottom);
            for row in middle.chunks_exact_mut(stride) {
                dim(&mut row[..r.0 as usize * 4]);
                dim(&mut row[r.right() as usize * 4..]);
            }
            return;
        }
        self.shade_rects(r)
    }
    fn shade_rects(&mut self, r: R) {
        let R(_, _, w, h) = self.bounds();
        for b in [
            R(0., 0., w, r.1),
            R(0., r.bottom(), w, h - r.bottom()),
            R(0., r.1, r.0, r.3),
            R(r.right(), r.1, w - r.right(), r.3),
        ] {
            self.fill(b, 0x07101c, 116)
        }
    }
    // Pins have a white backing. When the image fills it we can write each
    // pixel once, without clearing the canvas or blending a white rectangle.
    pub fn pin_image(&mut self, img: &RgbaImage, m: Map, opaque: bool) {
        let (w, h) = (self.0.width(), self.0.height());
        // Leave a margin around half-pixel edges for the rasterizer's
        // fixed-point coverage rounding. Letterboxing uses the usual path.
        if !opaque && m.2 == 1. && m.0 == 0. && m.1 == 0. && (w, h) == img.dimensions() {
            // Flatten directly onto the white backing, without a premultiplied clone.
            for (dst, src) in self
                .0
                .data_mut()
                .chunks_exact_mut(4)
                .zip(img.as_raw().chunks_exact(4))
            {
                let a = src[3] as u16;
                for i in 0..3 {
                    dst[i] = ((src[i] as u16 * a + 127) / 255 + 255 - a) as u8;
                }
                dst[3] = 255;
            }
            return;
        }
        if opaque
            && m.0 == 0.
            && m.1 == 0.
            && (img.width() as f32 * m.2 - w as f32).abs() < 0.49
            && (img.height() as f32 * m.2 - h as f32).abs() < 0.49
        {
            if m.2 == 1. {
                self.0.data_mut().copy_from_slice(img.as_raw());
            } else {
                scale_on_white(img, self.0.data_mut(), w as usize, m.2);
            }
        } else {
            self.fill(self.bounds(), WHITE, 255);
            self.image(img, m, opaque);
        }
    }
    pub fn image(&mut self, img: &RgbaImage, m: Map, opaque: bool) {
        let (w, h) = img.dimensions();
        let mut owned;
        let has_alpha = !opaque && !is_opaque(img);
        let data = if has_alpha {
            owned = img.as_raw().clone();
            for p in owned.chunks_exact_mut(4) {
                let a = p[3] as u16;
                for c in &mut p[..3] {
                    *c = ((*c as u16 * a + 127) / 255) as _
                }
            }
            &owned
        } else {
            img.as_raw()
        };
        if !has_alpha
            && m.2 == 1.
            && m.0 == 0.
            && m.1 == 0.
            && self.0.width() == w
            && self.0.height() == h
        {
            self.0.data_mut().copy_from_slice(data);
            return;
        }
        if let Some(p) = PixmapRef::from_bytes(data, w, h) {
            let paint = PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            };
            self.0.draw_pixmap(
                0,
                0,
                p,
                &paint,
                Transform::from_row(m.2, 0., 0., m.2, m.0, m.1),
                None,
            )
        }
    }
    pub fn into_image(self) -> RgbaImage {
        let (w, h) = (self.0.width(), self.0.height());
        let mut bytes = self.0.take();
        for p in bytes.chunks_exact_mut(4) {
            if p[3] > 0 && p[3] != 255 {
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = (((*c as u32 * 255 + a / 2) / a).min(255)) as u8
                }
            }
        }
        RgbaImage::from_raw(w, h, bytes).unwrap()
    }
    #[cfg(target_os = "macos")]
    pub fn text(&mut self, p: P, s: &str, size: f32, col: u32) {
        crate::mac::text(s, size, col, Some(&mut self.0), p.0, p.1);
    }
    #[cfg(not(target_os = "macos"))]
    pub fn text(&mut self, p: P, s: &str, size: f32, col: u32) {
        let (w, h) = (self.0.width() as i32, self.0.height() as i32);
        let buf = self.0.data_mut();
        FONT.with(|font| {
            let Some(font) = font else { return };
            let f = font.as_scaled(size * 1.26);
            let mut x = p.0;
            for c in s.chars() {
                let mut g = f.scaled_glyph(c);
                g.position =
                    ab_glyph::point(x.round(), (p.1 + (f.ascent() + f.descent()) * 0.5).round());
                x += f.h_advance(g.id);
                if let Some(out) = font.outline_glyph(g) {
                    let b = out.px_bounds();
                    out.draw(|dx, dy, a| {
                        let x = b.min.x as i32 + dx as i32;
                        let y = b.min.y as i32 + dy as i32;
                        if x < 0 || x >= w || y < 0 || y >= h {
                            return;
                        }
                        let i = (y * w + x) as usize * 4;
                        let a = (a * 255.) as u16;
                        for (dst, src) in buf[i..i + 4]
                            .iter_mut()
                            .zip(rgb(col).into_iter().chain([255]))
                        {
                            *dst = ((src as u16 * a + *dst as u16 * (255 - a) + 127) / 255) as u8;
                        }
                    });
                }
                if x >= w as f32 {
                    break;
                }
            }
        });
    }
    pub fn label(&mut self, r: R, s: &str, size: f32, col: u32) {
        let p = r.center();
        self.text(p.add(-width(s, size) / 2., 0.), s, size, col)
    }
    pub fn badge(&mut self, p: P, s: &str, size: f32) {
        let w = width(s, size) + size * 1.6;
        let h = size * 2.15;
        let r = R(
            (p.0 - w / 2.).max(0.).min((self.bounds().2 - w).max(0.)),
            p.1,
            w,
            h,
        );
        self.round(r, 7., INK, 244);
        self.label(r, s, size, WHITE)
    }
}
// Match tiny-skia's low-precision source-over rounding for #07101c at alpha 116.
fn dim(bytes: &mut [u8]) {
    // Two independent 16-bit lanes per multiply. Each product fits in its lane.
    const MASK: u32 = 0x00ff00ff;
    for p in bytes.as_chunks_mut::<4>().0 {
        let rgba = u32::from_le_bytes(*p);
        let rb = (rgba & MASK) * 139 + MASK;
        let ga = ((rgba >> 8) & MASK) * 139 + MASK;
        let dimmed = ((rb >> 8) & MASK) | (ga & !MASK);
        *p = (dimmed + u32::from_le_bytes([3, 7, 13, 116])).to_le_bytes();
    }
}

// Axis-aligned bilinear sampling. Reuse horizontal coordinates for every row
// and keep the same sample order, white backing and rounding as tiny-skia.
fn scale_on_white(img: &RgbaImage, dst: &mut [u8], width: usize, scale: f32) {
    let inv = scale.recip();
    let axis = |i: usize, n: usize| {
        let center = (i as f32 + 0.5) * inv;
        let a = center - 0.5;
        (
            (a as usize).min(n - 1),
            ((a + 1.) as usize).min(n - 1),
            (center + 0.5).fract(),
        )
    };
    let stride = img.width() as usize;
    let columns: Vec<_> = (0..width).map(|x| axis(x, stride)).collect();
    let src = img.as_raw().as_chunks::<4>().0;
    for (y, row) in dst
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(width)
        .enumerate()
    {
        let (t, b, v) = axis(y, img.height() as usize);
        let top = &src[t * stride..(t + 1) * stride];
        let bottom = &src[b * stride..(b + 1) * stride];
        for (pixel, &(l, r, u)) in row.iter_mut().zip(&columns) {
            let (a, b, c, d) = ((1. - u) * (1. - v), u * (1. - v), (1. - u) * v, u * v);
            let white = 1. - (a + b + c + d);
            let (tl, tr, bl, br) = (top[l], top[r], bottom[l], bottom[r]);
            let norm = |x: u8| x as f32 * (1. / 255.);
            pixel[3] = 255; // This fast path is restricted to opaque sources.
            for i in 0..3 {
                let value = a * norm(tl[i]) + b * norm(tr[i]) + c * norm(bl[i]) + d * norm(br[i]);
                // At 2^23, adjacent f32 values are exactly one apart. Adding
                // that bias rounds [0,255] to nearest-even in the low byte,
                // avoiding a scalar round() library call per channel.
                pixel[i] = ((value + white) * 255. + 8_388_608.).to_bits() as u8;
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
thread_local! {
    static FONT:Option<FontVec>={
        let win=PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(||"C:/Windows".into())).join("Fonts");
        [win.join("msyh.ttc"),win.join("simhei.ttf"),win.join("segoeui.ttf"),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc".into(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into()]
        .iter().find_map(|p|FontVec::try_from_vec(fs::read(p).ok()?).ok())
    };
}
#[cfg(target_os = "macos")]
pub fn width(s: &str, size: f32) -> f32 {
    crate::mac::text(s, size, 0, None, 0., 0.)
}
#[cfg(not(target_os = "macos"))]
pub fn width(s: &str, size: f32) -> f32 {
    FONT.with(|font| {
        font.as_ref().map_or(0., |font| {
            let f = font.as_scaled(size * 1.26);
            s.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
        })
    })
}

pub fn sample(img: &RgbaImage, p: P, rgb: bool) -> String {
    let [r, g, b, _] = img
        .get_pixel(
            (p.0 as u32).min(img.width() - 1),
            (p.1 as u32).min(img.height() - 1),
        )
        .0;
    if rgb {
        format!("{r}, {g}, {b}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}
pub fn loupe(c: &mut Canvas, img: &RgbaImage, m: Map, mouse: P, rgb: bool, dpi: f32) {
    let p = m.inv(mouse);
    let R(_, _, w, h) = c.bounds();
    let k = (11. * dpi).min(w / 13.).min(h / 12.).floor().max(1.);
    let x = if mouse.0 + 15. * k > w {
        (mouse.0 - 14. * k).max(0.)
    } else {
        mouse.0 + 2. * k
    };
    let y = if mouse.1 + 14. * k > h {
        (mouse.1 - 13. * k).max(0.)
    } else {
        mouse.1 + 2. * k
    };
    c.round(R(x, y, k * 12., k * 11.), k * 0.6, INK, 250);
    for j in 0..7 {
        for i in 0..11 {
            let r = R(x + (i as f32 + 0.5) * k, y + (j as f32 + 0.5) * k, k, k);
            if let Some(px) =
                img.get_pixel_checked((p.0 as i32 + i - 5) as u32, (p.1 as i32 + j - 3) as u32)
            {
                let [a, b, d, _] = px.0;
                c.fill(r, u32::from_be_bytes([0, a, b, d]), 255);
            }
            if j == 3 && i == 5 {
                c.frame(r.pad(-1.), WHITE, 2., false);
                c.frame(r, INK, 1., false)
            }
        }
    }
    c.label(
        R(x, y + 7.5 * k, 12. * k, 3.5 * k),
        &sample(img, p, rgb),
        1.25 * k,
        WHITE,
    );
}
pub fn color(s: &str) -> Option<u32> {
    if let Some(v) = s.strip_prefix('#') {
        if !v.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match v.len() {
            6 => u32::from_str_radix(v, 16).ok(),
            3 => u32::from_str_radix(&v.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
            _ => None,
        };
    }
    let v = s
        .strip_prefix("rgb(")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(s);
    let [r, g, b]: [u8; 3] = v
        .split(',')
        .map(|s| s.trim().parse().ok())
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()?;
    Some(u32::from_be_bytes([0, r, g, b]))
}
pub fn card(text: &str) -> Result<(Photo, Vec<rongpin_ocr::Line>)> {
    let mut lines = vec![];
    let mut add = |text: String, x: u32, y: u32, size: f32| {
        let mut edges = vec![x as f32];
        for cluster in text.graphemes(true) {
            // Selection offsets are Unicode scalars, but a joined emoji is one glyph.
            let start = *edges.last().unwrap();
            let end = start + width(cluster, size);
            edges.extend(std::iter::repeat_n(end, cluster.chars().count()));
        }
        let w = (*edges.last().unwrap() - x as f32).ceil() as _;
        lines.push(rongpin_ocr::Line {
            text,
            x,
            y,
            w,
            h: size as u32,
            edges,
        })
    };
    let mut c = if let Some(v) = color(text.trim()) {
        let mut c = Canvas::new(320, 195)?;
        c.fill(c.bounds(), WHITE, 255);
        c.fill(R(0., 0., 320., 110.), v, 255);
        let [r, g, b] = rgb(v);
        add(format!("#{v:06X}"), 18, 123, 24.);
        add(format!("RGB   {r}, {g}, {b}"), 18, 158, 18.);
        c
    } else {
        let mut y = 20;
        for raw in text.lines() {
            let mut line = String::new();
            let mut len = 0.;
            for ch in raw.replace('\t', "    ").graphemes(true) {
                let d = width(ch, 20.);
                if len + d > 740. {
                    add(std::mem::take(&mut line), 20, y, 20.);
                    y += 31;
                    len = 0.;
                }
                line.push_str(ch);
                len += d;
            }
            if !line.is_empty() {
                add(line, 20, y, 20.)
            }
            y += 31;
        }
        ensure!(y < 20000, "便签太长，请分段复制");
        let mut c = Canvas::new(
            lines.iter().map(|l| l.w).max().unwrap_or(0).max(160) + 40,
            y + 12,
        )?;
        c.fill(c.bounds(), 0xfff8dc, 255);
        c.fill(R(0., 0., 5., c.bounds().3), HOT, 255);
        c
    };
    for l in &lines {
        c.text(
            P(l.x as f32, l.y as f32 + l.h as f32 / 2.),
            &l.text,
            l.h as f32,
            INK,
        )
    }
    Ok((Arc::new(c.into_image()), lines))
}
#[test]
fn pin_scaling_matches_rasterizer() {
    for (w, h) in [(73, 51), (1, 19), (301, 177), (160, 96), (1920, 1080)] {
        let mut img = RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x * 71 + y) as u8, (y * 19 + x) as u8, (x * y) as u8, 255])
        });
        let scales: &[f32] = if w == 1920 {
            &[0.8, 0.88]
        } else {
            &[0.25, 0.8, 0.88, 1., 1.1, 2., 2.75, 4.]
        };
        for &scale in scales {
            if scale == 4. {
                img.get_pixel_mut(0, 0).0[3] = 128;
            }
            let dw = (w as f32 * scale).max(1.) as u32;
            let dh = (h as f32 * scale).max(1.) as u32;
            let m = Map::fit(dw as f32, dh as f32, &img, f32::MAX);
            let mut fast = Canvas::new(dw, dh).unwrap();
            let mut reference = Canvas::new(dw, dh).unwrap();
            fast.pin_image(&img, m, is_opaque(&img));
            reference.fill(reference.bounds(), WHITE, 255);
            reference.image(&img, m, false);
            if let Some(i) = fast
                .0
                .data()
                .iter()
                .zip(reference.0.data())
                .position(|(a, b)| a != b)
            {
                panic!(
                    "{w}x{h} at {scale}, byte {i}: {} vs {}",
                    fast.0.data()[i],
                    reference.0.data()[i]
                );
            }
        }
    }
}
#[test]
fn integral_shade_matches_rasterizer() {
    let mut src = Canvas::new(513, 19).unwrap();
    for (i, p) in src.0.data_mut().chunks_exact_mut(4).enumerate() {
        let v = i as u8;
        p.copy_from_slice(&[v, v / 2, v / 3, if i % 2 == 0 { 255 } else { v }]);
    }
    for r in [
        R(0., 0., 0., 0.),
        R(0., 0., 513., 19.),
        R(9., 3., 207., 8.),
        R(0., 1., 513., 18.),
        R(500., 5., 13., 0.),
    ] {
        let mut fast = Canvas(src.0.clone());
        let mut reference = Canvas(src.0.clone());
        fast.shade(r);
        reference.shade_rects(r);
        assert_eq!(fast.0, reference.0, "{r:?}");
    }
}
#[test]
fn custom_colors() {
    assert_eq!(color("#fb2"), Some(0xffbb22));
    assert_eq!(color("rgb(255, 187, 34)"), Some(0xffbb22));
    assert_eq!(color("256, 0, 0"), None);
    assert_eq!(color("#00000001"), None);
    let (img, lines) = card("#0ab").unwrap();
    assert_eq!(img.get_pixel(10, 10).0, [0, 170, 187, 255]);
    assert_eq!(lines[0].text, "#00AABB");
}
#[test]
fn map_round_trip() {
    let img = RgbaImage::new(39, 10);
    let m = Map::fit(120., 64., &img, 4.);
    let p = P(27., 6.);
    assert!(m.inv(m.p(p)).dist(p) < 0.001);
    let q = m.inv(P(0., 0.));
    assert!(q.1 < 0.);
}

#[test]
fn pin_frame_restores_old_overlays_and_transparency() {
    let img = RgbaImage::from_fn(320, 240, |x, y| {
        image::Rgba([x as u8, 100, y as u8, (x + y) as u8])
    });
    let mut cache = PinFrame::default();
    for (w, h) in [(320, 240), (160, 120)] {
        let m = Map::fit(w as _, h as _, &img, f32::MAX);
        let mut reference = Canvas::new(w, h).unwrap();
        reference.fill(reference.bounds(), WHITE, 255);
        reference.image(&img, m, false);
        reference.frame(reference.bounds().pad(-0.5), 0x8992a1, 1., false);
        let c = cache.prepare(&img, m, false, (w, h), (14, 60)).unwrap();
        assert_eq!(c.0, reference.0);
        c.fill(R(0., 15., 108., 40.), BLUE, 92);
        let c = cache.prepare(&img, m, false, (w, h), (0, 0)).unwrap();
        assert_eq!(c.0, reference.0);
    }
}
