use super::*;
use std::{env, fs, path::PathBuf};

pub(super) fn badge_title(u: &mut Ui, icon: char, color: Color32, title: &str, caption: &str) {
    let fg = u.visuals().text_color();
    let (r, _) = u.allocate_exact_size(vec2(210., 40.), Sense::hover());
    let badge = Rect::from_min_size(r.min, Vec2::splat(40.));
    let alert = color == RED;
    u.painter().rect_filled(
        badge,
        12,
        if alert {
            color.gamma_multiply(0.17)
        } else {
            color
        },
    );
    tiles::glyph(
        u,
        badge.center(),
        icon,
        "•",
        21.,
        if alert { color } else { Color32::WHITE },
    );
    let label = r.left_center() + vec2(50., 0.);
    tiles::line(
        u.painter(),
        label - vec2(0., if caption.is_empty() { 0. } else { 8. }),
        162.,
        title,
        strong(14.),
        fg,
    );
    if !caption.is_empty() {
        tiles::line(
            u.painter(),
            label + vec2(0., 9.),
            160.,
            caption,
            FontId::proportional(11.),
            fg.gamma_multiply(0.64),
        );
    }
}

pub(super) fn browse(
    ui: &mut Ui,
    owner: HWND,
    field: &mut String,
    error: &mut String,
    folder: bool,
) {
    if ui
        .button(if folder {
            tr("Папка…")
        } else {
            tr("Файл…")
        })
        .clicked()
    {
        match shell::choose(owner, folder) {
            Ok(Some(path)) if shell::local_path(&path) => {
                *field = path;
                error.clear();
            }
            Ok(Some(_)) => *error = tr("Выберите путь на локальном диске").into(),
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
        let (send, results) = sync_channel(3);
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

pub(super) struct Preview {
    window: HWND,
    thumb: shell::Thumbnail,
    next: Option<(windows::Win32::Foundation::RECT, u8)>,
    failed: bool,
}

impl Dock {
    pub(super) fn reset_previews(&mut self) {
        for item in &mut self.previews {
            item.next = None;
        }
    }

    pub fn present_previews(&mut self) {
        // Only the last layout pass describes the frame actually presented to Windows.
        self.previews.retain_mut(|item| {
            let Some((target, opacity)) = item.next.take() else {
                return false;
            };
            item.failed = item.thumb.update(target, opacity).is_err();
            true
        });
    }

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
    fn register_preview(&mut self, h: HWND) {
        if !self.previews.iter().any(|item| item.window == h)
            && let Ok(thumb) = shell::Thumbnail::register(self.hwnd, h)
        {
            self.previews.push(Preview {
                window: h,
                thumb,
                next: None,
                failed: false,
            });
        }
    }

    pub fn single_preview_size(&mut self) -> Option<Vec2> {
        let h = {
            let mut apps = self.preview_apps();
            let h = apps.next()?.handle;
            if apps.next().is_some() {
                return None;
            }
            h
        };
        self.register_preview(h);
        let image = self.previews.iter().find(|p| p.window == h && !p.failed)?;
        let (w, h) = image.thumb.fitted_size(260, 168);
        Some(vec2(w as f32 + 2., h as f32 + 2.))
    }

    pub(super) fn preview(&mut self, ui: &mut Ui, transform: emath::TSTransform, opacity: f32) {
        // The icon and the thumbnail share one grace period across the gap.
        if ui.clip_rect().contains(self.frame_pointer) {
            self.preview_left = None;
        } else if self
            .preview_left
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_millis()
            >= 400
        {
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
        let list = self
            .preview_apps()
            .skip(self.preview_page * 3)
            .take(3)
            .map(|a| (a.handle, a.title.clone()))
            .collect::<Vec<_>>();
        let single = pages == 1 && list.len() == 1;
        let height = if single { ui.available_height() } else { 120. };
        let width = (ui.available_width() - 8. * (list.len() - 1) as f32) / list.len() as f32;
        ui.horizontal(|u| {
            for (h, title) in list {
                u.vertical(|u| {
                    u.set_width(width);
                    if !single {
                        u.horizontal(|u| {
                            u.label(short(&title, ((width - 45.) / 8.) as usize));
                            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                                if u.button("×").on_hover_text(tr("Закрыть окно")).clicked()
                                {
                                    shell::close_window(h);
                                    self.page.clear();
                                    self.hover = None;
                                }
                            });
                        });
                    }
                    let (r, resp) = u.allocate_exact_size(vec2(width, height), Sense::click());
                    if resp.middle_clicked() {
                        shell::close_window(h);
                        self.page.clear();
                        self.hover = None;
                    } else if resp.clicked() {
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
                    self.register_preview(h);
                    let available = self
                        .previews
                        .iter_mut()
                        .find(|item| item.window == h)
                        .is_some_and(|item| {
                            item.next = Some((target, (opacity * 255.).round() as u8));
                            !item.failed
                        });
                    if !available {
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
    }
    pub(super) fn bin_panel(&mut self, u: &mut Ui) {
        let empty = self.bin.is_some_and(|(n, _)| n == 0);
        let title = if empty {
            tr("Уже пусто")
        } else {
            tr("Очистить корзину?")
        };
        badge_title(u, '\u{e74d}', RED, title, "");
        u.add_space(7.);
        match self.bin {
            Some((0, _)) => {
                u.weak(tr("Корзина Windows уже пуста."));
            }
            Some((n, bytes)) => {
                u.strong(veladock::local_format!(
                    "Объектов — {n}  ·  {}",
                    "Items — {n}  ·  {}",
                    disk::size(bytes.max(0) as u64)
                ));
                u.label(tr(
                    "После очистки восстановить файлы из корзины будет нельзя.",
                ));
            }
            None => {
                u.weak(tr("Не удалось прочитать содержимое корзины."));
            }
        }
        if u.link(tr("Открыть корзину")).clicked() {
            shell::open("shell:RecycleBinFolder");
            self.dismiss();
            return;
        }
        if !self.err.is_empty() {
            u.colored_label(RED, short(&self.err, 68));
        }
        u.add_space((u.available_height() - 78.).max(0.));
        let width = u.available_width();
        let clear = Button::new(
            RichText::new(tr("Очистить корзину…"))
                .strong()
                .color(Color32::WHITE),
        )
        .fill(rgb(226, 55, 78))
        .corner_radius(10);
        if u.add_enabled_ui(self.bin.is_some_and(|(n, _)| n > 0), |u| {
            u.add_sized([width, 35.], clear)
        })
        .inner
        .clicked()
        {
            match shell::empty_trash(self.hwnd) {
                Ok(()) => {
                    self.bin = shell::trash();
                    self.dismiss();
                }
                Err(e) => self.err = e.to_string(),
            }
        }
        if u.add_sized(
            [width, 35.],
            Button::new(RichText::new(tr("Отмена")).strong()).corner_radius(10),
        )
        .clicked()
        {
            self.dismiss();
        }
    }
    pub(super) fn recent_panel(&mut self, u: &mut Ui) {
        u.horizontal(|u| {
            badge_title(
                u,
                '\u{e81c}',
                rgb(96, 88, 222),
                tr("Недавние приложения"),
                &veladock::local_format!("Сегодня  ·  {}", "Today  ·  {}", self.cfg.recent.len()),
            );
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                if tiles::close(u) {
                    self.dismiss();
                }
                if u.link(tr("Очистить")).clicked() {
                    self.cfg.recent.clear();
                    self.save();
                }
            });
        });
        if !self.err.is_empty() {
            u.colored_label(RED, short(&self.err, 56));
        }
        if self.cfg.recent.is_empty() {
            u.add_space(28.);
            u.vertical_centered(|u| {
                u.weak(tr("Здесь появятся открытые сегодня приложения."));
            });
            return;
        }
        let fg = u.visuals().text_color();
        let mut remove = None;
        let mut launch = None;
        let now = Local::now().timestamp();
        u.spacing_mut().item_spacing.y = 2.;
        ScrollArea::vertical().id_salt("recent-apps").show(u, |u| {
            for (i, (path, when)) in self.cfg.recent.iter().enumerate() {
                let (row, _) =
                    u.allocate_exact_size(vec2(u.available_width(), 44.), Sense::hover());
                if !u.is_rect_visible(row) {
                    continue;
                }
                let mut body = row;
                body.max.x -= 32.;
                let key = Id::new(("recent-app", path));
                let open = u
                    .interact(body, key, Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let del = u
                    .interact(
                        Rect::from_min_max(body.right_top(), row.max),
                        key.with("remove"),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(tr("Убрать из списка"));
                let over = open.hovered() || del.hovered() || open.has_focus() || del.has_focus();
                let k = effects::tween(
                    u,
                    key.with("hover"),
                    f32::from(over),
                    0.14,
                    veladock::motion::OUT,
                );
                u.painter()
                    .rect_filled(row, 9, fg.gamma_multiply(0.033 + 0.05 * k));
                if let Some(icon) = self.icons.get(u.ctx(), path, false) {
                    u.painter().image(
                        icon.id(),
                        Rect::from_center_size(row.left_center() + vec2(22., 0.), Vec2::splat(24.)),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                let name = u.data_mut(|d| {
                    d.get_temp_mut_or_insert_with(key.with("name"), || {
                        shell::apps::description(path).unwrap_or_else(|| stem(path).to_owned())
                    })
                    .clone()
                });
                let left = row.left_center() + vec2(44., 0.);
                tiles::line(
                    u.painter(),
                    left - vec2(0., 8.),
                    row.width() - 78.,
                    &name,
                    strong(13.),
                    fg,
                );
                let age = now.saturating_sub(*when).max(0) / 60;
                let age = match age {
                    0 => tr("Только что").into(),
                    1..60 => veladock::local_format!("{age} мин назад", "{age} min ago"),
                    _ => veladock::local_format!("{} ч назад", "{} h ago", age / 60),
                };
                tiles::line(
                    u.painter(),
                    left + vec2(0., 9.),
                    row.width() - 78.,
                    &age,
                    FontId::proportional(11.),
                    fg.gamma_multiply(0.62),
                );
                tiles::glyph(
                    u,
                    del.rect.center(),
                    '\u{e711}',
                    "×",
                    10.,
                    fg.gamma_multiply(if del.hovered() { 0.95 } else { 0.15 + k * 0.45 }),
                );
                open.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &name));
                del.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        true,
                        veladock::local_format!(
                            "Убрать {name} из списка",
                            "Remove {name} from list"
                        ),
                    )
                });
                if del.clicked() {
                    remove = Some(i);
                }
                if open.on_hover_text(path).clicked() {
                    launch = Some(path.clone());
                }
            }
        });
        if let Some(i) = remove {
            self.cfg.recent.remove(i);
            self.save();
        }
        if let Some(path) = launch {
            if let Some(app) = self
                .apps
                .iter()
                .find(|a| a.path.eq_ignore_ascii_case(&path))
            {
                shell::activate(app.handle, HWND::default());
            } else if !shell::local_path(&path)
                || !Path::new(&path).is_file()
                || !shell::open(&path)
            {
                self.err = tr("Не удалось открыть приложение").into();
                return;
            }
            self.dismiss();
        }
    }
    pub(super) fn files(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "Apps" => {
                ui.horizontal(|u| {
                    for (caption, folder) in [
                        (tr("Закрепить файл…"), false),
                        (tr("Закрепить папку…"), true),
                    ] {
                        if u.button(caption).clicked() {
                            match shell::choose(self.hwnd, folder) {
                                Ok(Some(path)) if shell::local_path(&path) => {
                                    self.pin(path);
                                    self.regroup();
                                    self.save();
                                }
                                Ok(Some(_)) => {
                                    self.err = tr("Выберите локальный файл или папку").into()
                                }
                                Ok(None) => {}
                                Err(e) => self.err = e.to_string(),
                            }
                        }
                    }
                });
                ui.label(tr("Перетащите ярлык или файл на панель для закрепления."));
                if !self.cfg.hidden_pins.is_empty()
                    && ui.button(tr("Показать скрытые ярлыки Windows")).clicked()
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
                        if u.button(tr("Открепить")).clicked() {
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
                            && u.button(tr("Закрепить")).clicked()
                            && !self.cfg.pins.contains(&app.path)
                        {
                            self.cfg.pins.push(app.path.clone())
                        }
                    });
                }
            }
            "Search" | "Commands" => self.search(ui, id),
            _ => {}
        }
    }
    pub(super) fn search_field(&mut self, ui: &mut Ui, command: bool, rect: Option<Rect>) {
        let input = if command {
            &mut self.command
        } else {
            &mut self.query
        };
        let edit = TextEdit::singleline(input).hint_text(if command {
            tr("Команда")
        } else {
            tr("Поиск или папка")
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
            (ui.add(edit), ui.button(tr("Открыть")).clicked())
        };
        if clicked || response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            let q = input.trim();
            if !command
                && let Some(action) = veladock::search::parse(q)
                    .or_else(|| veladock::search::named(q, &self.programs, &self.cfg.profiles))
            {
                input.clear();
                self.execute(action);
                return;
            }
            if !command && let Some(result) = veladock::search::lookup(q) {
                match result {
                    Ok(url) if shell::open(&url) => {
                        input.clear();
                        self.dismiss();
                    }
                    Ok(_) => self.alert(tr("Не удалось открыть поиск")),
                    Err(msg) => self.alert(msg),
                }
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
                self.err = tr("Не удалось открыть. Проверьте команду или путь.").into();
            }
        }
    }
    fn search(&mut self, ui: &mut Ui, id: &str) {
        let command = id == "Commands";
        ui.horizontal(|u| self.search_field(u, command, None));
        if !command {
            return;
        }
        ui.add(TextEdit::singleline(&mut self.edit).hint_text(tr("Фильтр приложений")));
        ui.small(tr(
            "Введите команду выше и выберите приложение для привязки.",
        ));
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
}
