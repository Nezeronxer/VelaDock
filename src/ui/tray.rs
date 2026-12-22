use super::*;
use crate::controls::tray::Request;
use veladock::tray::{self, MAX, Pin, SIDE};

#[derive(Default)]
pub(super) struct Tray {
    available: Vec<Pin>,
    textures: HashMap<String, TextureHandle>,
}

impl Tray {
    pub(super) fn set(&mut self, pins: Vec<Pin>, selected: &mut [Pin]) {
        for p in selected {
            if let Some(fresh) = pins.iter().find(|v| v.name == p.name) {
                p.rgb.clone_from(&fresh.rgb);
            }
        }
        self.available = pins;
        self.textures.clear();
    }
}

fn icon<'a>(
    textures: &'a mut HashMap<String, TextureHandle>,
    ctx: &Context,
    pin: &Pin,
) -> &'a TextureHandle {
    textures.entry(pin.name.clone()).or_insert_with(|| {
        ctx.load_texture(
            "tray",
            ColorImage::from_rgb([SIDE, SIDE], &pin.rgb),
            TextureOptions::LINEAR,
        )
    })
}

impl Dock {
    pub(super) fn hit_tray(&mut self, portion: f32, context: bool) -> bool {
        let Some(i) = tray::slot(portion, self.cfg.tray.len()) else {
            return false;
        };
        let title = self.cfg.tray[i].name.clone();
        self.dispatch(Control::Tray, Request::Click(title, context));
        true
    }

    pub(super) fn tray_tile(&mut self, u: &Ui, r: Rect, fg: Color32) {
        let count = self.cfg.tray.len();
        let w = r.width() / (count + 1) as f32;
        for (i, pin) in self.cfg.tray.iter().enumerate() {
            let at = pos2(r.left() + w * (i as f32 + 0.5), r.center().y);
            let hover = u.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| r.contains(p) && (p.x - at.x).abs() < w / 2.)
            });
            let k = effects::tween(
                u,
                u.id().with(("tray", i)),
                f32::from(hover),
                0.15,
                veladock::motion::OUT,
            );
            let b = Rect::from_center_size(at, Vec2::splat((0.65 + 0.1 * k) * w));
            let texture = icon(&mut self.tray_state.textures, u.ctx(), pin);
            tiles::image_at(u, texture, b, 4.);
            if hover {
                u.ctx().set_cursor_icon(CursorIcon::PointingHand);
                u.interact(b, u.id().with(("tip", i)), Sense::hover())
                    .on_hover_text(&pin.name);
            }
        }
        tiles::glyph(
            u,
            r.right_center() - vec2(w * 0.5, 0.),
            if self.cfg.top { '\u{e70d}' } else { '\u{e70e}' },
            "⌃",
            13. * r.height() / 52.,
            fg,
        );
    }

    pub(super) fn tray_options(&mut self, u: &mut Ui) {
        u.weak(tr("Закреплённые значки показываются в ряд. Правая кнопка открывает меню программы. Кнопка обновления заново получает значки из Windows."));
        if u.button(tr("Обновить список из Windows")).clicked() {
            self.dispatch(Control::Tray, Request::Choose);
            return;
        }
        let mut change = None;
        let pins = &self.cfg.tray;
        let choices = &self.tray_state.available;
        for item in choices.iter().chain(
            pins.iter()
                .filter(|p| !choices.iter().any(|v| v.name == p.name)),
        ) {
            let selected = pins.iter().any(|p| p.name == item.name);
            let texture = icon(&mut self.tray_state.textures, u.ctx(), item);
            u.horizontal(|u| {
                u.add(
                    egui::Image::new(texture)
                        .fit_to_exact_size(Vec2::splat(21.))
                        .corner_radius(4),
                );
                let mut on = selected;
                u.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                if u.add_enabled(
                    selected || pins.len() < MAX,
                    Checkbox::new(&mut on, &item.name),
                )
                .on_hover_text(&item.name)
                .changed()
                {
                    change = Some((on, item.clone()));
                }
            });
        }
        if pins.is_empty() && choices.is_empty() {
            u.label(tr(
                "Нет доступных значков. Откройте приложение со значком в трее.",
            ));
        }
        if let Some((on, pin)) = change {
            if on {
                self.cfg.tray.push(pin);
            } else {
                self.cfg.tray.retain(|p| p.name != pin.name);
            }
            self.save();
        }
    }
}
