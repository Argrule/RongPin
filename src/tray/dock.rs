use anyhow::{ensure, Context, Result};
use objc2::{
    ffi::class_addMethod,
    runtime::{AnyObject, Imp, Sel},
    sel, MainThreadMarker,
};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSMenu};
use std::{cell::OnceCell, ptr};
use tray_icon::menu::{ContextMenu, Menu};

// Keep the menu and its action targets alive for as long as the AppKit delegate.
thread_local! {
    static DOCK: OnceCell<Menu> = const { OnceCell::new() };
}

extern "C-unwind" fn dock_menu(_: &AnyObject, _: Sel, _: &NSApplication) -> *mut NSMenu {
    DOCK.try_with(|slot| slot.get().map_or(ptr::null_mut(), |m| m.ns_menu().cast()))
        .unwrap_or(ptr::null_mut())
}

pub(super) fn install(menu: Menu) -> Result<()> {
    let mtm = MainThreadMarker::new().context("Expected the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let delegate = app.delegate().context("No application delegate")?;
    let object: &AnyObject = (*delegate).as_ref();
    let class = object.class();
    let selector = sel!(applicationDockMenu:);
    ensure!(!class.responds_to(selector), "Dock menu already provided");

    // Tao owns the delegate. Add only the optional applicationDockMenu: method.
    // SAFETY: @ @ : @ is an unretained object result, self, selector, application.
    // The returned NSMenu is owned by DOCK on the main thread.
    type Callback = extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> *mut NSMenu;
    let added = unsafe {
        class_addMethod(
            ptr::from_ref(class).cast_mut(),
            selector,
            std::mem::transmute::<Callback, Imp>(dock_menu),
            c"@@:@".as_ptr(),
        )
    };
    ensure!(added.as_bool(), "Cannot register Dock menu");
    ensure!(
        DOCK.with(|slot| slot.set(menu).is_ok()),
        "Dock already initialized"
    );
    // Refresh AppKit's cached optional delegate methods.
    app.setDelegate(None);
    app.setDelegate(Some(&delegate));
    Ok(())
}

pub(super) fn check_and_open_binding(app: &NSApplication, status: &NSMenu) -> Result<()> {
    let menu = app
        .delegate()
        .context("No application delegate")?
        .applicationDockMenu(app)
        .context("Missing Dock menu")?;
    ensure!(
        menu.numberOfItems() + 1 == status.numberOfItems(),
        "Dock commands missing"
    );
    let mut shortcuts = None;
    for i in 0..menu.numberOfItems() {
        let item = menu.itemAtIndex(i).context("Missing Dock item")?;
        let other = status.itemAtIndex(i).context("Missing status item")?;
        ensure!(
            item.title() == other.title(),
            "Dock command mismatch at {i}"
        );
        if item.title().to_string() == "修改快捷键" {
            shortcuts = item.submenu();
        }
    }
    let keys = shortcuts.context("Missing Dock shortcuts")?;
    ensure!(
        keys.numberOfItems() as usize == super::LABELS.len(),
        "Missing shortcut entries"
    );
    for (i, label) in super::LABELS.iter().enumerate() {
        let item = keys.itemAtIndex(i as isize).context("Missing shortcut")?;
        ensure!(
            item.title().to_string().starts_with(label),
            "Wrong shortcut label"
        );
    }
    keys.performActionForItemAtIndex(2);
    Ok(())
}
