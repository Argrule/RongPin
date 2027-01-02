use crate::{action, keys::Keys, Proxy};
use anyhow::Result;
use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

pub const LABELS: [&str; crate::keys::ACTIONS.len()] = [
    "区域截图",
    "取字贴图",
    "剪贴板贴图",
    "全屏截图",
    "截图并自动复制",
    "隐藏／显示全部贴图",
];
pub const DELAYS: [u64; 4] = [0, 3, 5, 10];
pub struct Tray {
    _icon: TrayIcon,
    #[cfg(target_os = "macos")]
    _app_menu: Menu,
    actions: Vec<MenuItem>,
    keys: Vec<MenuItem>,
    times: Vec<CheckMenuItem>,
    pub delay: u64,
    recent: Submenu,
    limits: Vec<CheckMenuItem>,
    #[cfg(not(target_os = "macos"))]
    single: CheckMenuItem,
}
impl Tray {
    pub fn new(proxy: &Proxy, keys: &Keys) -> Result<Self> {
        let menu = Menu::new();
        let shortcuts = Submenu::new("修改快捷键", true);
        let delays = Submenu::new("截图延时", true);
        let recent = Submenu::new("最近截图", false);
        let mut actions = vec![];
        let mut items = vec![];
        for (i, name) in crate::keys::ACTIONS.iter().enumerate() {
            let item = MenuItem::with_id(*name, LABELS[i], true, None);
            menu.append(&item)?;
            actions.push(item);
            let key = MenuItem::with_id(format!("bind{i}"), LABELS[i], true, None);
            shortcuts.append(&key)?;
            items.push(key);
        }
        let mut times = vec![];
        for (i, seconds) in DELAYS.iter().enumerate() {
            let title = if i == 0 {
                "无延时".to_string()
            } else {
                format!("{seconds} 秒")
            };
            let item = CheckMenuItem::with_id(format!("delay{i}"), title, true, i == 0, None);
            delays.append(&item)?;
            times.push(item);
        }
        for (name, title) in [("scroll", "滚动长截图"), ("record", "区域录制 · MP4 / GIF")]
        {
            menu.append(&MenuItem::with_id(name, title, true, None))?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
        for (name, title) in [
            ("open", "打开图片编辑…"),
            ("openPin", "打开图片贴图…"),
            ("paste", "编辑剪贴板图片"),
        ] {
            menu.append(&MenuItem::with_id(name, title, true, None))?;
        }
        menu.append(&recent)?;
        let capacity = Submenu::new("历史记录容量", true);
        let mut limits = Vec::new();
        for n in crate::history::LIMITS {
            let label = if n == 0 {
                "关闭记录".to_string()
            } else {
                format!("最多 {n} 张")
            };
            let item = CheckMenuItem::with_id(format!("keep{n}"), label, true, false, None);
            capacity.append(&item)?;
            limits.push(item);
        }
        menu.append(&capacity)?;
        for (id, title) in [
            ("recover", "恢复最近关闭的贴图"),
            ("unlock", "取消所有鼠标穿透"),
            ("rescue", "找回屏幕外的贴图"),
            ("saveFolder", "快速保存目录…"),
        ] {
            menu.append(&MenuItem::with_id(id, title, true, None))?;
        }
        menu.append(&MenuItem::with_id("closePins", "关闭所有贴图", true, None))?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&shortcuts)?;
        menu.append(&delays)?;
        #[cfg(not(target_os = "macos"))]
        let single =
            CheckMenuItem::with_id("singleScreen", "仅截取鼠标所在屏幕", true, false, None);
        #[cfg(not(target_os = "macos"))]
        menu.append(&single)?;
        let quit = MenuItem::with_id("quit", "退出 RongPin", true, None);
        #[cfg(target_os = "macos")]
        let app_menu = {
            use tray_icon::menu::accelerator::{Accelerator, Code, CMD_OR_CTRL};
            let bar = Menu::new();
            let app = Submenu::new("RongPin", true);
            for item in &actions {
                app.append(item)?;
            }
            app.append(&shortcuts)?;
            app.append(&PredefinedMenuItem::separator())?;
            quit.set_accelerator(Some(Accelerator::new(Some(CMD_OR_CTRL), Code::KeyQ)))?;
            app.append(&quit)?;
            bar.append(&app)?;
            bar.init_for_nsapp();
            crate::mac::edit_menu();
            bar
        };
        menu.append(&quit)?;
        let p = proxy.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let _ = p.send_event(action(e.id.as_ref()));
        }));
        let p = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                let cmd = match button {
                    MouseButton::Left => "capture",
                    MouseButton::Middle => "clipPin",
                    _ => return,
                };
                let _ = p.send_event(action(cmd));
            }
        }));
        let img = crate::icon();
        let (w, h) = img.dimensions();
        let builder = TrayIconBuilder::new()
            .with_icon(tray_icon::Icon::from_rgba(img.to_vec(), w, h)?)
            .with_menu(Box::new(menu))
            .with_tooltip("RongPin · 左键截图，中键贴图，右键设置")
            .with_menu_on_left_click(false);
        let tray = Self {
            _icon: builder.build()?,
            #[cfg(target_os = "macos")]
            _app_menu: app_menu,
            actions,
            keys: items,
            times,
            delay: 0,
            recent,
            limits,
            #[cfg(not(target_os = "macos"))]
            single,
        };
        tray.refresh(keys);
        Ok(tray)
    }
    // Exercise AppKit and the real menu handler in the mounted app, without
    // requiring accessibility permissions or taking a screenshot on CI.
    #[cfg(target_os = "macos")]
    pub fn check_macos_ui(&self) -> Result<()> {
        use anyhow::{ensure, Context};
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSMenu};
        let mtm = objc2::MainThreadMarker::new().context("Expected the main thread")?;
        let app = NSApplication::sharedApplication(mtm);
        ensure!(
            app.activationPolicy() == NSApplicationActivationPolicy::Accessory,
            "Unexpected Dock icon"
        );
        let status = self._icon.ns_status_item().context("No status item")?;
        ensure!(status.isVisible(), "Status item hidden");
        let status_menu = status.menu(mtm).context("No status menu")?;
        let has_quit = |menu: &NSMenu| {
            (0..menu.numberOfItems()).find(|&i| {
                menu.itemAtIndex(i)
                    .is_some_and(|item| item.title().to_string() == "退出 RongPin")
            })
        };
        let quit_index = has_quit(&status_menu).context("Missing status bar quit command")?;
        let bar = app.mainMenu().context("No application menu")?;
        let menu = bar
            .itemAtIndex(0)
            .and_then(|item| item.submenu())
            .context("Missing RongPin menu")?;
        let index = has_quit(&menu).context("Missing application quit command")?;
        ensure!(
            menu.itemAtIndex(index).unwrap().keyEquivalent().to_string() == "q",
            "Missing quit shortcut"
        );
        let keys = (0..status_menu.numberOfItems())
            .filter_map(|i| status_menu.itemAtIndex(i))
            .find(|item| item.title().to_string() == "修改快捷键")
            .and_then(|item| item.submenu())
            .context("Missing status bar shortcuts")?;
        ensure!(
            keys.numberOfItems() as usize == LABELS.len(),
            "Missing shortcut entries"
        );
        for (i, label) in LABELS.iter().enumerate() {
            let item = keys.itemAtIndex(i as isize).context("Missing shortcut")?;
            ensure!(
                item.title().to_string().starts_with(label),
                "Wrong shortcut label"
            );
        }
        keys.performActionForItemAtIndex(2);
        status_menu.performActionForItemAtIndex(quit_index);
        Ok(())
    }
    pub fn refresh(&self, keys: &Keys) {
        for (i, label) in LABELS.iter().enumerate() {
            let text = format!("{}    {}", label, keys.label(i));
            self.actions[i].set_text(&text);
            self.keys[i].set_text(&text);
        }
    }
    #[cfg(not(target_os = "macos"))]
    pub fn single_screen(&self) -> bool {
        self.single.is_checked()
    }
    #[cfg(not(target_os = "macos"))]
    pub fn set_single_screen(&self, single: bool) {
        self.single.set_checked(single)
    }
    pub fn set_limit(&self, limit: usize) {
        for (item, n) in self.limits.iter().zip(crate::history::LIMITS) {
            item.set_checked(n == limit);
        }
    }
    pub fn set_delay(&mut self, index: usize) {
        if let Some(&v) = DELAYS.get(index) {
            self.delay = v;
            for (i, item) in self.times.iter().enumerate() {
                item.set_checked(i == index);
            }
        }
    }
    pub fn history(&self, history: &[crate::media::Photo]) -> Result<()> {
        while !self.recent.items().is_empty() {
            self.recent.remove_at(0);
        }
        self.recent.set_enabled(!history.is_empty());
        for (i, _) in history.iter().enumerate() {
            let text = if i == 0 {
                "上一张".to_string()
            } else {
                format!("最近第 {} 张", i + 1)
            };
            self.recent
                .append(&MenuItem::with_id(format!("recent{i}"), text, true, None))?;
        }
        if !history.is_empty() {
            self.recent
                .append(&MenuItem::with_id("clear", "清空记录", true, None))?;
        }
        Ok(())
    }
}
