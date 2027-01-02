use crate::{editor::Editor, render::*};
pub const COLORS: [u32; 7] = [0xf44732, 0xffb31a, 0x19b579, 0x2984ff, 0xaa54ec, INK, WHITE];
pub struct Button(pub R, pub &'static str, pub &'static str, pub Option<u32>);
pub struct Bar {
    panels: Vec<R>,
    buttons: Vec<Button>,
    dpi: f32,
}
impl Bar {
    pub fn new(e: &Editor, r: R, screen: R) -> Self {
        let shortcut = |standard, mac| {
            if cfg!(target_os = "macos") {
                mac
            } else {
                standard
            }
        };
        let mut items = vec![
            ("move", "移动选区"),
            ("box", "矩形"),
            ("ellipse", "椭圆"),
            ("arrow", "箭头"),
            ("pen", "画笔"),
            ("mosaic", "马赛克"),
            ("text", "文字"),
        ];
        if e.more {
            items.extend([
                ("line", "直线"),
                ("highlighter", "荧光笔"),
                ("blur", "模糊"),
                ("number", "自动编号"),
                ("eraser", "橡皮擦"),
            ])
        }
        items.extend([
            ("more", "更多工具"),
            ("undo", shortcut("撤销  Ctrl+Z", "撤销  Cmd+Z")),
            ("redo", shortcut("重做  Ctrl+Y", "重做  Cmd+Shift+Z")),
            ("ocr", "贴图取字  O"),
        ]);
        if !e.file && e.marks.list.is_empty() && e.draft.is_none() {
            items.extend([("scrollMode", "滚动长截图"), ("video", "区域录制")])
        }
        items.extend([
            ("save", shortcut("保存  Ctrl+S", "保存  Cmd+S")),
            ("pin", shortcut("贴图  Ctrl+T", "贴图  Cmd+T")),
            ("close", "取消  Esc"),
            ("copy", shortcut("复制  Enter", "复制  Cmd+C")),
        ]);
        if e.mode == "scroll" {
            items = vec![("back", "返回"), ("scroll", "开始滚动拼接")]
        }
        if e.mode == "record" {
            items = vec![("back", "返回"), ("gif", "录制 GIF"), ("mp4", "录制 MP4")]
        }
        let size = |id: &str| match id {
            "copy" | "back" => 63.,
            "gif" | "mp4" => 100.,
            "scroll" => 142.,
            _ => 35.,
        };
        let w = items.iter().map(|(id, _)| size(id)).sum::<f32>() + 12.;
        let opts = e.tool != "move" && !matches!(&*e.mode, "scroll" | "record");
        let d = e.dpi.min((screen.2 - 16.) / w.max(365.)).max(0.3);
        let h = (if opts { 94. } else { 47. }) * d;
        let x = (r.right() - w * d).clamp(8., (screen.2 - w * d - 8.).max(8.));
        let y = if r.bottom() + h + 12. * d < screen.3 {
            r.bottom() + 9. * d
        } else if r.1 > h + 12. * d {
            r.1 - h - 9. * d
        } else {
            (r.bottom().min(screen.3) - h - 10. * d).max(4.)
        };
        let mut panels = vec![R(x, y, w * d, 46. * d)];
        let mut buttons = vec![];
        let mut cx = x + 6. * d;
        for (id, label) in items {
            let w = size(id) * d;
            buttons.push(Button(R(cx, y + 6. * d, w, 34. * d), id, label, None));
            cx += w;
        }
        if opts {
            let x = (x + w * d - 348. * d).max(4.);
            let y = y + 50. * d;
            panels.push(R(x, y, 348. * d, 43. * d));
            for (i, col) in COLORS.into_iter().enumerate() {
                buttons.push(Button(
                    R(x + (6. + i as f32 * 28.) * d, y + 6. * d, 28. * d, 31. * d),
                    "color",
                    "颜色",
                    Some(col),
                ));
            }
            for (i, (id, label)) in [
                ("sample", "从图中取色"),
                ("smaller", "减小"),
                ("size", "滚轮调整大小"),
                ("larger", "增大"),
            ]
            .into_iter()
            .enumerate()
            {
                let (xx, ww) = [(202., 32.), (234., 30.), (264., 45.), (309., 32.)][i];
                buttons.push(Button(
                    R(x + xx * d, y + 6. * d, ww * d, 31. * d),
                    id,
                    label,
                    None,
                ))
            }
        }
        Self {
            panels,
            buttons,
            dpi: d,
        }
    }
    pub fn hit(&self, p: P) -> Option<&Button> {
        self.buttons.iter().find(|b| b.0.has(p))
    }
    pub fn has(&self, p: P) -> bool {
        self.panels.iter().any(|r| r.has(p))
    }
    pub fn draw(&self, c: &mut Canvas, e: &Editor, p: P) {
        let d = self.dpi;
        for &r in &self.panels {
            for k in [5., 3., 1.] {
                c.round(r.pad(k * d), 11. * d, INK, 23)
            }
            c.round(r, 9. * d, WHITE, 255)
        }
        for &Button(r, id, label, color) in &self.buttons {
            let active = e.tool == id || id == "more" && e.more || id == "sample" && e.sampling;
            let primary = matches!(id, "copy" | "scroll" | "mp4");
            let col = if primary {
                WHITE
            } else if active {
                HOT
            } else {
                INK
            };
            if active || primary || r.has(p) {
                c.round(
                    r.pad(-d),
                    6. * d,
                    if primary {
                        if r.has(p) {
                            0xd84919
                        } else {
                            HOT
                        }
                    } else if active {
                        0xffede5
                    } else {
                        0xedf1f6
                    },
                    255,
                )
            }
            let center = r.center();
            if let Some(color) = color {
                let a = R(center.0 - 8. * d, center.1 - 8. * d, 16. * d, 16. * d);
                c.round(a, 8. * d, color, 255);
                c.frame(a, 0xd6dbe4, d, true);
                if e.color == color {
                    c.frame(a.pad(2.5 * d), INK, 1.4 * d, true)
                }
                continue;
            }
            let txt = match id {
                "copy" => "复制",
                "back" | "gif" | "mp4" | "scroll" => label,
                "size" => &format!("{} px", e.size()),
                "larger" => "+",
                "smaller" => "−",
                "ocr" => "取字",

                "number" => "①",
                "text" => "T",
                "more" => "•••",
                _ => "",
            };
            if !txt.is_empty() {
                let sz = match id {
                    "text" | "number" | "larger" | "smaller" => 19.,
                    "size" | "more" => 11.,
                    "ocr" => 12.,
                    _ => 14.,
                };
                c.label(r, txt, sz * d, col);
                continue;
            }
            let pt = |x: f32, y: f32| center.add(x * d, y * d);
            let rect = |x: f32, y: f32, w: f32, h: f32| {
                R(center.0 + x * d, center.1 + y * d, w * d, h * d)
            };
            let path = |c: &mut Canvas, pts: &[(i8, i8)]| {
                c.path(
                    &pts.iter()
                        .map(|&(x, y)| pt(x as _, y as _))
                        .collect::<Vec<_>>(),
                    col,
                    255,
                    1.7 * d,
                )
            };
            match id {
                "box" | "ellipse" => {
                    c.frame(rect(-8., -7., 16., 14.), col, 1.7 * d, id == "ellipse")
                }
                "arrow" => path(c, &[(-8, 7), (7, -7), (0, -7), (7, -7), (7, 0)]),
                "line" => path(c, &[(-7, 7), (7, -7)]),
                "move" => path(c, &[(-7, -9), (8, 0), (1, 1), (-3, 8), (-7, -9)]),
                "blur" => {
                    for i in 0..5 {
                        for j in 0..5 {
                            let x = i as f32 - 2.;
                            let y = j as f32 - 2.;
                            let n = (1.8 - 0.18 * (x * x + y * y)).max(0.3);
                            c.round(
                                rect(3.8 * x - n, 3.8 * y - n, n * 2., n * 2.),
                                n * d,
                                col,
                                255,
                            );
                        }
                    }
                }
                "mosaic" => {
                    for i in 0..3 {
                        for j in 0..3 {
                            c.fill(
                                rect(-8. + i as f32 * 5.5, -8. + j as f32 * 5.5, 5., 5.),
                                col,
                                if (i + j) % 2 == 0 { 255 } else { 95 },
                            )
                        }
                    }
                }
                "pen" | "highlighter" | "sample" => {
                    path(c, &[(-8, 8), (-7, 3), (4, -8), (8, -4), (-3, 7), (-8, 8)]);
                    path(c, &[(2, -6), (6, -2)]);
                    if id == "highlighter" {
                        c.fill(rect(-9., 8., 18., 2.), 0xf6bb26, 255)
                    }
                    if id == "sample" {
                        c.fill(rect(-7., 3., 5., 5.), e.color, 255)
                    }
                }
                "eraser" => path(
                    c,
                    &[
                        (-3, 7),
                        (-9, 1),
                        (1, -9),
                        (8, -2),
                        (-1, 7),
                        (9, 7),
                        (-3, 7),
                        (-9, 1),
                        (-5, -3),
                        (2, 4),
                    ],
                ),
                "undo" | "redo" => {
                    let s = if id == "undo" { 1 } else { -1 };
                    path(
                        c,
                        &[
                            (8 * s, 6),
                            (8 * s, 1),
                            (6 * s, -2),
                            (3 * s, -3),
                            (-8 * s, -3),
                            (-3 * s, -8),
                            (-8 * s, -3),
                            (-3 * s, 2),
                        ],
                    )
                }
                "scrollMode" => {
                    c.frame(rect(-6., -9., 12., 18.), col, 1.6 * d, false);
                    path(c, &[(0, -5), (0, 5), (-3, 2), (0, 5), (3, 2)])
                }
                "video" => {
                    c.frame(rect(-9., -6., 12., 12.), col, 1.6 * d, false);
                    path(c, &[(3, -2), (9, -6), (9, 6), (3, 2)])
                }
                "pin" => {
                    path(
                        c,
                        &[
                            (1, -9),
                            (9, -1),
                            (7, -3),
                            (2, 2),
                            (2, 6),
                            (-6, -2),
                            (-2, -2),
                            (3, -7),
                        ],
                    );
                    path(c, &[(-2, 2), (-8, 8)])
                }
                "save" => {
                    path(c, &[(0, -9), (0, 3), (-5, -2), (0, 3), (5, -2)]);
                    path(c, &[(-8, 2), (-8, 8), (8, 8), (8, 2)])
                }
                "close" => {
                    path(c, &[(-6, -6), (6, 6)]);
                    path(c, &[(-6, 6), (6, -6)])
                }
                _ => {}
            }
        }
        if let Some(b) = self.hit(p) {
            let y = if self.panels[0].1 > 35. * d {
                self.panels[0].1 - 34. * d
            } else {
                self.panels.last().unwrap().bottom() + 3. * d
            };
            c.badge(P(b.0.center().0, y), b.2, 13. * d)
        }
    }
}
