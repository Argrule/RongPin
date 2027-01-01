use anyhow::{ensure, Result};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyManager};

use std::{fs, path::PathBuf};

pub const ACTIONS: [&str; 4] = ["capture", "ocr", "clipPin", "full"];
const DEFAULTS: [&str; 4] = ["Ctrl+Alt+A", "Ctrl+Alt+O", "Ctrl+Alt+V", "Ctrl+Alt+F"];

pub struct Keys {
    manager: GlobalHotKeyManager,
    path: PathBuf,
    labels: [String; 4],
    live: [Option<HotKey>; 4],
}
impl Keys {
    pub fn new(dir: PathBuf) -> Result<Self> {
        let path = dir.join("keys.json");
        let labels = fs::read(&path)
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_else(|| DEFAULTS.map(str::to_string));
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
        format!("{}{suffix}", self.labels[i])
    }
    pub fn update(&mut self, i: usize, label: &str) -> Result<()> {
        ensure!(i < 4, "快捷键不存在");
        let key = label.parse::<HotKey>()?;
        ensure!(
            label.contains('+') || label.starts_with('F'),
            "请使用组合键或功能键"
        );
        if self.live[i] == Some(key) {
            return Ok(());
        }
        ensure!(!self.live.contains(&Some(key)), "该快捷键已用于其他功能");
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
