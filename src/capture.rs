use anyhow::{bail, ensure, Result};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::{Dwm::*, Gdi::*},
    UI::WindowsAndMessaging::*,
};

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

pub fn desktop() -> Area {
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

pub fn grab(area: Area) -> Result<RgbaImage> {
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
