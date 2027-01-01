use super::*;
use render::{Canvas, P};
use std::rc::Rc;
use std::time::Instant;
use tao::{
    event::{ElementState, MouseButton, MouseScrollDelta},
    keyboard::{KeyCode, ModifiersState},
};
use tray_icon::menu::{ContextMenu, Menu};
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
            #[cfg(not(windows))]
            surface,
        })
    }
    pub fn place(&self, a: Area) {
        self.win.set_outer_position(PhysicalPosition::new(a.x, a.y));
        self.win.set_inner_size(PhysicalSize::new(a.w, a.h));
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
    pub fn conceal(&mut self) {
        #[cfg(windows)]
        unsafe {
            let hwnd = HWND(self.win.hwnd() as _);
            let _ = ShowWindow(hwnd, SW_HIDE);
            // Release the compositor's retained full-desktop bitmap between captures.
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            SetWindowLongW(hwnd, GWL_EXSTYLE, (style & !WS_EX_LAYERED.0) as i32);
        }
        #[cfg(not(windows))]
        self.win.set_visible(false);
        self.pointer = Pointer::default();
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
    pub fn paint(&mut self, c: Canvas, opacity: u8, through: bool) -> Result<()> {
        use windows::Win32::{
            Foundation::{COLORREF, POINT, SIZE},
            Graphics::Gdi::*,
        };
        let (w, h) = (c.0.width() as i32, c.0.height() as i32);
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
        // Present one complete premultiplied frame, including the very first hidden frame.
        unsafe {
            let hwnd = HWND(self.win.hwnd() as _);
            let old = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let style = (old | WS_EX_LAYERED.0) & !WS_EX_TRANSPARENT.0
                | if through { WS_EX_TRANSPARENT.0 } else { 0 };
            if style != old {
                SetWindowLongW(hwnd, GWL_EXSTYLE, style as _);
            }
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                let _ = DeleteObject(bmp.into());
                anyhow::bail!("无法创建绘图设备")
            }
            let prev = SelectObject(dc, bmp.into());
            let pixels =
                std::slice::from_raw_parts_mut(bits.cast::<u32>(), w as usize * h as usize);
            for (out, p) in pixels.iter_mut().zip(c.0.data().chunks_exact(4)) {
                *out = u32::from_le_bytes([p[2], p[1], p[0], p[3]]);
            }
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as _,
                BlendFlags: 0,
                SourceConstantAlpha: opacity,
                AlphaFormat: AC_SRC_ALPHA as _,
            };
            let result = UpdateLayeredWindow(
                hwnd,
                None,
                None,
                Some(&SIZE { cx: w, cy: h }),
                Some(dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(dc, prev);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bmp.into());
            result?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    pub fn paint(&mut self, c: Canvas, _opacity: u8, _through: bool) -> Result<()> {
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
