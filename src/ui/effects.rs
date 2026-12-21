use super::*;
use veladock::motion::{Curve, OUT, RISE, Tween};

pub(super) fn enabled(ui: &Ui) -> bool {
    ui.style().animation_time > 0.
}

pub(super) fn tween(ui: &Ui, id: Id, goal: f32, duration: f32, curve: Curve) -> f32 {
    let id = id.with(ui.ctx().viewport_id());
    let duration = if enabled(ui) { duration } else { 0. };
    let time = ui.input(|i| i.time);
    let value = ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(id, || Tween::new(goal))
            .update(time, goal, duration, curve)
    });
    if value != goal {
        ui.ctx().request_repaint();
    }
    value
}

pub(super) trait SwitchUi {
    fn switch(&mut self, on: &mut bool, title: &str) -> Response;
}

pub(super) fn switch_at(
    u: &Ui,
    r: Rect,
    mut response: Response,
    active: &mut bool,
    label: &str,
) -> Response {
    if response.clicked() {
        *active = !*active;
        response.mark_changed();
    }
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::Checkbox, response.enabled(), *active, label)
    });
    if u.is_rect_visible(r) {
        let p = u.painter();
        let k = tween(u, response.id.with("switch"), f32::from(*active), 0.2, OUT);
        let track = u
            .visuals()
            .text_color()
            .gamma_multiply(if response.hovered() { 0.23 } else { 0.16 });
        p.rect_filled(
            r,
            13,
            track.lerp_to_gamma(
                if u.visuals().dark_mode {
                    rgb(47, 207, 92)
                } else {
                    rgb(32, 145, 69)
                },
                k,
            ),
        );
        if response.has_focus() && u.input(|i| !i.pointer.any_down()) {
            p.rect_stroke(
                r.expand(1.5),
                14,
                Stroke::new(1_f32, BLUE),
                StrokeKind::Outside,
            );
        }
        let center = r.left_center() + vec2(13. + 18. * k, 0.);
        p.circle_filled(center + vec2(0., 1.), 11.5, Color32::from_black_alpha(34));
        p.circle_filled(center, 11., Color32::WHITE);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

impl SwitchUi for Ui {
    fn switch(&mut self, on: &mut bool, title: &str) -> Response {
        let fg = self.visuals().text_color();
        let galley = self.painter().layout(
            title.to_owned(),
            FontId::proportional(13.),
            fg,
            (self.available_width() - 52.).max(112.),
        );
        let (r, resp) = self.allocate_exact_size(
            vec2(galley.size().x + 52., galley.size().y.max(26.)),
            Sense::click(),
        );
        let left = r.left_center();
        self.painter()
            .galley(left + vec2(52., -0.5 * galley.size().y), galley, fg);
        let track = Rect::from_center_size(left + vec2(22., 0.), vec2(44., 26.));
        switch_at(self, track, resp, on, title)
    }
}

pub(super) fn around(origin: Pos2, scale: f32, dy: f32) -> emath::TSTransform {
    emath::TSTransform::new(origin.to_vec2() * (1. - scale) + vec2(0., dy), scale)
}

#[derive(Default)]
pub(super) struct Popup {
    last: String,
    time: f64,
    switching: bool,
}

impl Popup {
    pub(super) fn closed(&mut self) {
        self.last.clear();
    }
    pub(super) fn enter(
        &mut self,
        ui: &Ui,
        page: &str,
        rect: Rect,
        top: bool,
    ) -> (emath::TSTransform, f32) {
        let now = ui.input(|i| i.time);
        if self.last != page {
            self.switching = !self.last.is_empty();
            page.clone_into(&mut self.last);
            self.time = now;
        }
        let elapsed = if enabled(ui) {
            (now - self.time) as f32
        } else {
            1.
        };
        let profile = page == "profiles";
        let alert = matches!(page, "recycle" | "empty");
        let (ms, curve) = if self.switching {
            (0.11, OUT)
        } else if profile {
            (0.15, RISE)
        } else if alert {
            (0.19, RISE)
        } else {
            (0.13, OUT)
        };
        let k = curve.at(elapsed / ms);
        if k < 1. {
            ui.ctx().request_repaint();
        }
        if self.switching {
            return (emath::TSTransform::IDENTITY, k);
        }
        let left = 1. - k;
        if alert {
            return (
                around(rect.center(), 1. + 0.04 * left, 0.),
                OUT.at(elapsed / 0.11),
            );
        }
        let sign = if top { -1. } else { 1. };
        let scale = 1. - if profile { 0.03 } else { 0.015 } * left;
        let pivot = if profile && top {
            rect.center_top()
        } else if profile {
            rect.center_bottom()
        } else {
            rect.center()
        };
        (
            around(pivot, scale, 5. * sign * left),
            if profile { RISE.at(elapsed / 0.12) } else { k },
        )
    }
}
