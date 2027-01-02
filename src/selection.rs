use crate::capture::Area;
use crate::render::*;
use rongpin_ocr::Line;
type Char = (usize, usize);
#[derive(Default)]
pub struct Selection {
    pub lines: Vec<Line>,
    pub range: Option<(Char, Char)>,
}
impl Selection {
    pub fn hit(&self, p: P, tol: f32) -> Option<Char> {
        let mut best = f32::INFINITY;
        let mut hit = None;
        for (i, l) in self.lines.iter().enumerate() {
            let r = R(l.x as _, l.y as _, l.w as _, l.h as _);
            let q = r.clamp(p);
            let (dx, dy) = ((p.0 - q.0).abs(), (p.1 - q.1).abs());
            let d = dy * 4. + dx + (r.center().1 - p.1).abs() * 0.08;
            if d < best && dx.max(dy) <= tol && l.edges.len() >= 2 {
                best = d;
                hit = Some((
                    i,
                    l.edges
                        .partition_point(|&x| x <= p.0)
                        .saturating_sub(1)
                        .min(l.edges.len() - 2),
                ));
            }
        }
        hit
    }
    pub fn all(&mut self) {
        if let Some(l) = self.lines.last() {
            self.range = Some(((0, 0), (self.lines.len() - 1, l.edges.len() - 2)))
        }
    }
    pub fn start(&mut self, at: Char, shift: bool, double: bool) {
        self.range = Some(if double {
            ((at.0, 0), (at.0, self.lines[at.0].edges.len() - 2))
        } else if shift {
            (self.range.map_or(at, |r| r.0), at)
        } else {
            (at, at)
        })
    }
    pub fn extend(&mut self, p: P) {
        if let (Some(q), Some((_, end))) = (self.hit(p, f32::INFINITY), self.range.as_mut()) {
            *end = q;
        }
    }
    fn ranges(&self, mut f: impl FnMut(&Line, usize, usize)) {
        if let Some((a, b)) = self.range {
            let (a, b) = (a.min(b), a.max(b));
            for i in a.0..=b.0 {
                let l = &self.lines[i];
                f(
                    l,
                    if i == a.0 { a.1 } else { 0 },
                    if i == b.0 { b.1 + 1 } else { l.edges.len() - 1 },
                )
            }
        }
    }
    pub fn text(&self) -> String {
        let mut parts = vec![];
        self.ranges(|l, a, mut b| {
            while b + 1 < l.edges.len() && l.edges[b] == l.edges[b + 1] {
                b += 1;
            }
            parts.push(l.text.chars().skip(a).take(b - a).collect::<String>())
        });
        parts.join("\n")
    }
    pub fn dirty_rows(&self, m: Map) -> (u32, u32) {
        let mut rows = (u32::MAX, 0u32);
        self.ranges(|line, _, _| {
            rows.0 = rows.0.min((m.1 + line.y as f32 * m.2 - 2.) as u32);
            rows.1 = rows
                .1
                .max((m.1 + (line.y + line.h) as f32 * m.2 + 2.) as u32);
        });
        rows
    }
    pub fn draw(&self, c: &mut Canvas, m: Map) {
        self.ranges(|l, a, b| {
            c.fill(
                m.r(R(l.edges[a], l.y as _, l.edges[b] - l.edges[a], l.h as _)),
                BLUE,
                92,
            )
        });
    }
}
#[test]
fn reverse_and_extend() {
    let (_, lines) = card("Hello你好\nworld").unwrap();
    let mut s = Selection { lines, range: None };
    s.start((1, 1), false, false);
    s.extend(P(s.lines[0].edges[5] + 1., 21.));
    assert_eq!(s.text(), "你好\nwo");
    s.start((1, 4), true, false);
    assert_eq!(s.text(), "orld");
    s.start((0, 4), false, true);
    assert_eq!(s.text(), "Hello你好");
    assert!(s.hit(P(0., 0.), 1.).is_none());
}

// A cut through a line changes its text. Re-run detection in that case.
pub fn cropped(lines: &[Line], area: Area) -> Option<Vec<Line>> {
    let (x, y) = (u32::try_from(area.x).ok()?, u32::try_from(area.y).ok()?);
    let mut out = Vec::new();
    for line in lines {
        let (right, bottom) = (line.x + line.w, line.y + line.h);
        if right <= x || bottom <= y || line.x >= x + area.w || line.y >= y + area.h {
            continue;
        }
        if line.x < x || line.y < y || right > x + area.w || bottom > y + area.h {
            return None;
        }
        let mut line = line.clone();
        line.x -= x;
        line.y -= y;
        for e in &mut line.edges {
            *e -= x as f32;
        }
        out.push(line);
    }
    (!out.is_empty()).then_some(out)
}
#[test]
fn crop_reuses_only_whole_lines() {
    let lines = [Line {
        text: "ok".into(),
        x: 10,
        y: 12,
        w: 30,
        h: 10,
        edges: vec![10., 25., 40.],
    }];
    let r = Area {
        x: 5,
        y: 7,
        w: 40,
        h: 20,
    };
    let adjusted = cropped(&lines, r).unwrap();
    assert_eq!((adjusted[0].x, adjusted[0].y), (5, 5));
    assert_eq!(adjusted[0].edges, [5., 20., 35.]);
    assert!(cropped(&lines, Area { w: 24, ..r }).is_none());
}
