use super::*;
use veladock::motion::{Curve, OUT, RISE};

pub(super) fn query(u: &mut Ui, value: &mut String, hint: &str) -> Response {
    let fg = u.visuals().text_color();
    let (r, _) = u.allocate_exact_size(vec2(u.available_width(), 32.), Sense::hover());
    u.painter().rect_filled(r, 10, fg.gamma_multiply(0.054));
    glyph(
        u,
        r.left_center() + vec2(16., 0.),
        '\u{e721}',
        "?",
        13.,
        fg.gamma_multiply(0.65),
    );
    let field = Rect::from_min_max(r.min + vec2(30., 0.), r.max - vec2(6., 0.));
    let resp = u.put(
        field,
        TextEdit::singleline(value)
            .hint_text(hint)
            .frame(false)
            .char_limit(64)
            .vertical_align(Align::Center)
            .desired_width(field.width()),
    );
    if !resp.has_focus() && u.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
        resp.request_focus();
    }
    resp
}

pub(super) fn close(u: &mut Ui) -> bool {
    let (r, response) = u.allocate_exact_size(Vec2::splat(28.), Sense::click());
    let response = response
        .on_hover_text(tr("Закрыть"))
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tr("Закрыть")));
    let fg = u.visuals().text_color();
    if response.hovered() || response.has_focus() {
        u.painter()
            .circle_filled(r.center(), 14., fg.gamma_multiply(0.09));
    }
    glyph(u, r.center(), '\u{e711}', "×", 11., fg.gamma_multiply(0.68));
    response.clicked()
}

pub(super) fn image_at(u: &Ui, tex: &TextureHandle, r: Rect, radius: f32) {
    let ratio = (tex.aspect_ratio() / r.aspect_ratio()).max(0.01);
    let size = vec2((1. / ratio).min(1.), ratio.min(1.));
    let uv = Rect::from_center_size(pos2(0.5, 0.5), size);
    egui::Image::new(tex)
        .uv(uv)
        .corner_radius(radius)
        .paint_at(u, r);
}

pub(super) fn line(p: &Painter, at: Pos2, width: f32, label: &str, font: FontId, fg: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(short(label, 128), font, fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.));
    let galley = p.layout_job(job);
    p.galley(at - vec2(0., galley.size().y / 2.), galley, fg);
}

pub(super) fn note(u: &Ui, r: Rect, raw: &str, fg: Color32) {
    let s = r.height() / 52.;
    let p = u.painter();
    let c = r.left_center() + vec2(24., 0.) * s;
    let pad = Rect::from_center_size(c, Vec2::splat(34. * s));
    p.rect_filled(pad, 8. * s, rgb(250, 249, 246));
    p.rect_filled(
        Rect::from_min_size(pad.min, vec2(34., 9.) * s),
        CornerRadius {
            nw: (8. * s) as u8,
            ne: (8. * s) as u8,
            ..Default::default()
        },
        rgb(255, 199, 18),
    );
    for dy in [-1., 6., 13.] {
        p.hline(
            pad.x_range().shrink(2. * s),
            c.y + dy * s,
            Stroke::new(s, rgb(231, 227, 218)),
        );
    }
    let mut lines = raw.lines().map(str::trim).filter(|s| !s.is_empty());
    let x = c.x + 25. * s;
    let w = r.right() - x - 24. * s;
    line(
        p,
        pos2(x, c.y - 9. * s),
        w,
        lines.next().unwrap_or(tr("Заметки")),
        strong(11.5 * s),
        fg,
    );
    let body = lines.next().unwrap_or(tr("Новая заметка"));
    line(
        p,
        pos2(x, c.y + 7. * s),
        w,
        body,
        FontId::proportional(10. * s),
        fg.gamma_multiply(0.7),
    );
    glyph(
        u,
        r.right_center() - vec2(14., 0.) * s,
        '\u{e70b}',
        "✎",
        12. * s,
        fg,
    );
}

pub(super) fn calendar(
    u: &Ui,
    r: Rect,
    date: NaiveDate,
    next: Option<(String, &str)>,
    fg: Color32,
) {
    let s = r.height() / 52.;
    let p = u.painter();
    let c = r.left_center() + vec2(23., 0.) * s;
    p.rect_filled(
        Rect::from_center_size(c, Vec2::splat(32. * s)),
        8. * s,
        fg.gamma_multiply(0.06),
    );
    p.text(
        c - vec2(0., 8.) * s,
        Align2::CENTER_CENTER,
        clocks::week()[date.weekday().num_days_from_monday() as usize].to_uppercase(),
        strong(8. * s),
        RED,
    );
    p.text(
        c + vec2(0., 4.) * s,
        Align2::CENTER_CENTER,
        date.day(),
        strong(15. * s),
        fg,
    );
    let (when, name) =
        next.unwrap_or_else(|| (date.format("%d.%m.%Y").to_string(), tr("Нет событий")));
    let at = c + vec2(23., 0.) * s;
    let w = r.right() - at.x - 8. * s;
    glyph(u, at + vec2(6., -8.) * s, '\u{e787}', "▤", 11. * s, BLUE);
    line(
        p,
        at + vec2(17., -8.) * s,
        w - 17. * s,
        name,
        strong(11. * s),
        fg,
    );
    line(
        p,
        at + vec2(0., 8.) * s,
        w,
        &when,
        FontId::proportional(10. * s),
        fg.gamma_multiply(0.68),
    );
}

pub(super) fn screen_time(
    u: &Ui,
    r: Rect,
    day: Option<&veladock::Day>,
    fg: Color32,
    accent: Color32,
) {
    let s = r.height() / 52.;
    let p = u.painter();
    let c = r.left_center() + vec2(21., 0.) * s;
    p.rect_filled(
        Rect::from_center_size(c, vec2(12., 26.) * s),
        4. * s,
        rgb(81, 163, 247),
    );
    p.rect_filled(Rect::from_center_size(c, vec2(18., 19.) * s), 5. * s, BLUE);
    p.line_segment(
        [c - vec2(0., 5.) * s, c],
        Stroke::new(1.3 * s, Color32::WHITE),
    );
    p.line_segment(
        [c, c + vec2(3., 2.) * s],
        Stroke::new(1.3 * s, Color32::WHITE),
    );
    let total = day.map_or(0, |d| d.total());
    let x = c.x + 18. * s;
    p.text(
        pos2(x, c.y - 9. * s),
        Align2::LEFT_CENTER,
        tr("Экранное время"),
        FontId::proportional(9. * s),
        fg.gamma_multiply(0.7),
    );
    let reading = veladock::local_format!("{} ч {} м", "{} h {} m", total / 3600, total / 60 % 60);
    line(
        p,
        pos2(x, c.y + 8. * s),
        r.right() - x - 49. * s,
        &reading,
        strong(15. * s),
        fg,
    );
    let chart = Rect::from_center_size(r.right_center() - vec2(28., 0.) * s, vec2(40., 24.) * s);
    productivity::bars(
        u,
        chart,
        &day.map_or([0; 24], |d| d.hours.map(u64::from)),
        accent,
    );
}

pub(super) fn storage(u: &Ui, r: Rect, free: u64, total: u64, fg: Color32) {
    let s = r.height() / 52.;
    let p = u.painter();
    let free = free.min(total);
    let used = 1. - free as f32 / total.max(1) as f32;
    let at = r.left_center() + vec2(15., -8.) * s;
    let value = if free >= 1 << 40 {
        veladock::local_format!("{:.1} ТБ", "{:.1} TB", free as f64 / (1_u64 << 40) as f64)
    } else if free >= 1 << 30 {
        veladock::local_format!("{:.0} ГБ", "{:.0} GB", free as f64 / 1073741824.)
    } else {
        veladock::local_format!("{:.0} МБ", "{:.0} MB", free as f64 / 1048576.)
    };
    let size = p.text(at, Align2::LEFT_CENTER, value, strong(17. * s), fg);
    let next = size.right_center() + vec2(5., 0.) * s;
    line(
        p,
        next,
        r.right() - next.x - 6. * s,
        tr("свободно"),
        FontId::proportional(11. * s),
        fg.gamma_multiply(0.7),
    );
    let bar = Rect::from_center_size(
        r.center() + vec2(0., 11.) * s,
        vec2(r.width() - 30. * s, 6. * s),
    );
    level(
        u,
        bar,
        used,
        fg.gamma_multiply(0.13),
        if used > 0.85 {
            RED
        } else if used > 0.7 {
            rgb(255, 154, 38)
        } else {
            BLUE
        },
    );
}

impl Dock {
    pub(super) fn process_tile(&mut self, u: &Ui, r: Rect, fg: Color32, cpu: bool) {
        let s = r.height() / 52.;
        let p = u.painter();
        let rows = if cpu {
            &self.m.top_cpu
        } else {
            &self.m.top_ram
        }
        .clone();
        for (i, (name, n)) in rows.into_iter().enumerate() {
            let y = r.top() + (10. + 16. * i as f32) * s;
            let square = Rect::from_center_size(pos2(r.left() + 12. * s, y), Vec2::splat(11. * s));
            let path = self
                .apps
                .iter()
                .find(|a| {
                    a.path
                        .rsplit('\\')
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case(&name))
                })
                .map(|a| a.path.clone());
            if !path.is_some_and(|path| self.icon_at(u, &path, square)) {
                let color = [BLUE, rgb(79, 171, 232), rgb(64, 190, 117)][i.min(2)];
                p.rect_filled(square, 2.5 * s, color);
            }
            let value = if cpu {
                if n.fract() < 0.05 {
                    format!("{n:.0}%")
                } else {
                    format!("{n:.1}%")
                }
            } else if n > 1023. {
                veladock::local_format!("{:.1} ГБ", "{:.1} GB", n / 1024.)
            } else {
                veladock::local_format!("{n:.0} МБ", "{n:.0} MB")
            };
            let bounds = p.text(
                pos2(r.right() - 7. * s, y),
                Align2::RIGHT_CENTER,
                value,
                strong(10.5 * s),
                fg,
            );
            let x = r.left() + 22. * s;
            line(
                p,
                pos2(x, y),
                bounds.left() - x - 5. * s,
                stem(&name),
                FontId::proportional(10.5 * s),
                fg,
            );
        }
    }
}

/// Use the Windows version of each symbol, with a text fallback for minimal installs.
pub(super) fn glyph(u: &Ui, at: Pos2, code: char, fallback: &str, size: f32, fg: Color32) {
    let font = FontId::new(size, FontFamily::Name("icons".into()));
    if u.fonts(|f| f.has_glyph(&font, code)) {
        u.painter().text(at, Align2::CENTER_CENTER, code, font, fg);
    } else {
        text(
            u,
            at,
            fallback,
            if fallback.len() > 1 {
                size * 0.75
            } else {
                size
            },
            fg,
        );
    }
}

pub(super) fn meter(u: &Ui, r: Rect, ram: bool, level: f32, fg: Color32, accent: Color32) {
    let p = u.painter();
    let c = r.center();
    let s = r.height() / 52.;
    let value = effects::tween(u, u.id().with(("load", ram)), level, 0.25, OUT);
    arc(u, c, s * 18.5, 1., fg.gamma_multiply(0.13));
    arc(u, c, s * 18.5, value / 100., accent);
    let chip = c - vec2(0., 6.5) * s;
    let stroke = Stroke::new(s, fg);
    if ram {
        p.rect_filled(Rect::from_center_size(chip, vec2(14., 7.) * s), s, fg);
        for i in -3..=3 {
            let at = chip + vec2(2. * i as f32, 4.) * s;
            p.line_segment([at, at + vec2(0., s)], stroke);
        }
    } else {
        p.rect_stroke(
            Rect::from_center_size(chip, Vec2::splat(9. * s)),
            2. * s,
            stroke,
            StrokeKind::Inside,
        );
        for i in [-2., 0., 2.] {
            for side in [-1., 1.] {
                let at = chip + vec2(i, 4.5 * side) * s;
                p.line_segment([at, at + vec2(0., 1.4 * side * s)], stroke);
                let at = chip + vec2(4.5 * side, i) * s;
                p.line_segment([at, at + vec2(1.4 * side * s, 0.)], stroke);
            }
        }
    }
    p.text(
        c + vec2(0., 6.7) * s,
        Align2::CENTER_CENTER,
        format!("{level:.0}"),
        strong(12. * s),
        fg,
    );
}

pub(super) fn level(u: &Ui, r: Rect, v: f32, track: Color32, fill: Color32) {
    u.painter().rect_filled(r, r.height() * 0.5, track);
    if v > 0. {
        let mut p = u.painter().clone();
        p.set_clip_rect(p.clip_rect().intersect(Rect::from_min_size(
            r.min,
            vec2(r.width() * v.min(1.), r.height()),
        )));
        p.rect_filled(r, r.height() * 0.5, fill);
    }
}

pub(super) fn language(u: &Ui, at: Pos2, name: &str, s: f32, fg: Color32) {
    let now = u.input(|i| i.time);
    let key = Id::new(("locale", u.ctx().viewport_id()));
    let since = u.data_mut(|d| {
        let last = d.get_temp_mut_or_insert_with(key, || (name.to_string(), now - 1.));
        if last.0 != name {
            name.clone_into(&mut last.0);
            last.1 = now;
        }
        (now - last.1) as f32
    });
    let k = if effects::enabled(u) {
        Curve(0.2, 0.8, 0.2, 1.).at(since / 0.2)
    } else {
        1.
    };
    if k < 1. {
        u.ctx().request_repaint();
    }
    u.painter().text(
        at + vec2(0., 5. * s * (1. - k)),
        Align2::CENTER_CENTER,
        name,
        strong(14. * s),
        fg.gamma_multiply(k),
    );
}

pub(super) fn theme(u: &Ui, at: Pos2, light: bool, s: f32, fg: Color32) {
    let k = effects::tween(u, u.id().with("theme"), f32::from(!light), 0.2, RISE);
    let p = u.painter();
    p.rect_filled(
        Rect::from_center_size(at, vec2(45., 24.) * s),
        12. * s,
        fg.gamma_multiply(0.10),
    );
    p.circle_filled(at + vec2((k - 0.5) * 21. * s, 0.), 10. * s, Color32::WHITE);
    for (i, (code, alt)) in [('\u{e706}', "☀"), ('\u{e708}', "☾")]
        .into_iter()
        .enumerate()
    {
        let d = (i as f32 - k).abs();
        let ink = if d < 0.5 {
            rgb(20, 22, 29)
        } else {
            fg.gamma_multiply(0.58)
        };
        glyph(
            u,
            at + vec2((i as f32 - 0.5) * 21. * s, 0.),
            code,
            alt,
            12. * s,
            ink,
        );
    }
}

pub(super) fn sound(u: &Ui, r: Rect, fg: Color32, m: &Metrics) {
    let s = r.height() / 52.;
    let p = u.painter();
    for (i, (code, fallback, muted)) in [
        ('\u{e720}', "Mic", m.mic_muted),
        ('\u{e7f6}', "♪", m.volume.map(|_| m.muted)),
    ]
    .into_iter()
    .enumerate()
    {
        let at = r.center() + vec2((i as f32 - 0.5) * r.width() * 0.44, 0.);
        let k = effects::tween(
            u,
            u.id().with(("mute", i)),
            f32::from(muted == Some(true)),
            0.16,
            OUT,
        );
        p.circle_filled(at, 19. * s, fg.gamma_multiply(0.075));
        if k > 0. {
            p.circle_filled(at, 19. * s, RED.gamma_multiply(0.16 * k));
        }
        let ink = match muted {
            None => fg.gamma_multiply(0.4),
            Some(true) => RED,
            _ => fg,
        };
        glyph(u, at, code, fallback, 17. * s, ink);
        if k > 0. {
            let d = vec2(9., -9.) * s * k;
            p.line_segment([at - d, at + d], Stroke::new(2. * s, RED));
        }
    }
}

impl Dock {
    pub(super) fn paint_switches(&mut self, u: &Ui, r: Rect, fg: Color32, accent: Color32) {
        use veladock::quick::*;
        let s = r.height() / 52.;
        let buttons = self.buttons();
        let tab = (self.page == "Quick Toggles").then_some(self.radio_tab);
        let busy = self.updating.is_some();
        let time = u.input(|i| i.time);
        if buttons.is_empty() {
            text(u, r.center(), "+", 18. * s, fg);
            return;
        }
        let live = self.page != "widgets" || self.cfg.layout.iter().any(|k| k == "Quick Toggles");
        let w = r.width() / width(&buttons);
        let row = &mut self.switches.row;
        if row.layout(
            time,
            buttons.iter().map(|&k| (LABELS[k], w * units(k))),
            live && self.animate,
        ) {
            u.ctx().request_repaint();
        }
        let departed = row.departing(time);
        for (i, slot) in buttons
            .into_iter()
            .filter_map(|i| Some((i, row.position(LABELS[i], time)?)))
            .chain(
                departed
                    .iter()
                    .filter_map(|(n, v)| Some((LABELS.iter().position(|k| k == n)?, *v))),
            )
        {
            let (code, alt) = match i {
                WIFI => ('\u{e701}', "Wi"),
                BLUETOOTH => ('\u{e702}', "BT"),
                HOTSPOT => ('\u{e704}', "◎"),
                FLIGHT => ('\u{e709}', "✈"),
                ETHERNET => ('\u{e839}', "LAN"),
                SAVER => ('\u{ec0a}', "♧"),
                QUIET => ('\u{e708}', "☾"),
                MIC => ('\u{e720}', "Mic"),
                CAMERA => ('\u{e722}', "Cam"),
                AWAKE => ('\u{e706}', "☀"),
                DESKTOP => ('\u{e80a}', "▦"),
                DISPLAY => ('\u{e7f4}', "◐"),
                _ => ('\u{e898}', "⏏"),
            };
            let selected = match i {
                WIFI | BLUETOOTH => self.switches.live.wireless[i].iter().any(|(_, on)| *on),
                HOTSPOT => self.switches.live.hotspot == Some(true),
                ETHERNET => self.switches.live.ethernet.iter().any(|(_, on)| *on),
                SAVER => self.saver,
                MIC => self.m.mic_muted == Some(false),
                CAMERA => self.switches.live.camera == Some(true),
                AWAKE => self.switches.awake,
                DESKTOP => self.switches.live.icons == Some(true),
                DISPLAY => self.night.is_some(),
                _ => false,
            };
            let wide = wide(i);
            let width = slot.width;
            let at = pos2(r.left() + slot.x + 0.5 * width, r.center().y);
            let size = (0.5 + 0.5 * slot.opacity).max(0.);
            let b = Rect::from_center_size(at, vec2((width - 4. * s).max(1.), 28. * s) * size);
            let mut p = u.painter().clone();
            p.multiply_opacity(slot.opacity);
            if u.input(|i| i.pointer.hover_pos().is_some_and(|pt| b.contains(pt)))
                && self.page != "widgets"
            {
                p.rect_filled(b, 14. * s, fg.gamma_multiply(0.08));
            }
            let k = effects::tween(
                u,
                u.id().with(("radio", i)),
                f32::from(tab == Some(i) || selected),
                0.16,
                OUT,
            );
            p.rect_filled(b, 14. * s, fg.gamma_multiply(0.07));
            if k > 0. {
                p.rect_filled(b, 14. * s, accent.gamma_multiply(0.12 * k));
                p.rect_stroke(
                    b,
                    14. * s,
                    Stroke::new(s, accent.gamma_multiply(k)),
                    StrokeKind::Inside,
                );
            }
            let ink = if selected || tab == Some(i) {
                accent
            } else {
                fg
            }
            .gamma_multiply(slot.opacity);
            let pos = if wide {
                at - vec2(width * 0.18, 0.)
            } else {
                at
            };
            let connecting = self.radio_tab == i && busy && i == 0 && effects::enabled(u);
            if i == EJECT {
                p.add(Shape::convex_polygon(
                    vec![
                        pos + vec2(-6., 2.) * s,
                        pos + vec2(0., -5.) * s,
                        pos + vec2(6., 2.) * s,
                    ],
                    ink,
                    Stroke::NONE,
                ));
                p.line_segment(
                    [pos + vec2(-5., 5.) * s, pos + vec2(5., 5.) * s],
                    Stroke::new(1.7 * s, ink),
                );
            } else if connecting {
                let t = u.input(|i| i.time as f32);
                for n in 0..3 {
                    let phase = (t - n as f32 * 0.22).rem_euclid(1.3) / 1.3;
                    let a = 0.24 + 0.76 * (phase * std::f32::consts::PI).sin().powi(2);
                    let points = (0..=12)
                        .map(|j| {
                            pos + vec2(0., 4.) * s
                                + Vec2::angled(
                                    (j as f32 / 12. - 0.5) * 1.75 - std::f32::consts::FRAC_PI_2,
                                ) * (2. + 3. * n as f32)
                                    * s
                        })
                        .collect();
                    p.add(Shape::line(
                        points,
                        Stroke::new(1.8 * s, ink.gamma_multiply(a)),
                    ));
                }
                u.ctx().request_repaint();
            } else {
                glyph(u, pos, code, alt, 13. * s, ink);
                if i == MIC && self.m.mic_muted == Some(true)
                    || i == CAMERA && self.switches.live.camera == Some(false)
                {
                    let d = vec2(7., -7.) * s;
                    p.line_segment(
                        [pos - d, pos + d],
                        Stroke::new(1.65 * s, RED.gamma_multiply(slot.opacity)),
                    );
                }
            }
            if wide {
                p.vline(
                    at.x + 2. * s,
                    at.y - 6. * s..=at.y + 6. * s,
                    Stroke::new(0.75 * s, ink.gamma_multiply(0.27)),
                );
                glyph(u, at + vec2(width * 0.23, 0.), '\u{e76c}', "›", 8. * s, ink);
            }
        }
    }
}
