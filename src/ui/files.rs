use super::*;
use std::{env, fs, path::PathBuf};

pub(super) fn installed() -> Vec<String> {
    fn scan(dir: PathBuf, out: &mut Vec<String>, depth: u8) {
        if depth > 8 {
            return;
        }
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                scan(path, out, depth + 1)
            } else if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
            {
                out.push(path.to_string_lossy().to_string())
            }
        }
    }
    let mut v = Vec::new();
    for var in ["APPDATA", "PROGRAMDATA"] {
        if let Some(root) = env::var_os(var) {
            scan(
                PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"),
                &mut v,
                0,
            )
        }
    }
    v.sort_by_cached_key(|p| stem(p).to_lowercase());
    v.dedup();
    v
}

impl Dock {
    pub(super) fn preview(&mut self, ui: &mut Ui) {
        if ui.rect_contains_pointer(ui.max_rect()) {
            self.preview_time = Instant::now();
        }
        if self.preview_time.elapsed().as_millis() > 700 {
            self.page.clear();
            self.hover = None;
            return;
        }
        let Some(app) = self
            .hover
            .and_then(|(h, _)| self.apps.iter().find(|a| a.handle == h))
        else {
            self.page.clear();
            return;
        };
        let mut keep = Vec::new();
        let list: Vec<_> = self
            .apps
            .iter()
            .filter(|x| x.handle == app.handle || !app.path.is_empty() && x.path == app.path)
            .take(3)
            .collect();
        let width = (ui.available_width() - 15.) / list.len().max(1) as f32;
        ui.horizontal(|u| {
            for app in list {
                let h = app.handle;
                u.vertical(|u| {
                    u.set_width(width);
                    u.horizontal(|u| {
                        if u.button("×").on_hover_text("Закрыть окно").clicked() {
                            shell::close_window(h);
                            self.page.clear();
                        }
                        u.label(short(&app.title, ((width - 45.) / 8.) as usize));
                    });
                    let (r, resp) = u.allocate_exact_size(vec2(width, 120.), Sense::click());
                    if resp.clicked() {
                        self.page.clear();
                        self.hover = None;
                        shell::activate(h, HWND::default());
                    }
                    keep.push((h, r));
                    if !self.previews.iter().any(|(a, b, _)| h == *a && r == *b) {
                        let s = u.ctx().pixels_per_point();
                        let target = windows::Win32::Foundation::RECT {
                            left: (r.left() * s) as _,
                            right: (r.right() * s) as _,
                            top: (r.top() * s) as _,
                            bottom: (r.bottom() * s) as _,
                        };
                        if let Ok(thumb) = shell::Thumbnail::show(self.hwnd, h, target) {
                            self.previews.push((h, r, thumb));
                        } else {
                            text(
                                u,
                                r.center(),
                                &short(&app.title, 16),
                                13.,
                                u.visuals().text_color(),
                            );
                        }
                    }
                });
            }
        });
        self.previews.retain(|(h, r, _)| keep.contains(&(*h, *r)));
    }
    pub(super) fn files(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "Apps" => {
                ui.label("Перетащите ярлык или файл на панель для закрепления.");
                let mut remove = None;
                for (i, path) in self.cfg.pins.iter().enumerate() {
                    ui.horizontal(|u| {
                        if u.button(stem(path)).clicked() {
                            shell::open(path);
                        }
                        if u.button("Открепить").clicked() {
                            remove = Some(i)
                        }
                    });
                }
                if let Some(i) = remove {
                    self.cfg.pins.remove(i);
                }
                for app in &self.apps {
                    ui.horizontal(|u| {
                        if u.button(short(&app.title, 36)).clicked() {
                            shell::activate(app.handle, self.last);
                        }
                        if !app.path.is_empty()
                            && u.button("Закрепить").clicked()
                            && !self.cfg.pins.contains(&app.path)
                        {
                            self.cfg.pins.push(app.path.clone())
                        }
                    });
                }
            }
            "Recently Opened" => {
                for path in &self.recent {
                    if ui.button(stem(path)).clicked() {
                        shell::open(path);
                        self.page.clear();
                    }
                }
            }
            "Recycle Bin" => {
                if let Some((n, b)) = self.bin {
                    ui.label(format!("{n} объектов    {:.1} МБ", b as f64 / 1048576.));
                    if ui
                        .add_enabled(n > 0, Button::new("Очистить корзину…"))
                        .clicked()
                    {
                        shell::empty_trash();
                    }
                }
                if ui.button("Открыть корзину").clicked() {
                    shell::open("shell:RecycleBinFolder");
                }
            }
            "Storage" => {
                ui.text_edit_singleline(&mut self.cfg.drive);
                if let Some((free, total)) = self.storage {
                    ui.add(
                        ProgressBar::new(1. - free as f32 / total as f32).text(format!(
                            "{:.1} из {:.1} ГБ свободно",
                            free as f64 / 1073741824.,
                            total as f64 / 1073741824.
                        )),
                    );
                }
                if ui.button("Открыть диск").clicked() && Path::new(&self.cfg.drive).is_dir()
                {
                    shell::open(&self.cfg.drive);
                }
                if ui.button("Разобрать занятое место").clicked() {
                    shell::open("ms-settings:storagesense");
                }
            }
            "Search" | "Commands" => self.search(ui, id),
            _ => self.wallpapers(ui),
        }
    }
    fn search(&mut self, ui: &mut Ui, id: &str) {
        let command = id == "Commands";
        ui.horizontal(|u| {
            let response = u.add(TextEdit::singleline(&mut self.query).hint_text(if command {
                "Короткая команда"
            } else {
                "Поиск в Google или путь к папке"
            }));
            if u.button("Открыть").clicked()
                || response.lost_focus() && u.input(|i| i.key_pressed(Key::Enter))
            {
                let q = self.query.trim();
                let target = if command {
                    self.cfg.commands.get(&q.to_lowercase()).cloned()
                } else if q.is_empty() {
                    None
                } else if Path::new(q).is_absolute() && Path::new(q).is_dir() {
                    Some(q.into())
                } else {
                    let mut url = url::Url::parse("https://www.google.com/search").unwrap();
                    url.query_pairs_mut().append_pair("q", q);
                    Some(url.to_string())
                };
                if target.as_deref().is_some_and(shell::open) {
                    self.query.clear();
                    self.page.clear()
                } else {
                    self.err = "Не удалось открыть. Проверьте команду.".into()
                }
            }
        });
        if !command {
            return;
        }
        ui.add(TextEdit::singleline(&mut self.edit).hint_text("Фильтр приложений"));
        ui.small("Введите команду выше и выберите приложение для привязки.");
        let needle = self.edit.to_lowercase();
        ScrollArea::vertical()
            .id_salt("programs")
            .max_height(135.)
            .show(ui, |u| {
                for path in self
                    .programs
                    .iter()
                    .filter(|p| stem(p).to_lowercase().contains(&needle))
                {
                    if u.add_enabled(!self.query.trim().is_empty(), Button::new(stem(path)))
                        .clicked()
                    {
                        self.cfg
                            .commands
                            .insert(self.query.trim().to_lowercase(), path.clone());
                        self.err.clear();
                    }
                }
            });
        let mut remove = None;
        for (k, v) in &self.cfg.commands {
            ui.horizontal(|u| {
                u.strong(k);
                u.label(stem(v));
                if u.button("×").clicked() {
                    remove = Some(k.clone())
                }
            });
        }
        if let Some(k) = remove {
            self.cfg.commands.remove(&k);
        }
    }
    fn wallpapers(&mut self, ui: &mut Ui) {
        if self.cfg.wall_dir.is_empty() {
            self.cfg.wall_dir = env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())
                + r"\Web\Wallpaper\Windows";
        }
        ui.label("Папка с изображениями");
        ui.text_edit_singleline(&mut self.cfg.wall_dir);
        ui.horizontal_wrapped(|u| {
            for item in fs::read_dir(&self.cfg.wall_dir)
                .into_iter()
                .flatten()
                .flatten()
                .take(120)
            {
                let path = item.path();
                if !matches!(
                    path.extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_lowercase()
                        .as_str(),
                    "jpg" | "png" | "bmp" | "jpeg"
                ) {
                    continue;
                }
                let name = path.to_string_lossy().to_string();
                let preview = self.icons.entry(name.clone()).or_insert_with(|| {
                    let mut reader = image::ImageReader::open(&path).ok()?;
                    let mut limits = image::Limits::default();
                    limits.max_alloc = Some(96 << 20);
                    reader.limits(limits);
                    let thumb = reader.decode().ok()?.thumbnail(144, 88).to_rgba8();
                    Some(u.ctx().load_texture(
                        &name,
                        ColorImage::from_rgba_unmultiplied(
                            [thumb.width() as _, thumb.height() as _],
                            &thumb,
                        ),
                        TextureOptions::LINEAR,
                    ))
                });
                if let Some(im) = preview
                    && u.add(Button::image((im.id(), im.size_vec2())))
                        .on_hover_text(stem(&name))
                        .clicked()
                {
                    use windows::{Win32::UI::WindowsAndMessaging::*, core::HSTRING};
                    let s = HSTRING::from(name);
                    if let Err(e) = unsafe {
                        SystemParametersInfoW(
                            SPI_SETDESKWALLPAPER,
                            0,
                            Some(s.as_ptr() as _),
                            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                        )
                    } {
                        self.err = e.to_string();
                    }
                }
            }
        });
    }
}
