use super::*;
use render::{Canvas, P};
use std::rc::Rc;
use std::time::Instant;
use tao::{
    event::{ElementState, MouseButton, MouseScrollDelta},
    keyboard::{KeyCode, ModifiersState},
};
use tray_icon::menu::{ContextMenu, Menu};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::*;
pub enum Input {
    Move,
    Down(MouseButton, bool),
    Up(MouseButton),
    Wheel(f32),
    Key(KeyCode, String),
    Text(String),
    Mods,
    Lost,
    Close,
}
#[derive(Default)]
pub struct Pointer {
    pub pos: P,
    pub mods: ModifiersState,
    click: Option<(Instant, P)>,
}
impl Pointer {
    pub fn ctrl(&self) -> bool {
        self.mods.control_key() || self.mods.super_key()
    }
    pub fn alt(&self) -> bool {
        self.mods.alt_key()
    }
    pub fn shift(&self) -> bool {
        self.mods.shift_key()
    }
    pub fn event(&mut self, e: WindowEvent<'_>) -> Option<Input> {
        use WindowEvent::*;
        Some(match e {
            CursorMoved { position, .. } => {
                self.pos = P(position.x as _, position.y as _);
                Input::Move
            }
            MouseInput {
                button,
                state: ElementState::Pressed,
                ..
            } => {
                let double = button == MouseButton::Left
                    && self.click.take().is_some_and(|(t, p)| {
                        t.elapsed() < Duration::from_millis(460) && p.dist(self.pos) < 6.
                    });
                if button != MouseButton::Left {
                    self.click = None
                }
                if !double && button == MouseButton::Left {
                    self.click = Some((Instant::now(), self.pos))
                }
                Input::Down(button, double)
            }
            MouseInput { button, .. } => Input::Up(button),
            MouseWheel { delta, .. } => Input::Wheel(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as _,
                _ => return None,
            }),
            ModifiersChanged(m) => {
                self.mods = m;
                Input::Mods
            }
            KeyboardInput { event, .. } if event.state == ElementState::Pressed => Input::Key(
                event.physical_key,
                event.text.unwrap_or_default().to_owned(),
            ),
            ReceivedImeText(s) => Input::Text(s),
            Focused(false) => {
                self.mods = ModifiersState::default();
                self.click = None;
                Input::Lost
            }
            CloseRequested => Input::Close,
            _ => return None,
        })
    }
}
pub struct View {
    pub win: Rc<Window>,
    pub pointer: Pointer,
    #[cfg(windows)]
    bitmap: Option<Bitmap>,
    #[cfg(not(windows))]
    opacity: u8,
    #[cfg(not(windows))]
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}
impl View {
    pub fn new(target: &Target, pin: bool) -> Result<Self> {
        let img = icon();
        let icon = Icon::from_rgba(img.to_vec(), img.width(), img.height())?;
        let b = WindowBuilder::new()
            .with_title(if pin {
                "RongPin · 贴图"
            } else {
                "RongPin · 捕获"
            })
            .with_visible(false)
            .with_window_icon(Some(icon))
            .with_resizable(false)
            .with_decorations(false)
            .with_always_on_top(true)
            .with_inner_size(PhysicalSize::new(1u32, 1u32));
        #[cfg(windows)]
        let b = b.with_skip_taskbar(true).with_undecorated_shadow(false);
        let win = Rc::new(b.build(target)?);
        #[cfg(windows)]
        set_dwm_flag(&win, DWMWA_TRANSITIONS_FORCEDISABLED, true);
        #[cfg(not(windows))]
        let surface = {
            let context =
                softbuffer::Context::new(win.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
            softbuffer::Surface::new(&context, win.clone()).map_err(|e| anyhow::anyhow!("{e}"))?
        };
        Ok(Self {
            win,
            pointer: Pointer::default(),
            #[cfg(windows)]
            bitmap: None,
            #[cfg(not(windows))]
            opacity: 255,
            #[cfg(not(windows))]
            surface,
        })
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn native_window(&self) -> &objc2_app_kit::NSWindow {
        use tao::platform::macos::WindowExtMacOS;
        // SAFETY: Tao owns this NSWindow for the lifetime of View. All View
        // operations run on AppKit's main thread.
        unsafe { &*self.win.ns_window().cast::<objc2_app_kit::NSWindow>() }
    }

    pub fn cover(&self, desktop: Desktop) {
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{
                NSStatusWindowLevel, NSWindowAnimationBehavior,
                NSWindowCollectionBehavior as Behavior,
            };
            let win = self.native_window();
            win.setAnimationBehavior(NSWindowAnimationBehavior::None);
            win.setHasShadow(false);
            win.setCollectionBehavior(Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary);
            win.setLevel(NSStatusWindowLevel + 1);
        }
        self.place_on(desktop, desktop.bounds);
    }

    pub fn place_on(&self, desktop: Desktop, area: Area) {
        #[cfg(target_os = "macos")]
        // Tao enqueues separate position and size changes using the old screen's
        // scale. Commit one AppKit frame before painting or showing the window.
        self.native_window()
            .setFrame_display(desktop.window_frame(area), false);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = desktop;
            self.place(area);
        }
    }

    pub fn place(&self, a: Area) {
        #[cfg(target_os = "macos")]
        {
            // Notices and clipboard pins are positioned on the primary screen.
            let primary = self.win.primary_monitor().expect("No primary monitor");
            let scale = primary.scale_factor();
            let mut frame = self.native_window().frame();
            frame.origin.x = a.x as f64 / scale;
            frame.origin.y = (primary.size().height as f64 - a.y as f64 - a.h as f64) / scale;
            frame.size.width = a.w as f64 / scale;
            frame.size.height = a.h as f64 / scale;
            self.native_window().setFrame_display(frame, false);
        }
        #[cfg(not(target_os = "macos"))]
        {
            self.win.set_outer_position(PhysicalPosition::new(a.x, a.y));
            self.win.set_inner_size(PhysicalSize::new(a.w, a.h));
        }
    }
    pub fn show(&self, focus: bool) {
        #[cfg(windows)]
        unsafe {
            let hwnd = HWND(self.win.hwnd() as _);
            let _ = ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
            if focus {
                let _ = SetForegroundWindow(hwnd);
            }
        }
        #[cfg(not(windows))]
        self.win.set_visible(true);
        if focus {
            self.win.set_focus()
        }
    }
    pub fn topmost(&self, enable: bool) -> Result<()> {
        // Set only the z-order. Reapplying Tao's creation flags would hide
        // the already presented layered window and drop its backing bitmap.
        #[cfg(windows)]
        unsafe {
            SetWindowPos(
                HWND(self.win.hwnd() as _),
                Some(if enable { HWND_TOPMOST } else { HWND_NOTOPMOST }),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        #[cfg(not(windows))]
        self.win.set_always_on_top(enable);
        Ok(())
    }
    pub fn release_bitmap(&mut self) {
        #[cfg(windows)]
        {
            self.bitmap = None;
        }
    }
    pub fn conceal(&mut self) {
        #[cfg(windows)]
        unsafe {
            let hwnd = HWND(self.win.hwnd() as _);
            let _ = ShowWindow(hwnd, SW_HIDE);
            self.bitmap = None;
            // Release the compositor's retained full-desktop bitmap between captures.
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            SetWindowLongW(hwnd, GWL_EXSTYLE, (style & !WS_EX_LAYERED.0) as i32);
        }
        #[cfg(not(windows))]
        self.win.set_visible(false);
        self.pointer = Pointer::default();
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::{NSFloatingWindowLevel, NSWindowCollectionBehavior};
            let win = self.native_window();
            win.setLevel(NSFloatingWindowLevel);
            win.setCollectionBehavior(NSWindowCollectionBehavior::Default);
            win.setContentSize(objc2_foundation::NSSize::new(1., 1.));
        }
        #[cfg(not(target_os = "macos"))]
        self.win.set_inner_size(PhysicalSize::new(1u32, 1u32));
    }
    pub fn menu(&self, menu: &Menu) {
        #[cfg(windows)]
        unsafe {
            menu.show_context_menu_for_hwnd(self.win.hwnd() as _, None);
        }
        #[cfg(target_os = "macos")]
        unsafe {
            use tao::platform::macos::WindowExtMacOS;
            menu.show_context_menu_for_nsview(self.win.ns_view(), None);
        }
        #[cfg(target_os = "linux")]
        {
            use gtk::prelude::Cast;
            use tao::platform::unix::WindowExtUnix;
            menu.show_context_menu_for_gtk_window(self.win.gtk_window().upcast_ref(), None);
        }
    }
    #[cfg(windows)]
    pub fn paint(&mut self, c: &Canvas, opacity: u8, through: bool) -> Result<()> {
        use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
        let (w, h) = (c.0.width() as i32, c.0.height() as i32);
        let mut bitmap = match self.bitmap.take() {
            Some(b) if b.size == (w, h) => b,
            _ => Bitmap::new(w, h)?,
        };
        bitmap.write(c);
        // Present one complete premultiplied frame, including the very first hidden frame.
        unsafe {
            let hwnd = HWND(self.win.hwnd() as _);
            let old = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let style = (old | WS_EX_LAYERED.0) & !WS_EX_TRANSPARENT.0
                | if through { WS_EX_TRANSPARENT.0 } else { 0 };
            if style != old {
                SetWindowLongW(hwnd, GWL_EXSTYLE, style as _);
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as _,
                BlendFlags: 0,
                SourceConstantAlpha: opacity,
                AlphaFormat: AC_SRC_ALPHA as _,
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                None,
                Some(&SIZE { cx: w, cy: h }),
                Some(bitmap.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
        }
        self.bitmap = Some(bitmap);
        Ok(())
    }
    #[cfg(not(windows))]
    pub fn paint(&mut self, c: &Canvas, opacity: u8, _through: bool) -> Result<()> {
        if self.opacity != opacity {
            let alpha = f64::from(opacity) / 255.;
            #[cfg(target_os = "macos")]
            self.native_window().setAlphaValue(alpha);
            #[cfg(target_os = "linux")]
            {
                use gtk::prelude::WidgetExt;
                use tao::platform::unix::WindowExtUnix;
                self.win.gtk_window().set_opacity(alpha);
            }
            self.opacity = opacity;
        }
        self.surface
            .resize(c.0.width().try_into()?, c.0.height().try_into()?)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut buf = self
            .surface
            .buffer_mut()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        for (out, p) in buf.iter_mut().zip(c.0.data().chunks_exact(4)) {
            *out = u32::from_le_bytes([p[2], p[1], p[0], 0]);
        }
        buf.present().map_err(|e| anyhow::anyhow!("{e}"))
    }
}

#[cfg(windows)]
pub(crate) struct Bitmap {
    size: (i32, i32),
    dc: HDC,
    bmp: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
}

#[cfg(windows)]
impl Bitmap {
    pub(crate) fn new(w: i32, h: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                let _ = DeleteObject(bmp.into());
                anyhow::bail!("无法创建绘图设备")
            }
            let previous = SelectObject(dc, bmp.into());
            if previous.is_invalid() {
                let _ = DeleteDC(dc);
                let _ = DeleteObject(bmp.into());
                anyhow::bail!("无法选入位图")
            }
            Ok(Self {
                size: (w, h),
                dc,
                bmp,
                previous,
                bits: bits.cast(),
            })
        }
    }

    pub(crate) fn size(&self) -> (i32, i32) {
        self.size
    }
    pub(crate) fn capture_from(&mut self, src: HDC, x: i32, y: i32) -> Result<()> {
        unsafe {
            BitBlt(
                self.dc,
                0,
                0,
                self.size.0,
                self.size.1,
                Some(src),
                x,
                y,
                SRCCOPY | CAPTUREBLT,
            )?;
            // GDI may batch writes to the DIB. Flush before CPU access.
            GdiFlush().ok()?;
        }
        Ok(())
    }
    pub(crate) fn rgba(&self) -> Result<image::RgbaImage> {
        let (w, h) = self.size;
        // Only read this top-down DIB after capture_from has flushed GDI.
        let pixels = unsafe { std::slice::from_raw_parts(self.bits, w as usize * h as usize) };
        let mut output = image::RgbaImage::new(w as u32, h as u32);
        for (dst, &pixel) in output
            .as_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(pixels)
        {
            let [b, g, r, _] = pixel.to_le_bytes();
            *dst = [r, g, b, 255];
        }
        Ok(output)
    }

    fn write(&mut self, c: &Canvas) {
        let (w, h) = self.size;
        // A top-down 32-bit DIB has exactly w pixels per row. Only the UI
        // thread accesses it and the previous UpdateLayeredWindow has returned.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, w as usize * h as usize) };
        let (rgba, _) = c.0.data().as_chunks::<4>();
        assert_eq!(rgba.len(), pixels.len());
        for (out, &p) in pixels.iter_mut().zip(rgba) {
            let x = u32::from_le_bytes(p);
            *out = (x & 0xff00ff00) | (x.rotate_left(16) & 0x00ff00ff);
        }
    }
}

#[cfg(windows)]
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn bitmap_rewrites_bgra_including_alpha() {
    let mut c = Canvas::new(19, 3).unwrap();
    let mut bitmap = Bitmap::new(19, 3).unwrap();
    for alpha in [255, 121, 0] {
        for (i, pixel) in c.0.data_mut().chunks_exact_mut(4).enumerate() {
            let n = (i as u8).min(alpha);
            pixel.copy_from_slice(&[n, n / 2, n / 3, alpha]);
        }
        bitmap.write(&c);
        // The DIB is live, and no draw is pending on its DC.
        let out = unsafe { std::slice::from_raw_parts(bitmap.bits, 19 * 3) };
        for (&bgra, p) in out.iter().zip(c.0.data().chunks_exact(4)) {
            assert_eq!(bgra.to_le_bytes(), [p[2], p[1], p[0], p[3]]);
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn capture_reuses_top_down_bitmap() {
    let mut src = Bitmap::new(17, 9).unwrap();
    let mut dst = Bitmap::new(7, 5).unwrap();
    let mut canvas = Canvas::new(17, 9).unwrap();
    for red in [45, 221] {
        for (i, p) in canvas.0.data_mut().chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[red, i as u8, 77, 255]);
        }
        src.write(&canvas);
        dst.capture_from(src.dc, 3, 2).unwrap();
        let img = dst.rgba().unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [red, 37, 77, 255]);
        assert_eq!(img.get_pixel(6, 4).0, [red, 111, 77, 255]);
    }
}
