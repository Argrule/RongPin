use super::*;
use image::imageops;

impl App {
    pub(super) fn toggle_pins(&mut self) {
        let show = !self.pins.values().any(|p| p.view.win.is_visible());
        for p in self.pins.values() {
            if p.view.awaiting_frame {
                continue;
            }
            p.view.win.set_visible(show);
            #[cfg(windows)]
            p.view.low_memory(!show);
        }
    }

    pub(super) fn paste_pin(&mut self, target: &Target) -> Result<()> {
        if let Ok(img) = media::clipboard() {
            return self.pin(target, Arc::new(img), None, false);
        }
        let mut clipboard = arboard::Clipboard::new()?;
        let text = if let Ok(paths) = clipboard.get().file_list() {
            if let [path] = paths.as_slice() {
                if path.extension().is_some_and(|e| {
                    matches!(
                        e.to_string_lossy().to_lowercase().as_str(),
                        "jpg" | "jpeg" | "bmp" | "png"
                    )
                }) {
                    return self.pin(target, media::load(path)?, None, false);
                }
            }
            paths
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            clipboard
                .get_text()
                .context("剪贴板中没有图片、文件或文字")?
        };
        ensure!(
            !text.trim().is_empty() && text.chars().count() <= 12000,
            "请复制 1 至 12000 个字符"
        );
        self.view.send(json!({"type":"card","text":text}));
        Ok(())
    }
}

impl Pin {
    fn resize(&self) {
        let scale = if self.thumbnail {
            (180. / self.w.max(self.h) as f64).min(self.scale)
        } else {
            self.scale
        };
        let (w, h) = pin_size(self.w, self.h, scale);
        self.view.win.set_inner_size(PhysicalSize::new(w, h));
    }
    pub(super) fn control(&mut self, cmd: &str, v: &Value) -> Result<()> {
        let win = &self.view.win;
        match cmd {
            "through" => {
                win.set_ignore_cursor_events(!self.through)?;
                self.through = !self.through;
                self.view.send(json!({"tip":if self.through {"已穿透 · 右键托盘可取消"}else{"鼠标穿透已取消"}}));
            }
            "top" => {
                self.top = !self.top;
                win.set_always_on_top(self.top);
                self.view
                    .send(json!({"tip":if self.top {"已置顶"}else{"取消置顶"}}));
            }
            "nudge" => {
                let pos = win.outer_position()?;
                let step = |k: &str| v[k].as_i64().unwrap_or(0).clamp(-10, 10) as i32;
                win.set_outer_position(PhysicalPosition::new(pos.x + step("x"), pos.y + step("y")));
            }
            "thumb" => {
                self.thumbnail = !self.thumbnail;
                self.resize();
            }
            "reset" | "zoom" => {
                let factor = v["by"].as_f64().unwrap_or(1.);
                let limit = 8000. / self.w.max(self.h) as f64;
                self.scale = if cmd == "reset" {
                    1.
                } else {
                    (self.scale * factor).clamp(0.001, 8.)
                }
                .min(limit);
                self.thumbnail = false;
                self.resize();
                self.view
                    .send(json!({"zoom":(self.scale*100.).round(),"reset":cmd=="reset"}));
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn transform(&mut self, cmd: &str, v: &Value) -> Result<()> {
        let previous = (self.src.clone(), self.scale);
        if cmd == "undo" {
            let (photo, scale) = self.undo.take().context("没有可撤销的图像操作")?;
            self.src = photo;
            self.scale = scale;
        } else if cmd == "crop" {
            let area: Area = serde_json::from_value(v["area"].clone())?;
            self.src = media::crop(&self.src, area)?;
        } else {
            let img = &*self.src;
            let next = match cmd {
                "replace" => media::clipboard()?,
                "rotateRight" => imageops::rotate90(img),
                "rotateLeft" => imageops::rotate270(img),
                "flipX" => imageops::flip_horizontal(img),
                "flipY" => imageops::flip_vertical(img),
                "gray" => {
                    image::DynamicImage::ImageLumaA8(imageops::grayscale_alpha(img)).into_rgba8()
                }
                "invert" => {
                    let mut out = img.clone();
                    imageops::invert(&mut out);
                    out
                }
                _ => anyhow::bail!("未知图像操作"),
            };
            if cmd == "replace" {
                let size = self.view.win.inner_size();
                self.scale = (size.width as f64 / next.width() as f64)
                    .min(size.height as f64 / next.height() as f64);
                self.thumbnail = false;
            }
            self.src = Arc::new(next);
        }
        self.undo = Some(previous);
        (self.w, self.h) = self.src.dimensions();
        self.resize();
        Ok(())
    }
    pub(super) fn rescue(&self, target: &Target) {
        let win = &self.view.win;
        if let (Ok(pos), Some(primary)) = (win.outer_position(), target.primary_monitor()) {
            let size = win.outer_size();
            if !target.available_monitors().any(|m| {
                let p = m.position();
                let s = m.size();
                pos.x + size.width as i32 > p.x + 30
                    && pos.y + size.height as i32 > p.y + 30
                    && pos.x < p.x + s.width as i32 - 30
                    && pos.y < p.y + s.height as i32 - 30
            }) {
                let p = primary.position();
                win.set_outer_position(PhysicalPosition::new(p.x + 40, p.y + 40));
                win.set_visible(true);
            }
        }
    }
}
