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
