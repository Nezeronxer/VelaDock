use super::*;
use crate::screen::{self, Capture};

#[derive(Default)]
pub(super) struct Shot {
    pub(super) path: Option<String>,
    pub(super) until: u64,
    pending: Option<Receiver<Result<String, String>>>,
    text: String,
    initial: u32,
}
fn clipboard_version() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

impl Dock {
    pub(super) fn saved_shot(&mut self, u: &mut Ui) {
        let Some(path) = self.shot.path.as_deref() else {
            return;
        };
        let r = u.max_rect();
        let fg = u.visuals().text_color();
        let mark = r.left_center() + vec2(17., 0.);
        u.painter().circle_filled(mark, 15., GREEN);
        tiles::glyph(u, mark, '\u{e73e}', "✓", 15., Color32::WHITE);
        let label = mark + vec2(25., 0.);
        tiles::line(
            u.painter(),
            label - vec2(0., 9.),
            r.width() - 158.,
            tr("Снимок сохранён"),
            strong(13.),
            fg,
        );
        let name = Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        tiles::line(
            u.painter(),
            label + vec2(0., 9.),
            r.width() - 158.,
            &name,
            FontId::proportional(11.),
            fg.gamma_multiply(0.65),
        );
        let button = Rect::from_center_size(r.right_center() - vec2(69., 0.), vec2(70., 30.));
        if u.put(button, Button::new(tr("Папка")).corner_radius(15))
            .clicked()
        {
            if shell::apps::reveal(path).is_err() {
                self.alert(tr("Файл недоступен"));
            }
            self.dismiss();
        } else if u
            .put(
                Rect::from_center_size(r.right_center() - vec2(13., 0.), Vec2::splat(25.)),
                Button::new("×").frame(false),
            )
            .clicked()
        {
            self.dismiss();
        }
    }

    fn slots(&self, id: &str) -> &'static [usize] {
        veladock::layout::shot_slots(
            id,
            self.layout_has("Recent Screenshots"),
            self.recent.shots().len(),
        )
    }
    pub(super) fn shot_slot(&self, id: &str, x: f32) -> usize {
        let slots = self.slots(id);
        *slots.get((slots.len() as f32 * x) as usize).unwrap_or(&3)
    }
    pub(super) fn shot_tile(&mut self, ui: &Ui, r: Rect, fg: Color32, id: &str, hover: bool) {
        let slots = self.slots(id);
        let w = r.width() / slots.len() as f32;
        let s = r.height() / 52.;
        let p = ui.painter();
        let controls = [
            ('\u{e7fb}', "▣", self.accent(), tr("Экран")),
            ('\u{e8f9}', "▤", rgb(140, 90, 247), tr("Окно")),
            ('\u{e7a8}', "✛", GREEN, tr("Зона")),
            ('\u{e8b7}', "…", fg.gamma_multiply(0.67), tr("Папка")),
        ];
        for (i, &slot) in slots.iter().enumerate() {
            let at = pos2(r.left() + w * (i as f32 + 0.5), r.center().y);
            let hot = hover
                && ui.input(|i| {
                    i.pointer
                        .hover_pos()
                        .is_some_and(|p| (p.x - at.x).abs() < w * 0.5)
                });
            if hot {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let k = effects::tween(
                ui,
                ui.id().with(("shot-action", slot)),
                f32::from(hot),
                0.15,
                veladock::motion::OUT,
            );
            if let Some(&(code, alt, tone, title)) = controls.get(slot) {
                let icon_only = slots.len() == 3;
                let center = at - vec2(0., if icon_only { 0. } else { 6. * s });
                p.circle_filled(
                    center,
                    (0.33 * w).min(16. * s) * (1. + 0.08 * k),
                    tone.gamma_multiply(0.13 + 0.17 * k),
                );
                tiles::glyph(ui, center, code, alt, (14. + 2. * k) * s, tone);
                if !icon_only {
                    text(
                        ui,
                        at + vec2(0., 15. * s),
                        if slots.len() == 1 {
                            tr("Открыть папку снимков")
                        } else {
                            title
                        },
                        9. * s,
                        fg,
                    );
                } else if hot && self.page.is_empty() {
                    ui.interact(
                        Rect::from_center_size(at, Vec2::splat(w)),
                        ui.id().with(("mode", slot)),
                        Sense::hover(),
                    )
                    .on_hover_text(title);
                }
            } else {
                let size = if id == "Recent Screenshots" {
                    vec2(w - 5. * s, 0.77 * r.height())
                } else {
                    vec2(w - 4., w * 0.72)
                };
                let thumb = Rect::from_center_size(at, size * (1. + 0.10 * k));
                if let Some(name) = self.recent.shots().get(slot - 4)
                    && let Some(tex) = self.icons.get(ui.ctx(), name, true)
                {
                    tiles::image_at(ui, tex, thumb, 5. * s);
                } else {
                    p.rect_filled(thumb, 5. * s, fg.gamma_multiply(0.07));
                    tiles::glyph(ui, at, '\u{eb9f}', "▧", 15. * s, fg.gamma_multiply(0.45));
                }
            }
        }
    }

    pub(super) fn shot_menu(&mut self, u: &mut Ui) {
        if let Some(path) = self.shot.path.clone() {
            if u.button(tr("Скопировать текст со снимка")).clicked() {
                self.go(if self.context == "Recent Screenshots" {
                    "Recent Screenshots"
                } else {
                    "Screenshot Capture"
                });
                self.read_shot(path);
            }
            u.separator();
        }
    }
    fn read_shot(&mut self, path: String) {
        self.err.clear();
        self.shot = Shot {
            initial: clipboard_version(),
            path: Some(path.clone()),
            pending: Some(screen::ocr(path)),
            ..Default::default()
        };
    }
    pub(super) fn shots_panel(&mut self, u: &mut Ui) {
        u.horizontal_wrapped(|u| {
            for (label, kind) in [
                (tr("Экран"), Capture::Screen),
                (tr("Окно"), Capture::Window),
                (tr("Область"), Capture::Area),
            ] {
                if u.button(label).clicked() {
                    self.dismiss();
                    self.capture = Some(kind);
                }
            }
            if u.button(tr("Папка")).clicked() {
                let path = screen::folder();
                if std::fs::create_dir_all(&path).is_ok() {
                    shell::open(&path.to_string_lossy());
                }
            }
        });
        if self.recent.shots().is_empty() {
            u.weak(tr("Здесь появятся три последних снимка."));
            return;
        }
        u.horizontal(|u| {
            let width = ((u.available_width() - 16.) / 3.).min(144.);
            for name in self.recent.shots().to_vec() {
                u.vertical(|u| {
                    u.set_width(width);
                    let (r, b) = u.allocate_exact_size(vec2(width, 75.), Sense::click());
                    if let Some(t) = self.icons.get(u.ctx(), &name, true) {
                        let size = t.size_vec2()
                            * (width / t.size_vec2().x).min(r.height() / t.size_vec2().y);
                        u.painter().image(
                            t.id(),
                            Rect::from_center_size(r.center(), size),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                    if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        shell::open(&name);
                    }
                    if self.shot.path.as_ref() == Some(&name) {
                        u.painter().rect_stroke(
                            r,
                            5,
                            Stroke::new(1.5_f32, BLUE),
                            StrokeKind::Outside,
                        );
                    }
                    if u.add_enabled(
                        self.shot.pending.is_none(),
                        Button::new(tr("Скопировать текст")),
                    )
                    .clicked()
                    {
                        self.read_shot(name);
                    }
                });
            }
        });
        if let Some(job) = &self.shot.pending {
            let result = match job.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    u.horizontal(|u| {
                        u.spinner();
                        u.weak(tr("Распознавание на компьютере…"));
                    });
                    u.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(80));
                    return;
                }
                Err(_) => Err(tr("Распознавание недоступно").into()),
                Ok(v) => v,
            };
            self.shot.pending = None;
            match result {
                Ok(t) => {
                    if self.shot.initial == clipboard_version() {
                        u.ctx().copy_text(t.clone());
                        self.alert(tr("Текст скопирован"));
                    } else {
                        self.err = tr(
                            "Буфер обмена изменился. Нажмите «Копировать», чтобы заменить текст.",
                        )
                        .into();
                    }
                    self.shot.text = t;
                }
                Err(e) => self.err = e,
            }
        }
        if !self.shot.text.is_empty() {
            u.separator();
            if u.button(tr("Копировать")).clicked() {
                u.ctx().copy_text(self.shot.text.clone());
                self.err.clear();
                self.alert(tr("Текст скопирован"));
            }
            u.add(
                TextEdit::multiline(&mut self.shot.text)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
        } else {
            u.weak(tr(
                "Распознавание выполняет Windows. Язык зависит от установленных пакетов.",
            ));
            if u.link(tr("Языки Windows")).clicked() {
                shell::open("ms-settings:regionlanguage");
            }
        }
    }
}
