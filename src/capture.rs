use anyhow::{ensure, Result};
use image::RgbaImage;
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Dwm::*,
    UI::WindowsAndMessaging::*,
};

#[derive(Copy, Clone, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Desktop;

#[cfg(not(target_os = "macos"))]
#[derive(Clone, Copy)]
pub struct Desktop {
    pub bounds: Area,
}

#[cfg(not(target_os = "macos"))]
impl Desktop {
    pub fn current() -> Result<Self> {
        Ok(Self {
            bounds: desktop_bounds(),
        })
    }

    pub fn at_cursor(win: &tao::window::Window) -> Result<Self> {
        use anyhow::Context;
        let pos = win.cursor_position().ok();
        let monitor = win
            .available_monitors()
            .find(|m| {
                let p = m.position();
                let size = m.size();
                pos.is_some_and(|cursor| {
                    contains(
                        Area {
                            x: p.x,
                            y: p.y,
                            w: size.width,
                            h: size.height,
                        },
                        cursor.x,
                        cursor.y,
                    )
                })
            })
            .or_else(|| win.primary_monitor())
            .context("未找到显示器")?;
        let p = monitor.position();
        let size = monitor.size();
        Ok(Self {
            bounds: Area {
                x: p.x,
                y: p.y,
                w: size.width,
                h: size.height,
            },
        })
    }

    pub fn grab(self, area: Area) -> Result<RgbaImage> {
        grab(area)
    }
}

#[cfg(windows)]
fn desktop_bounds() -> Area {
    unsafe {
        Area {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN) as u32,
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN) as u32,
        }
    }
}

// EnumWindows returns frontmost windows first. Use DWM bounds to omit invisible resize borders.
#[cfg(windows)]
pub fn windows_on_screen() -> Vec<Area> {
    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> windows::core::BOOL {
        if IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            let mut cloaked = 0u32;
            let _ =
                DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
            let mut r = RECT::default();
            if cloaked == 0
                && DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&mut r as *mut RECT).cast(),
                    std::mem::size_of::<RECT>() as u32,
                )
                .is_ok()
                && r.right - r.left > 40
                && r.bottom - r.top > 25
            {
                let v = &mut *(param.0 as *mut Vec<Area>);
                v.push(Area {
                    x: r.left,
                    y: r.top,
                    w: (r.right - r.left) as u32,
                    h: (r.bottom - r.top) as u32,
                });
            }
        }
        true.into()
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

#[cfg(windows)]
fn grab(area: Area) -> Result<RgbaImage> {
    use crate::platform::Bitmap;
    use std::cell::RefCell;
    use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
    ensure!(
        area.w > 0 && area.h > 0 && area.w as u64 * area.h as u64 <= 100_000_000,
        "选区尺寸超出范围"
    );
    // Each recording worker owns its DIB and DC. A one-shot worker exits
    // immediately after capture, releasing the bitmap as well.
    thread_local! {static BUFFER: RefCell<Option<Bitmap>>=const {RefCell::new(None)};}
    BUFFER.with_borrow_mut(|slot| {
        let size = (area.w as i32, area.h as i32);
        if slot.as_ref().map(Bitmap::size) != Some(size) {
            *slot = Some(Bitmap::new(size.0, size.1)?);
        }
        let bitmap = slot.as_mut().unwrap();
        let screen = unsafe { GetDC(None) };
        ensure!(!screen.is_invalid(), "无法访问桌面");
        let copied = bitmap.capture_from(screen, area.x, area.y);
        unsafe { ReleaseDC(None, screen) };
        copied?;
        bitmap.rgba()
    })
}

#[cfg(target_os = "linux")]
fn desktop_bounds() -> Area {
    let monitors = screenshots::Screen::all().unwrap_or_default();
    let (mut x, mut y, mut r, mut b) = (0, 0, 0, 0);
    for monitor in monitors {
        let d = monitor.display_info;
        x = x.min(d.x);
        y = y.min(d.y);
        r = r.max(d.x + d.width as i32);
        b = b.max(d.y + d.height as i32);
    }
    Area {
        x,
        y,
        w: (r - x) as u32,
        h: (b - y) as u32,
    }
}
#[cfg(not(windows))]
pub fn windows_on_screen() -> Vec<Area> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn grab(area: Area) -> Result<RgbaImage> {
    ensure!(
        area.w > 0 && area.h > 0 && area.w as u64 * area.h as u64 <= 100_000_000,
        "无法读取桌面，请检查录屏权限"
    );
    let mut output = RgbaImage::new(area.w, area.h);
    for screen in screenshots::Screen::all()? {
        let d = screen.display_info;
        let x = area.x.max(d.x);
        let y = area.y.max(d.y);
        let w = (area.x + area.w as i32).min(d.x + d.width as i32) - x;
        let h = (area.y + area.h as i32).min(d.y + d.height as i32) - y;
        if w <= 0 || h <= 0 {
            continue;
        }
        let part = screen.capture_area(x - d.x, y - d.y, w as u32, h as u32)?;
        let buf = RgbaImage::from_raw(part.width(), part.height(), part.into_raw())
            .ok_or_else(|| anyhow::anyhow!("无法读取图像"))?;
        let buf = if buf.dimensions() != (w as u32, h as u32) {
            image::imageops::resize(
                &buf,
                w as u32,
                h as u32,
                image::imageops::FilterType::Triangle,
            )
        } else {
            buf
        };
        image::imageops::replace(&mut output, &buf, (x - area.x) as i64, (y - area.y) as i64);
    }
    Ok(output)
}

#[cfg(any(not(target_os = "macos"), test))]
fn contains(a: Area, x: f64, y: f64) -> bool {
    x >= a.x as f64 && y >= a.y as f64 && x < a.x as f64 + a.w as f64 && y < a.y as f64 + a.h as f64
}

#[test]
fn secondary_monitor_edges() {
    let a = Area {
        x: -2560,
        y: -450,
        w: 2560,
        h: 1440,
    };
    assert!(contains(a, -2560., -450.));
    assert!(contains(a, -0.1, 989.9));
    assert!(!contains(a, 0., 0.));
    assert!(!contains(a, -123., 990.));
}
