use super::Area;
use anyhow::{ensure, Context, Result};
use image::RgbaImage;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_foundation::NSRect;
use screenshots::Screen;

// Keep the display fixed from the start of selection through pinning or
// recording. AppKit frames are in points, editor coordinates in local pixels.
#[derive(Clone, Copy)]
pub struct Desktop {
    pub bounds: Area,
    pub frame: NSRect,
    pub scale: f64,
    source: Screen,
}

impl Desktop {
    pub fn current() -> Result<Self> {
        let mtm = MainThreadMarker::new().context("需要在主线程选择屏幕")?;
        let screens = NSScreen::screens(mtm);
        let primary = screens.firstObject().context("未找到显示器")?;
        let mouse = NSEvent::mouseLocation();
        let selected = (0..screens.count())
            .map(|i| screens.objectAtIndex(i))
            .find(|s| {
                let f = s.frame();
                mouse.x >= f.origin.x
                    && mouse.x < f.origin.x + f.size.width
                    && mouse.y > f.origin.y
                    && mouse.y <= f.origin.y + f.size.height
            })
            .unwrap_or_else(|| primary.clone());
        let frame = selected.frame();
        let scale = selected.backingScaleFactor();
        // Quartz uses the top-left of the primary display as its origin.
        let source = Screen::from_point(
            (frame.origin.x + frame.size.width / 2.).floor() as i32,
            (primary.frame().size.height - frame.origin.y - frame.size.height / 2.).floor() as i32,
        )?;
        Ok(Self {
            bounds: pixel_bounds(frame, scale),
            frame,
            scale,
            source,
        })
    }

    pub fn cursor(self) -> (f32, f32) {
        let mouse = NSEvent::mouseLocation();
        (
            ((mouse.x - self.frame.origin.x) * self.scale) as f32,
            ((self.frame.origin.y + self.frame.size.height - mouse.y) * self.scale) as f32,
        )
    }

    pub fn window_frame(self, area: Area) -> NSRect {
        window_frame(self.frame, self.scale, area)
    }

    pub fn grab(self, area: Area) -> Result<RgbaImage> {
        ensure!(
            area.w > 0
                && area.h > 0
                && area.w as u64 * area.h as u64 <= 100_000_000
                && area.x >= 0
                && area.y >= 0
                && area.x as u64 + area.w as u64 <= self.bounds.w as u64
                && area.y as u64 + area.h as u64 <= self.bounds.h as u64,
            "选区超出当前屏幕"
        );
        // capture_area takes whole points. Enclose the selection, then trim
        // sub-point edges in pixels, including odd-sized Retina recordings.
        let (x, w, dx) = enclosing_points(area.x as u32, area.w, self.scale);
        let (y, h, dy) = enclosing_points(area.y as u32, area.h, self.scale);
        let shot = self
            .source
            .capture_area(x as i32, y as i32, w, h)
            .context("无法读取屏幕，请检查录屏权限")?;
        let img = RgbaImage::from_raw(shot.width(), shot.height(), shot.into_raw())
            .context("无法读取图像")?;
        ensure!(
            img.dimensions()
                == (
                    (w as f64 * self.scale).round() as u32,
                    (h as f64 * self.scale).round() as u32
                )
                && dx + area.w <= img.width()
                && dy + area.h <= img.height(),
            "屏幕分辨率或缩放已变化，请重新截图"
        );
        if img.dimensions() == (area.w, area.h) {
            Ok(img)
        } else {
            Ok(image::imageops::crop_imm(&img, dx, dy, area.w, area.h).to_image())
        }
    }
}

fn pixel_bounds(frame: NSRect, scale: f64) -> Area {
    Area {
        x: 0,
        y: 0,
        w: (frame.size.width * scale).round() as u32,
        h: (frame.size.height * scale).round() as u32,
    }
}

fn window_frame(mut f: NSRect, scale: f64, area: Area) -> NSRect {
    f.origin.x += area.x as f64 / scale;
    f.origin.y += f.size.height - (area.y as f64 + area.h as f64) / scale;
    f.size.width = area.w as f64 / scale;
    f.size.height = area.h as f64 / scale;
    f
}

fn enclosing_points(start: u32, length: u32, scale: f64) -> (u32, u32, u32) {
    let left = (start as f64 / scale).floor() as u32;
    let right = ((start + length) as f64 / scale).ceil() as u32;
    (
        left,
        right - left,
        start - (left as f64 * scale).round() as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_screen_and_pin_positions() {
        use objc2_foundation::{NSPoint, NSSize};
        let frame = NSRect::new(NSPoint::new(-1440., 320.), NSSize::new(1440., 900.));
        for scale in [1., 2.] {
            let bounds = pixel_bounds(frame, scale);
            assert_eq!(window_frame(frame, scale, bounds), frame);
        }
        let bounds = pixel_bounds(frame, 2.);
        assert_eq!((bounds.w, bounds.h), (2880, 1800));
        let pin = window_frame(
            frame,
            2.,
            Area {
                x: 2600,
                y: 1660,
                w: 280,
                h: 140,
            },
        );
        assert_eq!(pin.origin, NSPoint::new(-140., 320.));
        assert_eq!(pin.size, NSSize::new(140., 70.));
    }

    #[test]
    fn retina_edges() {
        assert_eq!(enclosing_points(0, 2880, 2.), (0, 1440, 0));
        assert_eq!(enclosing_points(1, 2879, 2.), (0, 1440, 1));
        assert_eq!(enclosing_points(11, 80, 2.), (5, 41, 1));
        assert_eq!(enclosing_points(11, 80, 1.), (11, 80, 0));
    }
}
