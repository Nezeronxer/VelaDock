use super::*;
use crate::screen::{self, Capture};

#[derive(Default)]
pub(super) struct Shot {
    pub(super) path: Option<String>,
    pending: Option<Receiver<Result<String, String>>>,
    text: String,
    initial: u32,
}
fn clipboard_version() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

impl Dock {
    pub(super) fn shot_menu(&mut self, u: &mut Ui) {
        if let Some(path) = self.shot.path.clone() {
            if u.button("Скопировать текст со снимка").clicked() {
                self.go("Screenshot Capture");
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
                ("Экран", Capture::Screen),
                ("Окно", Capture::Window),
                ("Область", Capture::Area),
            ] {
                if u.button(label).clicked() {
                    self.dismiss();
                    self.capture = Some(kind);
                }
            }
            if u.button("Папка").clicked() {
                let path = screen::folder();
                if std::fs::create_dir_all(&path).is_ok() {
                    shell::open(&path.to_string_lossy());
                }
            }
        });
        if self.shots.is_empty() {
            u.weak("Здесь появятся три последних снимка.");
            return;
        }
        u.horizontal(|u| {
            let width = ((u.available_width() - 16.) / 3.).min(144.);
            for name in self.shots.clone() {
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
                        Button::new("Скопировать текст"),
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
                        u.weak("Распознавание на компьютере…");
                    });
                    u.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(80));
                    return;
                }
                Err(_) => Err("Распознавание недоступно".into()),
                Ok(v) => v,
            };
            self.shot.pending = None;
            match result {
                Ok(t) => {
                    if self.shot.initial == clipboard_version() {
                        u.ctx().copy_text(t.clone());
                        self.alert("Текст скопирован");
                    } else {
                        self.err =
                            "Буфер обмена изменился. Нажмите «Копировать», чтобы заменить текст."
                                .into();
                    }
                    self.shot.text = t;
                }
                Err(e) => self.err = e,
            }
        }
        if !self.shot.text.is_empty() {
            u.separator();
            if u.button("Копировать").clicked() {
                u.ctx().copy_text(self.shot.text.clone());
                self.err.clear();
                self.alert("Текст скопирован");
            }
            u.add(
                TextEdit::multiline(&mut self.shot.text)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
        } else {
            u.weak("Распознавание выполняет Windows. Язык зависит от установленных пакетов.");
            if u.link("Языки Windows").clicked() {
                shell::open("ms-settings:regionlanguage");
            }
        }
    }
}
