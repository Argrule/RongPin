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
    actions: Vec<MenuItem>,
    keys: Vec<MenuItem>,
    times: Vec<CheckMenuItem>,
    pub delay: u64,
    recent: Submenu,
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
        menu.append(&MenuItem::with_id("quit", "退出 RongPin", true, None))?;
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
        let icon = TrayIconBuilder::new()
            .with_icon(tray_icon::Icon::from_rgba(img.into_raw(), w, h)?)
            .with_tooltip("RongPin · 左键截图，中键贴图，右键设置")
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu))
            .build()?;
        let tray = Self {
            _icon: icon,
            actions,
            keys: items,
            times,
            delay: 0,
            recent,
        };
        tray.refresh(keys);
        Ok(tray)
    }
    pub fn refresh(&self, keys: &Keys) {
        for (i, label) in LABELS.iter().enumerate() {
            let text = format!("{}    {}", label, keys.label(i));
            self.actions[i].set_text(&text);
            self.keys[i].set_text(&text);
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
