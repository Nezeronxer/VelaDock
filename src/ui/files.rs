use super::*;
use std::{env, fs, path::PathBuf};

pub(super) fn browse(
    ui: &mut Ui,
    owner: HWND,
    field: &mut String,
    error: &mut String,
    folder: bool,
) {
    if ui
        .button(if folder {
            "Папка…"
        } else {
            "Файл…"
        })
        .clicked()
    {
        match shell::choose(owner, folder) {
            Ok(Some(path)) if shell::local_path(&path) => {
                *field = path;
                error.clear();
            }
            Ok(Some(_)) => *error = "Выберите путь на локальном диске".into(),
            Ok(None) => {}
            Err(e) => *error = e.to_string(),
        }
    }
}
fn thumbnail(name: &str) -> Option<ColorImage> {
    let mut reader = image::ImageReader::open(name).ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    let thumb = reader.decode().ok()?.thumbnail(144, 88).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [thumb.width() as _, thumb.height() as _],
        &thumb,
    ))
}

pub(super) struct Images {
    requests: std::sync::mpsc::SyncSender<(String, bool)>,
    results: Receiver<(String, bool, Option<ColorImage>)>,
    cache: [HashMap<String, Option<TextureHandle>>; 2],
    pending: usize,
}

impl Images {
    pub(super) fn new() -> Self {
        use std::sync::mpsc::*;
        use windows::Win32::System::Com::*;
        let (requests, jobs) = sync_channel::<(String, bool)>(128);
        let (send, results) = sync_channel(16);
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
            for (name, image) in jobs {
                let value = if image && !shell::local_path(&name) {
                    None
                } else if image {
                    thumbnail(&name)
                } else {
                    shell::icon(&name)
                };
                if send.send((name, image, value)).is_err() {
                    break;
                }
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self {
            requests,
            results,
            cache: Default::default(),
            pending: 0,
        }
    }
    pub(super) fn set_custom(&mut self, ctx: &Context, name: &str) -> bool {
        if let Some(im) = thumbnail(name) {
            self.cache[1].insert(
                name.to_owned(),
                Some(ctx.load_texture(name, im, TextureOptions::LINEAR)),
            );
            true
        } else {
            false
        }
    }
    pub(super) fn get(&mut self, ctx: &Context, name: &str, image: bool) -> Option<&TextureHandle> {
        while let Ok((file, kind, raw)) = self.results.try_recv() {
            self.pending -= 1;
            if let Some(slot) = self.cache[kind as usize].get_mut(&file)
                && slot.is_none()
            {
                *slot = raw.map(|rgba| ctx.load_texture(file, rgba, TextureOptions::LINEAR));
            }
        }
        let cache = &mut self.cache[image as usize];
        if !cache.contains_key(name) && self.requests.try_send((name.to_owned(), image)).is_ok() {
            self.pending += 1;
            if cache.len() >= 512 {
                cache.clear();
            }
            cache.insert(name.to_owned(), None);
        }
        if self.pending != 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        cache.get(name)?.as_ref()
    }
}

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
    pub(super) fn preview_apps(&self) -> impl Iterator<Item = &shell::App> {
        let hovered = self
            .hover
            .and_then(|(h, _)| self.apps.iter().find(|a| a.handle == h));
        self.apps.iter().filter(move |x| {
            hovered.is_some_and(|app| {
                x.handle == app.handle
                    || self.cfg.apps.grouped && !app.path.is_empty() && x.path == app.path
            })
        })
    }
    pub(super) fn preview(&mut self, ui: &mut Ui, transform: emath::TSTransform, opacity: f32) {
        if ui.rect_contains_pointer(ui.max_rect()) {
            self.preview_time = Instant::now();
        }
        if self.preview_time.elapsed().as_millis() > 700 {
            self.page.clear();
            self.hover = None;
            return;
        }
        let pages = self.preview_apps().count().div_ceil(3);
        if pages == 0 {
            self.page.clear();
            return;
        }
        self.preview_page = self.preview_page.min(pages - 1);
        if pages > 1 {
            ui.horizontal(|u| {
                if u.button("‹").clicked() {
                    self.preview_page = (self.preview_page + pages - 1) % pages;
                }
                u.label(format!("{} / {pages}", self.preview_page + 1));
                if u.button("›").clicked() {
                    self.preview_page = (self.preview_page + 1) % pages;
                }
            });
        }
        let mut keep = Vec::new();
        let list = self
            .preview_apps()
            .skip(self.preview_page * 3)
            .take(3)
            .map(|a| (a.handle, a.title.clone()))
            .collect::<Vec<_>>();
        let width = (ui.available_width() - 8. * (list.len() - 1) as f32) / list.len() as f32;
        ui.horizontal(|u| {
            for (h, title) in list {
                u.vertical(|u| {
                    u.set_width(width);
                    u.horizontal(|u| {
                        u.label(short(&title, ((width - 45.) / 8.) as usize));
                        u.with_layout(Layout::right_to_left(Align::Center), |u| {
                            if u.button("×").on_hover_text("Закрыть окно").clicked() {
                                shell::close_window(h);
                                self.page.clear();
                                self.hover = None;
                            }
                        });
                    });
                    let (r, resp) = u.allocate_exact_size(vec2(width, 120.), Sense::click());
                    if resp.clicked() {
                        self.page.clear();
                        self.hover = None;
                        shell::activate(h, HWND::default());
                    }
                    let s = u.ctx().pixels_per_point();
                    let dst = transform * r;
                    let target = windows::Win32::Foundation::RECT {
                        left: (dst.left() * s).round() as _,
                        right: (dst.right() * s).round() as _,
                        top: (dst.top() * s).round() as _,
                        bottom: (dst.bottom() * s).round() as _,
                    };
                    if !self.previews.iter().any(|(a, _)| *a == h)
                        && let Ok(thumb) = shell::Thumbnail::register(self.hwnd, h)
                    {
                        self.previews.push((h, thumb));
                    }
                    if let Some((_, thumb)) = self.previews.iter_mut().find(|(a, _)| *a == h)
                        && thumb.update(target, (opacity * 255.).round() as u8).is_ok()
                    {
                        keep.push(h);
                    } else {
                        text(
                            u,
                            r.center(),
                            &short(&title, 16),
                            13.,
                            u.visuals().text_color(),
                        );
                    }
                });
            }
        });
        self.previews.retain(|(h, _)| keep.contains(h));
    }
    pub(super) fn files(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "Apps" => {
                ui.horizontal(|u| {
                    for (caption, folder) in
                        [("Закрепить файл…", false), ("Закрепить папку…", true)]
                    {
                        if u.button(caption).clicked() {
                            match shell::choose(self.hwnd, folder) {
                                Ok(Some(path)) if shell::local_path(&path) => {
                                    self.pin(path);
                                    self.regroup();
                                    self.save();
                                }
                                Ok(Some(_)) => {
                                    self.err = "Выберите локальный файл или папку".into()
                                }
                                Ok(None) => {}
                                Err(e) => self.err = e.to_string(),
                            }
                        }
                    }
                });
                ui.label("Перетащите ярлык или файл на панель для закрепления.");
                if !self.cfg.hidden_pins.is_empty()
                    && ui.button("Показать скрытые ярлыки Windows").clicked()
                {
                    self.cfg.hidden_pins.clear();
                    self.regroup();
                }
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
                    let path = self.cfg.pins.remove(i);
                    self.cfg.apps.detach(&path);
                    self.regroup();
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
                ui.horizontal(|u| {
                    u.strong(format!("Сегодня  •  {}", self.cfg.recent.len()));
                    if u.button("Очистить").clicked() {
                        self.cfg.recent.clear();
                    }
                });
                let mut remove = None;
                for (i, (path, ts)) in self.cfg.recent.iter().enumerate() {
                    let age = (Local::now().timestamp() - ts).max(0) / 60;
                    ui.horizontal(|ui| {
                        if let Some(icon) = self.icons.get(ui.ctx(), path, false) {
                            ui.image((icon.id(), Vec2::splat(24.)));
                        }
                        if ui.button(stem(path)).clicked() {
                            if let Some(app) = self.apps.iter().find(|a| a.path == *path) {
                                shell::activate(app.handle, HWND::default());
                            } else if shell::local_path(path) && Path::new(path).is_file() {
                                shell::open(path);
                            }
                            self.page.clear();
                        }
                        ui.weak(if age == 0 {
                            "Только что".into()
                        } else if age < 60 {
                            format!("{age} мин назад")
                        } else {
                            format!("{} ч назад", age / 60)
                        });
                        if ui.button("×").clicked() {
                            remove = Some(i)
                        }
                    });
                }
                if let Some(i) = remove {
                    self.cfg.recent.remove(i);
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
                ui.horizontal(|u| {
                    if u.text_edit_singleline(&mut self.cfg.drive).changed() {
                        self.scan = None;
                    }
                    if u.button("Диски").clicked() {
                        shell::open("shell:MyComputerFolder");
                    }
                });
                if let Some((free, total)) = self.storage {
                    ui.add(
                        ProgressBar::new(1. - free as f32 / total as f32).text(format!(
                            "{:.1} из {:.1} ГБ свободно",
                            free as f64 / 1073741824.,
                            total as f64 / 1073741824.
                        )),
                    );
                }
                let local = shell::local_path(&self.cfg.drive);
                ui.horizontal(|u| {
                    if u.add_enabled(local, Button::new("Открыть")).clicked()
                        && Path::new(&self.cfg.drive).is_dir()
                    {
                        shell::open(&self.cfg.drive);
                    }
                    if u.add_enabled(local, Button::new("Крупные файлы и папки"))
                        .clicked()
                    {
                        self.scan = Some(veladock::storage::Scan::start(PathBuf::from(
                            &self.cfg.drive,
                        )));
                    }
                    if u.button("Хранилище Windows").clicked() {
                        shell::open("ms-settings:storagesense");
                    }
                });
                if let Some(scan) = self.scan.as_mut() {
                    scan.update();
                    if !scan.done && ui.button("Идёт подсчёт…  Остановить").clicked()
                    {
                        self.scan = None;
                        return;
                    }
                    if scan.skipped > 0 || scan.largest.iter().any(|i| i.incomplete) {
                        ui.weak(format!("Часть папок недоступна. Пропущено в корне — {}. ≥ означает неполный размер.",scan.skipped));
                    }
                    for item in &scan.largest {
                        let unit = if item.bytes >= 1 << 30 {
                            "ГБ"
                        } else {
                            "МБ"
                        };
                        let amount = item.bytes as f64
                            / if unit == "ГБ" {
                                1073741824.
                            } else {
                                1048576.
                            };
                        ui.horizontal(|u| {
                            u.monospace(format!(
                                "{}{amount:>7.1} {unit}",
                                if item.incomplete { "≥" } else { " " }
                            ));
                            let name = item.path.file_name().unwrap_or_default().to_string_lossy();
                            if item.folder {
                                if u.button(short(&name, 34)).clicked() {
                                    shell::open(&item.path.to_string_lossy());
                                }
                            } else {
                                u.label(short(&name, 36));
                            }
                        });
                    }
                } else {
                    ui.weak("Подсчёт идёт в фоне. Символические ссылки и точки подключения пропускаются.");
                }
            }
            "Search" | "Commands" => self.search(ui, id),
            _ => self.wallpapers(ui),
        }
    }
    pub(super) fn search_field(&mut self, ui: &mut Ui, command: bool, rect: Option<Rect>) {
        let input = if command {
            &mut self.command
        } else {
            &mut self.query
        };
        let edit = TextEdit::singleline(input).hint_text(if command {
            "Команда"
        } else {
            "Поиск или папка"
        });
        let (response, clicked) = if let Some(rect) = rect {
            (
                ui.put(
                    rect,
                    edit.id_salt(("inline", command))
                        .vertical_align(Align::Center),
                ),
                false,
            )
        } else {
            (ui.add(edit), ui.button("Открыть").clicked())
        };
        if clicked || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let q = input.trim();
            if !command && let Some(action) = veladock::search::parse(q) {
                input.clear();
                self.execute(action);
                return;
            }
            if !command && veladock::search::calculate(q).is_some() {
                let q = std::mem::take(input);
                self.go("Smart Search");
                self.smart.query = q;
                return;
            }
            let target = if command {
                self.cfg.commands.get(&q.to_lowercase()).cloned()
            } else {
                veladock::launcher::search_target(q, shell::local_path(q) && Path::new(q).is_dir())
            };
            if target.as_deref().is_some_and(shell::open) {
                input.clear();
                self.page.clear()
            } else {
                if rect.is_some() {
                    self.go(if command { "Commands" } else { "Search" });
                }
                self.err = "Не удалось открыть. Проверьте команду или путь.".into();
            }
        }
    }
    fn search(&mut self, ui: &mut Ui, id: &str) {
        let command = id == "Commands";
        ui.horizontal(|u| self.search_field(u, command, None));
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
                    if u.add_enabled(!self.command.trim().is_empty(), Button::new(stem(path)))
                        .clicked()
                    {
                        self.cfg
                            .commands
                            .insert(self.command.trim().to_lowercase(), path.clone());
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
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.cfg.wall_dir);
            browse(ui, self.hwnd, &mut self.cfg.wall_dir, &mut self.err, true);
        });
        if !shell::local_path(&self.cfg.wall_dir) {
            ui.weak("Выберите локальную папку.");
            return;
        }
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
                let preview = self.icons.get(u.ctx(), &name, true);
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
