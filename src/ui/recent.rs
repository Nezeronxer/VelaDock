use super::*;
use veladock::storage::{File, Recent, newest};
use windows::Win32::UI::Shell::FOLDERID_Downloads;

#[derive(Default)]
struct Lists {
    downloads: Vec<File>,
    shots: Vec<String>,
    error: String,
}

#[derive(Default)]
pub(super) struct Recents {
    pending: Option<Receiver<Lists>>,
    requested: (bool, Option<Recent>),
    next: u64,
    lists: Lists,
}

impl Recents {
    pub(super) fn height(&self) -> f32 {
        106. + self.lists.downloads.len().clamp(1, 10) as f32 * 37.
    }

    pub(super) fn captured(&mut self, path: std::path::PathBuf) {
        self.pending = None;
        self.lists
            .shots
            .insert(0, path.to_string_lossy().into_owned());
        self.lists.shots.truncate(3);
        self.next = 0;
    }
    pub(super) fn shots(&self) -> &[String] {
        &self.lists.shots
    }
    pub(super) fn refresh(&mut self, now: u64, downloads: bool, all: bool, capture: bool) {
        let shots = if all {
            Some(Recent::Screenshots)
        } else {
            capture.then_some(Recent::Captured)
        };
        if self.requested != (downloads, shots) {
            self.pending = None;
            self.next = 0;
            self.requested = (downloads, shots);
            if !downloads {
                self.lists.downloads.clear();
                self.lists.error.clear();
            }
            if !all {
                self.lists.shots.clear();
            }
        }
        if !downloads && shots.is_none() {
            return;
        }
        if let Some(worker) = &self.pending {
            match worker.try_recv() {
                Ok(data) => self.lists = data,
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => self.lists.error = tr("Не удалось обновить список").into(),
            }
            self.pending = None;
        }
        if now < self.next {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        self.next = now + 6;
        std::thread::spawn(move || {
            let mut lists = Lists::default();
            if downloads {
                match veladock::known_folder(&FOLDERID_Downloads)
                    .map_err(std::io::Error::other)
                    .and_then(|dir| newest(&dir, Recent::Downloads))
                {
                    Ok(files) => lists.downloads = files,
                    Err(e) => lists.error = e.to_string(),
                }
            }
            if let Some(kind) = shots {
                lists.shots = newest(&crate::screen::folder(), kind)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|item| item.path.to_string_lossy().into_owned())
                    .collect();
            }
            let _ = tx.send(lists);
        });
    }
}

fn info(f: &File) -> String {
    let t: chrono::DateTime<Local> = f.modified.into();
    if f.bytes < 1024 {
        return veladock::local_format!("{} • {} Б", "{} • {} B", t.format("%d.%m"), f.bytes);
    }
    let (scale, unit) = if f.bytes >= 1 << 30 {
        (1 << 30, tr("ГБ"))
    } else if f.bytes >= 1 << 20 {
        (1 << 20, tr("МБ"))
    } else {
        (1024, tr("КБ"))
    };
    format!(
        "{} • {:.1} {unit}",
        t.format("%d.%m"),
        f.bytes as f64 / scale as f64
    )
}

impl Dock {
    pub(super) fn download_tile(&self, u: &Ui, r: Rect, fg: Color32) {
        let s = r.height() / 52.;
        let p = u.painter();
        let at = r.left_center() + vec2(27. * s, 0.);
        p.rect_filled(
            Rect::from_center_size(at, Vec2::splat(36. * s)),
            9. * s,
            BLUE,
        );
        tiles::glyph(u, at, '\u{e896}', "↓", 20. * s, Color32::WHITE);
        let x = r.left() + 52. * s;
        let soft = fg.gamma_multiply(0.67);
        let latest = self.recent.lists.downloads.first();
        let name = latest.and_then(|f| f.path.file_name()?.to_str()).unwrap_or(
            if self.recent.lists.error.is_empty() {
                tr("Нет файлов")
            } else {
                tr("Нет доступа")
            },
        );
        let line = |y, label: &str, font, color| {
            tiles::line(
                p,
                pos2(x, at.y + y * s),
                r.right() - x - 6. * s,
                label,
                font,
                color,
            )
        };
        line(-14., tr("ЗАГРУЗКИ"), strong(9. * s), soft);
        line(0., name, strong(12.5 * s), fg);
        if let Some(f) = latest {
            line(14., &info(f), FontId::proportional(10. * s), soft);
        }
    }
    pub(super) fn downloads(&mut self, u: &mut Ui) {
        u.horizontal(|u| {
            if u.button(tr("Открыть папку")).clicked() {
                match veladock::known_folder(&FOLDERID_Downloads) {
                    Ok(dir) if shell::open(&dir.to_string_lossy()) => self.dismiss(),
                    _ => self.err = tr("Не удалось открыть загрузки").into(),
                }
            }
            if u.button(tr("Обновить")).clicked() {
                self.recent.next = 0;
            }
            if self.recent.pending.is_some() {
                u.spinner();
            }
        });
        let data = &self.recent.lists;
        if !data.error.is_empty() {
            u.colored_label(RED, &data.error);
            return;
        }
        if data.downloads.is_empty() && self.recent.pending.is_none() {
            u.weak(tr("Загрузок нет"));
        }
        for f in &data.downloads {
            let Some(name) = f.path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let path = f.path.to_string_lossy();
            let row = u.horizontal(|u| {
                let (rect, b) = u.allocate_exact_size(
                    vec2((u.available_width() - 115.).max(40.), 30.),
                    Sense::click(),
                );
                if b.hovered() {
                    u.painter()
                        .rect_filled(rect, 6, u.visuals().widgets.hovered.weak_bg_fill);
                }
                tiles::line(
                    u.painter(),
                    rect.left_center() + vec2(5., 0.),
                    rect.width() - 10.,
                    name,
                    strong(12.),
                    u.visuals().text_color(),
                );
                u.weak(info(f));
                b.on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(veladock::local_format!(
                        "Показать в Проводнике\n{path}",
                        "Show in Explorer\n{path}"
                    ))
                    .clicked()
            });
            if row.inner {
                if let Err(e) = shell::apps::reveal(&path) {
                    self.err = e.to_string();
                } else {
                    self.dismiss();
                }
                break;
            }
        }
    }
}
