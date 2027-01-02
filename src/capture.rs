#[cfg(windows)]
use anyhow::bail;
use anyhow::{ensure, Result};
use image::RgbaImage;
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::{Dwm::*, Gdi::*},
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
    let Area { x, y, w, h } = area;
    ensure!(
        w > 0 && h > 0 && w as u64 * h as u64 <= 100_000_000,
        "选区尺寸超出范围"
    );
    let mut img = RgbaImage::new(w, h);
    unsafe {
        let screen = GetDC(None);
        ensure!(!screen.is_invalid(), "无法访问桌面");
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
        if mem.is_invalid() || bmp.is_invalid() {
            let _ = DeleteDC(mem);
            let _ = DeleteObject(bmp.into());
            ReleaseDC(None, screen);
            bail!("无法创建截图缓冲区");
        }
        let old = SelectObject(mem, bmp.into());
        let result = BitBlt(
            mem,
            0,
            0,
            w as i32,
            h as i32,
            Some(screen),
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        );
        SelectObject(mem, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            h,
            Some(img.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result?;
        ensure!(lines == h as i32, "屏幕图像读取不完整");
    }
    for px in img.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    Ok(img)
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
