use anyhow::{ensure, Result};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyManager};

use std::{fs, path::PathBuf};

// The order is also the on-disk order in keys.json. Append new actions.
pub const ACTIONS: [&str; 6] = [
    "capture",
    "ocr",
    "clipPin",
    "full",
    "quickCopy",
    "togglePins",
];
const DEFAULTS: [&str; ACTIONS.len()] = [
    "F1",
    "Ctrl+Alt+O",
    "F3",
    "Ctrl+Alt+F",
    "Ctrl+F1",
    "Shift+F3",
];
// Keep the same function keys as Windows. Command replaces Ctrl on Mac.
#[cfg(any(target_os = "macos", test))]
const MAC_DEFAULTS: [&str; ACTIONS.len()] = [
    "F1",
    "Alt+Super+O",
    "F3",
    "Alt+Super+F",
    "Super+F1",
    "Shift+F3",
];
#[cfg(any(target_os = "macos", test))]
const MAC_V042: [&str; ACTIONS.len()] = [
    "Ctrl+Super+4",
    "Ctrl+Super+O",
    "Ctrl+Super+V",
    "Ctrl+Super+3",
    "Ctrl+Super+5",
    "Ctrl+Super+H",
];
type Labels = [String; ACTIONS.len()];

fn load_labels(data: &[u8]) -> Labels {
    if let Ok(current) = serde_json::from_slice::<Labels>(data) {
        return current;
    }
    let mut labels = DEFAULTS.map(str::to_owned);
    if let Ok(previous) = serde_json::from_slice::<[String; 5]>(data) {
        labels[..5].clone_from_slice(&previous);
    } else if let Ok(mut previous) = serde_json::from_slice::<[String; 4]>(data) {
        // Only migrate legacy defaults. A user binding on another action wins.
        for (i, old) in [(0, "Ctrl+Alt+A"), (2, "Ctrl+Alt+V")] {
            if previous[i] == old && !previous.iter().any(|key| key == DEFAULTS[i]) {
                previous[i] = DEFAULTS[i].to_owned();
            }
        }
        labels[..previous.len()].clone_from_slice(&previous);
    }
    labels
}

#[cfg(any(target_os = "macos", test))]
fn mac_labels(saved: &[u8], v042: &[u8], legacy: &[u8]) -> Labels {
    // Version the saved bindings so a manually restored v0.4.2 key stays put.
    if let Ok(labels) = serde_json::from_slice::<Labels>(saved) {
        return labels;
    }
    let (mut labels, previous) = match serde_json::from_slice::<Labels>(v042) {
        Ok(labels) => (labels, MAC_V042),
        Err(_) => (load_labels(legacy), DEFAULTS),
    };
    for (i, next) in MAC_DEFAULTS.iter().enumerate() {
        if labels[i] == previous[i] && labels[i] != *next {
            let key = next.parse::<HotKey>().expect("valid macOS default");
            if !labels.iter().any(|s| s.parse::<HotKey>().ok() == Some(key)) {
                labels[i] = next.to_string();
            }
        }
    }
    labels
}

#[cfg(any(target_os = "macos", test))]
fn mac_label(binding: &str) -> String {
    binding
        .split('+')
        .map(|part| match part {
            "Ctrl" | "Control" => "⌃",
            "Alt" | "Option" => "⌥",
            "Shift" => "⇧",
            "Super" | "Command" | "Cmd" => "⌘",
            other => other,
        })
        .collect()
}

// Static menu hints are platform-specific. Global bindings use the
// currently registered user preference instead.
pub fn shortcut(standard: &'static str, mac: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        standard
    }
}

pub struct Keys {
    manager: GlobalHotKeyManager,
    path: PathBuf,
    labels: Labels,
    live: [Option<HotKey>; ACTIONS.len()],
}
impl Keys {
    pub fn new(dir: PathBuf) -> Result<Self> {
        let path = dir.join("keys.json");
        let saved = fs::read(&path).unwrap_or_default();
        #[cfg(not(target_os = "macos"))]
        let labels = load_labels(&saved);
        #[cfg(target_os = "macos")]
        let (path, labels) = {
            let mac = dir.join("keys-macos-v2.json");
            let labels = mac_labels(
                &fs::read(&mac).unwrap_or_default(),
                &fs::read(dir.join("keys-macos.json")).unwrap_or_default(),
                &saved,
            );
            (mac, labels)
        };
        let manager = GlobalHotKeyManager::new()?;
        let live = labels.clone().map(|s| {
            let k = s.parse::<HotKey>().ok()?;
            manager.register(k).ok()?;
            Some(k)
        });
        Ok(Self {
            manager,
            path,
            labels,
            live,
        })
    }
    pub fn action(&self, id: u32) -> Option<&'static str> {
        self.live
            .iter()
            .position(|v| v.is_some_and(|k| k.id() == id))
            .map(|i| ACTIONS[i])
    }
    pub fn has_conflict(&self) -> bool {
        self.live.iter().any(Option::is_none)
    }
    pub fn retry(&mut self) -> bool {
        let mut changed = false;
        for (i, slot) in self.live.iter_mut().enumerate() {
            if slot.is_none() {
                if let Ok(key) = self.labels[i].parse::<HotKey>() {
                    if self.manager.register(key).is_ok() {
                        *slot = Some(key);
                        changed = true;
                    }
                }
            }
        }
        changed
    }
    pub fn label(&self, i: usize) -> String {
        let suffix = if self.live[i].is_none() {
            " (冲突)"
        } else {
            ""
        };
        #[cfg(target_os = "macos")]
        let label = mac_label(&self.labels[i]);
        #[cfg(not(target_os = "macos"))]
        let label = &self.labels[i];
        format!("{label}{suffix}")
    }
    pub fn update(&mut self, i: usize, label: &str) -> Result<()> {
        ensure!(i < ACTIONS.len(), "快捷键不存在");
        let key = label.parse::<HotKey>()?;
        #[cfg(target_os = "macos")]
        ensure!(key != "Super+Q".parse::<HotKey>()?, "⌘Q 已用于退出 RongPin");
        ensure!(
            label.contains('+')
                || label
                    .strip_prefix('F')
                    .and_then(|s| s.parse::<u8>().ok())
                    .is_some_and(|n| (1..=24).contains(&n)),
            "请使用组合键或功能键"
        );
        if self.live[i] == Some(key) {
            return Ok(());
        }
        ensure!(
            !self
                .labels
                .iter()
                .enumerate()
                .any(|(j, s)| j != i && s.parse::<HotKey>().ok() == Some(key)),
            "该快捷键已用于其他功能"
        );
        ensure!(
            self.manager.register(key).is_ok(),
            "快捷键已被占用，请换一个组合"
        );
        let mut next = self.labels.clone();
        next[i] = label.to_string();
        if let Err(e) = fs::write(&self.path, serde_json::to_vec(&next)?) {
            let _ = self.manager.unregister(key);
            return Err(e.into());
        }
        if let Some(old) = self.live[i] {
            let _ = self.manager.unregister(old);
        }
        self.labels = next;
        self.live[i] = Some(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_distinct_and_parseable() {
        let labels = load_labels(b"");
        assert_eq!(
            labels,
            [
                "F1",
                "Ctrl+Alt+O",
                "F3",
                "Ctrl+Alt+F",
                "Ctrl+F1",
                "Shift+F3"
            ]
        );
        let mut ids = std::collections::HashSet::new();
        for label in labels {
            assert!(ids.insert(label.parse::<HotKey>().unwrap().id()));
        }
    }

    #[test]
    fn mac_shortcuts_are_distinct_and_leave_system_capture_keys_free() {
        let labels = mac_labels(b"", b"", b"");
        assert_eq!(labels, MAC_DEFAULTS);
        let mut ids = std::collections::HashSet::new();
        for label in &labels {
            assert!(ids.insert(label.parse::<HotKey>().unwrap().id()));
        }
        for label in ["Shift+Super+3", "Shift+Super+4", "Shift+Super+5", "Super+Q"] {
            assert!(!ids.contains(&label.parse::<HotKey>().unwrap().id()));
        }
        assert_eq!(
            labels.map(|s| mac_label(&s)),
            ["F1", "⌥⌘O", "F3", "⌥⌘F", "⌘F1", "⇧F3"]
        );
    }

    #[test]
    fn mac_migration_preserves_user_keys_and_avoids_collisions() {
        let old = br#"["F1","Ctrl+Alt+O","F3","Ctrl+Alt+F","Ctrl+F1","Shift+F3"]"#;
        assert_eq!(mac_labels(b"", b"", old), MAC_DEFAULTS);
        let previous = serde_json::to_vec(&MAC_V042).unwrap();
        assert_eq!(mac_labels(b"", &previous, old), MAC_DEFAULTS);
        assert_eq!(mac_labels(&previous, b"", b""), MAC_V042);
        let custom = br#"["Ctrl+Super+4","F1","F8","Ctrl+Super+3","Ctrl+Super+5","Ctrl+Super+H"]"#;
        assert_eq!(
            mac_labels(b"", custom, old),
            [
                "Ctrl+Super+4",
                "F1",
                "F8",
                "Alt+Super+F",
                "Super+F1",
                "Shift+F3"
            ]
        );
        assert_eq!(mac_label("Alt+Shift+Super+S"), "⌥⇧⌘S");
    }

    #[test]
    fn upgrades_defaults_without_displacing_user_bindings() {
        let old = br#"["Ctrl+Alt+A","Ctrl+Alt+O","Ctrl+Alt+V","Ctrl+Alt+F"]"#;
        assert_eq!(load_labels(old), DEFAULTS);
        let custom = br#"["Ctrl+Alt+A","F1","Ctrl+Alt+V","F8"]"#;
        assert_eq!(
            load_labels(custom),
            ["Ctrl+Alt+A", "F1", "F3", "F8", "Ctrl+F1", "Shift+F3"]
        );
        let current = br#"["Ctrl+Alt+A","F9","Ctrl+Alt+V","F8","F10"]"#;
        assert_eq!(
            load_labels(current),
            ["Ctrl+Alt+A", "F9", "Ctrl+Alt+V", "F8", "F10", "Shift+F3"]
        );
    }
}
