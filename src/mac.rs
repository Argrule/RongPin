//! AppKit calls run on the event loop. Only capture and pixel conversion run on workers.
use crate::{Msg, Proxy};
use anyhow::{bail, ensure, Context, Result};
use image::RgbaImage;
use std::{
    ffi::{c_char, c_void, CStr, CString, OsStr},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr,
};

unsafe extern "C" {
    fn rp_ime_open(host: *mut c_void) -> *mut c_void;
    fn rp_ime_move(token: *mut c_void, x: f64, y: f64, size: f64);
    fn rp_ime_close(token: *mut c_void);
    fn rp_ime_check(token: *mut c_void) -> i32;
    fn rp_authorize() -> bool;
    fn rp_grab(display: u32, x: u32, y: u32, w: u32, h: u32, pw: u32, ph: u32, out: *mut u8)
        -> i32;
    fn rp_legacy_color(display: u32, src: *const u8, out: *mut u8, w: usize, h: usize) -> bool;
    fn rp_icc(dest: *mut u8, capacity: usize) -> usize;
    fn rp_copy_png(data: *const u8, capacity: usize) -> bool;
    fn rp_read_photo(
        path: *const c_char,
        owner: *mut c_void,
        allocate: extern "C" fn(*mut c_void, u32, u32) -> *mut u8,
    ) -> bool;
    fn rp_text(
        s: *const u8,
        len: usize,
        size: f64,
        color: u32,
        rgba: *mut u8,
        w: usize,
        h: usize,
        x: f64,
        y: f64,
    ) -> f64;
    fn rp_edit_menu();
    fn rp_recording_panel(
        name: *const c_char,
        token: *mut c_void,
        done: extern "C" fn(*mut c_void, *const c_char),
    );
}

// The NSView retains its own composition buffer. It is installed and removed
// on the AppKit thread, with one retained reference per annotation draft.
pub struct Composition(ptr::NonNull<c_void>);

impl Composition {
    pub fn open(win: &tao::window::Window) -> Option<Self> {
        use tao::platform::macos::WindowExtMacOS;
        ptr::NonNull::new(unsafe { rp_ime_open(win.ns_view()) }).map(Self)
    }

    pub fn place(&self, at: crate::render::P, size: f32) {
        unsafe { rp_ime_move(self.0.as_ptr(), at.0.into(), at.1.into(), size.into()) }
    }

    pub fn check(&self) -> Result<()> {
        let stage = unsafe { rp_ime_check(self.0.as_ptr()) };
        ensure!(stage == 0, "Native IME preview failed at step {stage}");
        Ok(())
    }
}

impl Drop for Composition {
    fn drop(&mut self) {
        unsafe { rp_ime_close(self.0.as_ptr()) }
    }
}

pub fn authorize() -> bool {
    unsafe { rp_authorize() }
}
pub fn edit_menu() {
    unsafe { rp_edit_menu() }
}

pub fn capture(
    screen: screenshots::Screen,
    points: (u32, u32, u32, u32),
    pixels: (u32, u32),
) -> Result<RgbaImage> {
    let (x, y, w, h) = points;
    let (pw, ph) = pixels;
    let mut img = RgbaImage::new(pw, ph);
    let id = screen.display_info.id;
    // rp_grab finishes writing before it returns, including on timeout.
    match unsafe { rp_grab(id, x, y, w, h, pw, ph, img.as_mut_ptr()) } {
        1 => (),
        0 => {
            let shot = screen.capture_area(x as i32, y as i32, w, h)?;
            ensure!(shot.dimensions() == pixels, "屏幕缩放已变化，请重新截图");
            ensure!(
                unsafe {
                    rp_legacy_color(
                        id,
                        shot.as_raw().as_ptr(),
                        img.as_mut_ptr(),
                        pw as usize,
                        ph as usize,
                    )
                },
                "无法转换显示器颜色"
            );
        }
        -1 => bail!("请允许 RongPin 录屏，然后重新打开应用"),
        -2 => bail!("无法获取屏幕，请检查录屏权限并重新打开应用"),
        -3 => bail!("读取屏幕超时，请重试"),
        _ => bail!("无法读取当前显示器，请重新截图"),
    }
    Ok(img)
}

pub fn profile() -> Result<Vec<u8>> {
    let len = unsafe { rp_icc(ptr::null_mut(), 0) };
    ensure!((128..=4_000_000).contains(&len), "系统 sRGB 配置无效");
    let mut data = vec![0; len];
    ensure!(
        unsafe { rp_icc(data.as_mut_ptr(), len) } == len,
        "读取色彩配置失败"
    );
    Ok(data)
}
pub fn copy_png(bytes: &[u8]) -> Result<()> {
    ensure!(
        unsafe { rp_copy_png(bytes.as_ptr(), bytes.len()) },
        "写入剪贴板失败"
    );
    Ok(())
}

pub fn read_photo(path: Option<&Path>) -> Result<RgbaImage> {
    extern "C" fn allocate(owner: *mut c_void, w: u32, h: u32) -> *mut u8 {
        // ImageIO checks dimensions before this single synchronous callback.
        let img = unsafe { &mut *owner.cast::<RgbaImage>() };
        *img = RgbaImage::new(w, h);
        img.as_mut_ptr()
    }
    let name = path
        .map(|p| CString::new(p.as_os_str().as_bytes()))
        .transpose()?;
    let mut img = RgbaImage::new(0, 0);
    ensure!(
        unsafe {
            rp_read_photo(
                name.as_ref().map_or(ptr::null(), |p| p.as_ptr()),
                ptr::from_mut(&mut img).cast(),
                allocate,
            )
        },
        "未找到可读取的图片"
    );
    Ok(img)
}

pub fn text(
    s: &str,
    size: f32,
    color: u32,
    canvas: Option<&mut tiny_skia::Pixmap>,
    x: f32,
    y: f32,
) -> f32 {
    let (buf, w, h) = canvas.map_or((ptr::null_mut(), 0, 0), |c| {
        (
            c.data_mut().as_mut_ptr(),
            c.width() as usize,
            c.height() as usize,
        )
    });
    unsafe {
        rp_text(
            s.as_ptr(),
            s.len(),
            size.into(),
            color,
            buf,
            w,
            h,
            x.into(),
            y.into(),
        ) as f32
    }
}

pub fn recording_panel(proxy: Proxy, path: PathBuf, filename: String) -> Result<()> {
    extern "C" fn done(token: *mut c_void, dest: *const c_char) {
        // NSSavePanel consumes the token exactly once, including cancellation.
        let (proxy, path) = unsafe { *Box::from_raw(token.cast::<(Proxy, PathBuf)>()) };
        let dest = (!dest.is_null()).then(|| {
            PathBuf::from(OsStr::from_bytes(
                unsafe { CStr::from_ptr(dest) }.to_bytes(),
            ))
        });
        std::thread::spawn(move || {
            let result = crate::session::save_recording(&path, dest.as_deref());
            let _ = proxy.send_event(Msg::Saved(result));
        });
    }
    let filename = CString::new(filename).context("录制文件名无效")?;
    let token = Box::into_raw(Box::new((proxy, path)));
    unsafe { rp_recording_panel(filename.as_ptr(), token.cast(), done) };
    Ok(())
}
