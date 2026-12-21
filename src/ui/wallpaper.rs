use super::*;
use std::{fs, io::Cursor, path::PathBuf, sync::mpsc};
use veladock::wallpaper::{self, COLLECTIONS, Item, Rotation};
use windows::{Win32::UI::WindowsAndMessaging::*, core::HSTRING};

type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
pub(super) struct Gallery {
    source: Option<usize>,
    page: u16,
    load: Option<Receiver<Result<Batch>>>,
    items: Vec<Item>,
    thumbs: HashMap<usize, TextureHandle>,
    applying: Option<Receiver<Result<String>>>,
    checked: Option<NaiveDate>,
}

enum Batch {
    Items(Vec<Item>),
    Thumb(usize, Option<ColorImage>),
}

fn stock() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join(r"Web\Wallpaper")
}

fn catalog(source: Option<usize>, folder: &str, page: u16) -> Result<Vec<Item>> {
    if let Some(i) = source {
        return net::wallpapers(i, page);
    }
    let dir = if folder.is_empty() {
        stock()
    } else {
        PathBuf::from(folder)
    };
    if !shell::local_path(&dir.to_string_lossy()) {
        return Err("Нужна локальная папка".into());
    }
    let mut photos = wallpaper::local(&dir, folder.is_empty()).map_err(|e| e.to_string())?;
    photos.retain(|item| matches!(item,Item::Local(file) if image::image_dimensions(file).is_ok_and(|(w,h)|w>h && h>0)));
    Ok(photos)
}

fn decode(bytes: &[u8], small: bool) -> Result<image::DynamicImage> {
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return Err("Ожидался PNG или JPEG".into());
    }
    let mut img = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(if small { 12 << 20 } else { 192 << 20 });
    limits.max_image_width = Some(if small { 1280 } else { 8192 });
    limits.max_image_height = limits.max_image_width;
    img.limits(limits);
    img.decode().map_err(|e| e.to_string())
}

fn preview(item: &Item) -> Result<ColorImage> {
    let bytes = net::wallpaper_file(item, true)?;
    let im = decode(&bytes, true)?.thumbnail(252, 150).to_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [im.width() as _, im.height() as _],
        &im,
    ))
}
fn cache() -> PathBuf {
    shell::home().join("Wallpapers")
}

fn apply(item: Item) -> Result<String> {
    let path = item.file(&cache());
    if let Item::Web { .. } = item {
        let bytes = net::wallpaper_file(&item, false)?;
        let image = decode(&bytes, false)?;
        if image.width() <= image.height() {
            return Err("Выберите горизонтальные обои".into());
        }
        fs::create_dir_all(cache()).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("partial");
        fs::write(&tmp, bytes)
            .and_then(|()| fs::rename(&tmp, &path))
            .map_err(|e| e.to_string())?;
    }
    let name = path.to_string_lossy();
    if !shell::local_path(&name) || !path.is_file() {
        return Err("Файл недоступен".into());
    }
    let s = HSTRING::from(name.as_ref());
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(s.as_ptr() as _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|e| e.to_string())?;
    Ok(name.into_owned())
}

fn set_background(job: impl FnOnce() -> Result<Item> + Send + 'static) -> Receiver<Result<String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job().and_then(apply));
    });
    rx
}

fn image_at(u: &Ui, tex: &TextureHandle, r: Rect, radius: f32) {
    let ratio = (tex.aspect_ratio() / r.aspect_ratio()).max(0.01);
    let size = vec2((1. / ratio).min(1.), ratio.min(1.));
    let uv = Rect::from_center_size(pos2(0.5, 0.5), size);
    egui::Image::new(tex)
        .uv(uv)
        .corner_radius(radius)
        .paint_at(u, r);
}

impl Dock {
    pub(super) fn stop_previews(&mut self) {
        self.walls.load = None;
    }
    pub(super) fn wallpaper_open(&mut self) {
        if self.walls.page == 0 {
            self.walls.source = self
                .cfg
                .rotation
                .collection
                .filter(|i| *i < COLLECTIONS.len());
        }
        self.load_wallpapers(self.walls.page.max(1));
    }
    fn load_wallpapers(&mut self, page: u16) {
        let source = self.walls.source;
        let folder = self.cfg.wall_dir.clone();
        let (tx, rx) = mpsc::sync_channel(4);
        self.walls.load = Some(rx);
        self.walls.items.clear();
        self.walls.thumbs.clear();
        self.walls.page = page;
        self.err.clear();
        std::thread::spawn(move || {
            let items = match catalog(source, &folder, page) {
                Ok(v) => v,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            if tx.send(Ok(Batch::Items(items.clone()))).is_err() || source.is_none() {
                return;
            }
            for (i, item) in items.iter().enumerate() {
                if tx.send(Ok(Batch::Thumb(i, preview(item).ok()))).is_err() {
                    break;
                }
            }
        });
    }

    pub(super) fn wallpaper_tick(&mut self, today: NaiveDate) {
        if let Some(job) = &self.walls.applying {
            let result = match job.try_recv() {
                Ok(done) => done,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("Обои недоступны".into()),
            };
            self.walls.applying = None;
            match result {
                Ok(path) => {
                    self.cfg.rotation.current = path;
                    self.cfg.rotation.last = Some(today);
                    self.save();
                }
                Err(e) if self.page == "Wallpaper Gallery" => self.err = e,
                Err(e) => self.alert(&short(&e, 25)),
            }
            return;
        }
        if self.walls.checked == Some(today)
            || !self.cfg.rotation.due(today)
            || !self.layout_has("Wallpaper Gallery")
        {
            return;
        }
        self.walls.checked = Some(today);
        let cfg = self.cfg.rotation.clone();
        self.walls.applying = Some(set_background(move || {
            let list = catalog(cfg.source(today), &cfg.folder, 1)?;
            if list.is_empty() {
                return Err("Нет обоев для смены".into());
            }
            let i = list
                .iter()
                .position(|p| p.file(&cache()) == Path::new(&cfg.current))
                .map_or(0, |n| (n + 1) % list.len());
            Ok(list[i].clone())
        }));
    }

    pub(super) fn wallpaper_tile(&mut self, u: &Ui, r: Rect) {
        let s = r.height() / 52.;
        let path = &self.cfg.rotation.current;
        if !path.is_empty()
            && let Some(image) = self.icons.get(u.ctx(), path, true)
        {
            image_at(u, image, r.shrink(1.5 * s), self.cfg.style.radius as f32);
        } else {
            let at = r.center();
            u.painter()
                .rect_filled(Rect::from_center_size(at, vec2(36., 32.) * s), 8. * s, BLUE);
            tiles::glyph(u, at, '\u{e8b9}', "▨", 20. * s, Color32::WHITE);
        }
    }

    pub(super) fn wallpapers(&mut self, u: &mut Ui) {
        if let Some(rx) = &self.walls.load {
            loop {
                match rx.try_recv() {
                    Ok(Ok(Batch::Items(v))) => self.walls.items = v,
                    Ok(Ok(Batch::Thumb(_, None))) => {}
                    Ok(Ok(Batch::Thumb(i, Some(im)))) => {
                        self.walls.thumbs.insert(
                            i,
                            u.ctx()
                                .load_texture(format!("wall-{i}"), im, TextureOptions::LINEAR),
                        );
                    }
                    Ok(Err(e)) => self.err = e,
                    Err(mpsc::TryRecvError::Empty) => {
                        u.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(65));
                        break;
                    }
                    Err(_) => {
                        self.walls.load = None;
                        break;
                    }
                }
            }
        }
        let online = self.walls.source.is_some();
        if !self.err.is_empty() {
            u.colored_label(Color32::LIGHT_RED, &self.err);
        }
        u.horizontal_wrapped(|u| {
            if u.selectable_label(!online && self.cfg.wall_dir.is_empty(), "Windows")
                .clicked()
            {
                self.walls.source = None;
                self.cfg.wall_dir.clear();
                self.load_wallpapers(1);
            }
            if u.selectable_label(!online && !self.cfg.wall_dir.is_empty(), "Моя папка…")
                .clicked()
            {
                match shell::choose(self.hwnd, true) {
                    Ok(Some(dir)) if shell::local_path(&dir) => {
                        self.cfg.wall_dir = dir;
                        self.walls.source = None;
                        self.load_wallpapers(1);
                    }
                    Ok(None) => {}
                    _ => self.err = "Выберите папку на этом компьютере".into(),
                }
            }
            for (i, (name, _)) in COLLECTIONS.iter().enumerate() {
                if u.selectable_label(self.walls.source == Some(i), *name)
                    .on_hover_text("Онлайн • Wallhaven")
                    .clicked()
                {
                    self.walls.source = Some(i);
                    self.load_wallpapers(1);
                }
            }
        });
        u.horizontal_wrapped(|u| {
            let rotation = &self.cfg.rotation;
            if rotation.days > 0 {
                let source = match rotation.collection {
                    Some(_) if rotation.all => "Все темы",
                    Some(i) => COLLECTIONS.get(i).map_or("—", |c| c.0),
                    None if rotation.folder.is_empty() => "Windows",
                    None => "Моя папка",
                };
                u.weak(format!("Смена • {source}"));
            } else {
                u.weak("Смена обоев");
            }
            for (days, label) in [(0, "Вручную"), (1, "Каждый день"), (7, "Раз в неделю")]
            {
                let current = self.cfg.rotation.days == days
                    && (days == 0
                        || ((self.cfg.rotation.collection == self.walls.source
                            || online && self.cfg.rotation.all)
                            && (self.walls.source.is_some()
                                || self.cfg.rotation.folder == self.cfg.wall_dir)));
                if u.selectable_label(current, label)
                    .on_hover_text("В выбранной подборке, пока виджет на панели")
                    .clicked()
                {
                    self.cfg.rotation = Rotation {
                        days,
                        last: Some(Local::now().date_naive()),
                        collection: self.walls.source,
                        all: online && days > 0 && self.cfg.rotation.all,
                        folder: self.cfg.wall_dir.clone(),
                        current: self.cfg.rotation.current.clone(),
                    };
                    self.save();
                }
            }
            if online
                && self.cfg.rotation.collection.is_some()
                && self.cfg.rotation.days > 0
                && u.checkbox(&mut self.cfg.rotation.all, "Все темы").changed()
            {
                self.cfg.rotation.collection = self.walls.source;
                self.save();
            }
            if self.walls.applying.is_some() {
                u.spinner();
                u.weak("Применяю…");
            }
            if self.walls.source.is_some() {
                u.separator();
                let page = self.walls.page;
                if u.add_enabled(page > 1, Button::new("‹")).clicked() {
                    self.load_wallpapers(page - 1);
                }
                u.label(page.to_string());
                if u.add_enabled(page < 100, Button::new("›")).clicked() {
                    self.load_wallpapers(page + 1);
                }
                if u.link("Wallhaven").clicked() {
                    shell::open("https://wallhaven.cc/");
                }
                u.menu_button("Ключ…", |u| {
                    u.label("Необязательный ключ Wallhaven");
                    u.add(TextEdit::singleline(&mut self.token).password(true));
                    if u.button("Сохранить").clicked() {
                        match net::save_key("Wallhaven", self.token.trim()) {
                            Ok(()) => {
                                self.token.clear();
                                self.load_wallpapers(1);
                                u.close();
                            }
                            Err(e) => self.err = e.to_string(),
                        }
                    }
                });
            }
        });
        if self.walls.items.is_empty() {
            if self.walls.load.is_some() {
                u.spinner();
            } else if self.err.is_empty() {
                u.weak("Горизонтальные изображения не найдены");
            }
            return;
        }
        ScrollArea::vertical()
            .id_salt(("wall-grid", self.walls.source, self.walls.page))
            .show(u, |u| {
                let w = (u.available_width() - 4. * u.spacing().item_spacing.x) / 5.;
                let active = Path::new(&self.cfg.rotation.current);
                let root = cache();
                for (row, items) in self.walls.items.chunks(5).enumerate() {
                    u.horizontal(|u| {
                        for (column, item) in items.iter().enumerate() {
                            let (r, resp) =
                                u.allocate_exact_size(vec2(w, w * 9. / 16.), Sense::click());
                            if !u.is_rect_visible(r) {
                                continue;
                            }
                            let i = row * 5 + column;
                            let tex = match item {
                                Item::Local(name) => self.icons.get(u.ctx(), name, true),
                                Item::Web { .. } => self.walls.thumbs.get(&i),
                            };
                            let hover = effects::tween(
                                u,
                                u.id().with(i),
                                f32::from(resp.hovered()),
                                0.15,
                                veladock::motion::OUT,
                            );
                            let r = r.shrink(2. - 2. * hover);
                            if let Some(img) = tex {
                                image_at(u, img, r, 14.);
                            } else {
                                u.painter().rect_filled(
                                    r,
                                    14,
                                    Color32::from_gray(130).gamma_multiply(0.23),
                                );
                                if let Item::Web { .. } = item
                                    && self.walls.load.is_none()
                                {
                                    text(
                                        u,
                                        r.center(),
                                        "Нет превью",
                                        12.,
                                        u.visuals().text_color(),
                                    );
                                }
                            }
                            if item.file(&root) == active {
                                let pt = r.right_top() + vec2(-16., 16.);
                                u.painter().circle_filled(pt, 10., BLUE);
                                text(u, pt, "✓", 13., Color32::WHITE);
                            }
                            if resp.clicked() && self.walls.applying.is_none() {
                                self.err.clear();
                                let item = item.clone();
                                if self.cfg.rotation.days == 0 {
                                    self.cfg.rotation.collection = self.walls.source;
                                }
                                self.walls.applying = Some(set_background(move || Ok(item)));
                            }
                            if let Item::Web { id, .. } = item
                                && resp.secondary_clicked()
                            {
                                shell::open(&format!("https://wallhaven.cc/w/{id}"));
                            }
                            resp.on_hover_cursor(CursorIcon::PointingHand);
                        }
                    });
                }
            });
    }
}
