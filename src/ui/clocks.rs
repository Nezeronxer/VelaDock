use super::*;
use veladock::{SEGMENTS, clock_digits};

pub(super) fn week() -> [&'static str; 7] {
    ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].map(tr)
}
const FULL: [&str; 7] = [
    "Понедельник",
    "Вторник",
    "Среда",
    "Четверг",
    "Пятница",
    "Суббота",
    "Воскресенье",
];
const MONTHS: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

fn digit(p: &Painter, r: Rect, n: usize, fg: Color32) {
    let thick = r.height() * 0.125;
    let gap = thick * 0.21;
    let l = r.left() + thick * 0.5;
    let m = r.center().y;
    let t = r.top() + thick * 0.5;
    let b = r.bottom() - thick * 0.5;
    let end = r.right() - thick * 0.5;
    let bits = SEGMENTS[n];
    let on = |i: u32| {
        if bits & (1u8 << i) != 0 {
            fg
        } else {
            fg.gamma_multiply(0.075)
        }
    };
    for (y, i) in [(t, 0), (m, 6), (b, 3)] {
        let edge = thick * 0.5 + gap;
        p.rect_filled(
            Rect::from_min_max(
                pos2(l + edge, y - thick / 2.),
                pos2(end - edge, y + thick / 2.),
            ),
            2,
            on(i),
        );
    }
    for (x, top, i) in [(end, t, 1), (end, m, 2), (l, m, 4), (l, t, 5)] {
        let edge = thick * 0.44 + gap;
        p.rect_filled(
            Rect::from_min_max(
                pos2(x - thick / 2., top + edge),
                pos2(x + thick / 2., top + (m - t) - edge),
            ),
            2,
            on(i),
        );
    }
}
fn flap(ui: &Ui, b: Rect, old: usize, new: usize, phase: f32, light: bool) {
    let p = ui.painter();
    let center = b.center();
    let bg = if light {
        rgb(253, 253, 254)
    } else {
        rgb(42, 43, 49)
    };
    let fg = if light {
        rgb(18, 20, 26)
    } else {
        Color32::WHITE
    };
    let size = strong(b.height() * 0.83);
    p.rect_filled(b.translate(vec2(0., 1.5)), 5, Color32::from_black_alpha(52));
    p.rect_filled(b, 5, bg);
    let half = |top: bool, n: usize| {
        let mut clip = b;
        if top {
            clip.max.y = center.y;
        } else {
            clip.min.y = center.y;
        }
        p.with_clip_rect(p.clip_rect().intersect(clip)).text(
            center,
            Align2::CENTER_CENTER,
            n.to_string(),
            size.clone(),
            fg,
        );
    };
    if effects::enabled(ui) && old != new && phase < 0.52 {
        half(true, new);
        half(false, old);
        let cover = if phase < 0.26 { old } else { new };
        let angle = veladock::motion::flip_angle(phase) * std::f32::consts::FRAC_PI_2;
        let amount = angle.cos();
        let edge = center.y - b.height() * 0.5 * amount;
        let face = Rect::from_two_pos(pos2(b.left(), center.y), pos2(b.right(), edge));
        p.rect_filled(face, 3, bg);
        let galley = p.layout_no_wrap(cover.to_string(), size, fg);
        let [tw, th] = ui.fonts(|f| f.font_image_size());
        if let Some(row) = galley.rows.first() {
            let mut glyph = row.visuals.mesh.clone();
            let origin = row.pos.to_vec2() - galley.size() * 0.5;
            for v in &mut glyph.vertices {
                let pos = origin + v.pos.to_vec2();
                v.pos = center + vec2(pos.x, pos.y * amount.abs());
                v.uv.x /= tw as f32;
                v.uv.y /= th as f32;
            }
            p.with_clip_rect(p.clip_rect().intersect(face))
                .add(Shape::mesh(glyph));
        }
        p.rect_filled(
            face,
            2,
            Color32::from_black_alpha((60. * (1. - amount.abs())) as u8),
        );
        ui.ctx().request_repaint();
    } else {
        p.text(center, Align2::CENTER_CENTER, new.to_string(), size, fg);
    }
    p.hline(
        b.x_range(),
        center.y,
        Stroke::new(1_f32, Color32::from_black_alpha(30)),
    );
}

impl Dock {
    pub(super) fn clock_tile(
        &self,
        ui: &Ui,
        r: Rect,
        id: &str,
        fg: Color32,
        now: chrono::DateTime<Local>,
        preview: bool,
    ) {
        let p = ui.painter();
        let c = r.center();
        let h = r.height();
        let s = h / 52.;
        let sub = fg.gamma_multiply(0.7);
        let x = r.left() + 9. * s;
        let weekday = now.weekday().num_days_from_monday() as usize;
        let date = format!("{} {}", now.day(), tr(MONTHS[now.month0() as usize]));
        let ampm = if !self.cfg.use12 {
            ""
        } else if now.hour() < 12 {
            "AM"
        } else {
            "PM"
        };
        let digits = clock_digits(now.hour(), now.minute(), self.cfg.use12);
        let temperature = self
            .feeds
            .values
            .get(id)
            .and_then(|v| v.value.split_whitespace().next())
            .filter(|s| s.ends_with('°'))
            .unwrap_or(if preview { "19°" } else { "—" });
        match id {
            "Clock" => {
                let hour = now
                    .format(if self.cfg.use12 { "%I:%M" } else { "%H:%M" })
                    .to_string();
                let a = p.text(
                    pos2(x, c.y - 7. * s),
                    Align2::LEFT_CENTER,
                    hour,
                    strong(28. * s),
                    fg,
                );
                let right = if self.cfg.seconds {
                    p.text(
                        pos2(a.right(), c.y - 3. * s),
                        Align2::LEFT_CENTER,
                        now.format(":%S").to_string(),
                        strong(18. * s),
                        sub,
                    )
                    .right()
                } else {
                    a.right()
                };
                p.text(
                    pos2(right + 3. * s, c.y - 3. * s),
                    Align2::LEFT_CENTER,
                    ampm,
                    strong(12. * s),
                    fg,
                );
                p.text(
                    pos2(x, c.y + 14. * s),
                    Align2::LEFT_CENTER,
                    if veladock::i18n::english() {
                        now.format("%a %-d %b").to_string()
                    } else {
                        format!("{}  {date}", week()[weekday])
                    },
                    FontId::proportional(11. * s),
                    sub,
                );
            }
            "Date" => {
                p.text(
                    pos2(x, c.y - 11. * s),
                    Align2::LEFT_CENTER,
                    tr(FULL[weekday]),
                    strong(12. * s),
                    sub,
                );
                let mut font = strong(20. * s);
                let width = p.layout_no_wrap(date.clone(), font.clone(), fg).size().x;
                let available = (r.width() - 18. * s).max(1.);
                if width > available {
                    font.size *= available / width;
                }
                p.text(pos2(x, c.y + 7. * s), Align2::LEFT_CENTER, date, font, fg);
            }
            "Day Number" => {
                p.text(
                    c - vec2(0., 13. * s),
                    Align2::CENTER_CENTER,
                    week()[weekday].to_uppercase(),
                    strong(11. * s),
                    RED,
                );
                p.text(
                    c + vec2(0., 6. * s),
                    Align2::CENTER_CENTER,
                    now.day().to_string(),
                    strong(26. * s),
                    fg,
                );
            }
            "Flip Clock" => {
                let before = now - chrono::Duration::minutes(1);
                let previous = clock_digits(before.hour(), before.minute(), self.cfg.use12);
                let phase =
                    now.time().second() as f32 + now.timestamp_subsec_millis() as f32 / 1000.;
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f32(60. - phase));
                let gap = 3. * s;
                let w = (r.width() - gap * 6. - if self.cfg.use12 { 18. * s } else { 0. }) / 4.;
                for (i, n) in digits.into_iter().enumerate() {
                    let a = pos2(
                        r.left() + gap * 1.5 + (w + gap) * i as f32,
                        r.top() + 6. * s,
                    );
                    let b = Rect::from_min_size(a, vec2(w, h - 12. * s));
                    flap(ui, b, previous[i], n, phase, self.light_tile());
                }
                p.text(
                    pos2(r.right() - 3. * s, c.y + 7. * s),
                    Align2::RIGHT_CENTER,
                    ampm,
                    strong(9. * s),
                    sub,
                );
            }
            "Segment Clock" => {
                let header = format!("{}   {date}    {ampm}", week()[weekday].to_uppercase());
                p.text(
                    pos2(x, r.top() + 8. * s),
                    Align2::LEFT_CENTER,
                    header,
                    strong(11. * s),
                    fg,
                );
                let body =
                    Rect::from_min_max(r.min + vec2(8. * s, 16. * s), r.max - vec2(8. * s, 5. * s));
                let gap = 5. * s;
                let w = (body.width() - gap * 5.) / 4.;
                for (i, n) in digits.into_iter().enumerate() {
                    let left =
                        body.left() + i as f32 * (w + gap) + if i >= 2 { 2. * gap } else { 0. };
                    digit(
                        p,
                        Rect::from_min_size(pos2(left, body.top()), vec2(w, body.height())),
                        n,
                        fg,
                    );
                }
                for sign in [-1., 1.] {
                    p.circle_filled(
                        body.center() + vec2(0., sign * body.height() * 0.2),
                        2. * s,
                        fg,
                    );
                }
            }
            "Analog Minimal" => analog(ui, c, h * 0.415, now.hour(), now.minute(), fg),
            "Analog Classic" | "Analog Classic Dark" => {
                let (face, ink) = if id == "Analog Classic" {
                    (Color32::WHITE, rgb(23, 25, 30))
                } else {
                    (rgb(19, 20, 22), Color32::WHITE)
                };
                let radius = 0.415 * h;
                p.circle_filled(c, radius, face);
                p.circle_stroke(c, radius, Stroke::new(s, fg.gamma_multiply(0.48)));
                for n in 1..=12 {
                    let dir = Vec2::angled((n as f32 - 3.) * std::f32::consts::TAU / 12.);
                    p.text(
                        c + dir * radius * 0.78,
                        Align2::CENTER_CENTER,
                        n,
                        strong(6. * s),
                        ink,
                    );
                }
                for (fraction, length, width, color) in [
                    (
                        (now.hour() as f32 + now.minute() as f32 / 60.) / 12.,
                        0.43,
                        1.8,
                        ink,
                    ),
                    (now.minute() as f32 / 60., 0.67, 1.3, ink),
                    (now.second() as f32 / 60., 0.75, 0.8, RED),
                ] {
                    let hand = Vec2::angled((fraction - 0.25) * std::f32::consts::TAU) * radius;
                    p.line_segment(
                        [c - hand * 0.09, c + hand * length],
                        Stroke::new(width * s, color),
                    );
                }
                p.circle_filled(c, 1.5 * s, RED);
            }
            "World Clock" => {
                for i in 0..self.cfg.clock_count.min(3) {
                    let (place, t) = self.zone(i);
                    let y = c.y
                        + (i as f32 - (self.cfg.clock_count.min(3) as f32 - 1.) / 2.) * 15.5 * s;
                    let day = (6..19).contains(&t.hour());
                    p.circle_filled(
                        pos2(x, y),
                        3.1 * s,
                        if day {
                            rgb(255, 181, 30)
                        } else {
                            rgb(103, 122, 245)
                        },
                    );
                    tiles::line(
                        p,
                        pos2(x + 8. * s, y),
                        r.width() - (if self.cfg.use12 { 125. } else { 105. }) * s,
                        &place,
                        strong(11. * s),
                        fg,
                    );
                    let right = r.right() - 9. * s;
                    let minutes =
                        ((t - now.naive_local()).num_seconds() as f32 / 60.).round() as i32;
                    let offset = if minutes % 60 == 0 {
                        veladock::local_format!("{:+} ч", "{:+} h", minutes / 60)
                    } else {
                        format!(
                            "{}{}:{:02}",
                            if minutes < 0 { "−" } else { "+" },
                            minutes.abs() / 60,
                            minutes.abs() % 60
                        )
                    };
                    p.text(
                        pos2(right - if self.cfg.use12 { 63. } else { 42. } * s, y),
                        Align2::RIGHT_CENTER,
                        offset,
                        FontId::proportional(10. * s),
                        sub,
                    );
                    p.text(
                        pos2(right, y),
                        Align2::RIGHT_CENTER,
                        t.format(veladock::clock(self.cfg.use12, false)).to_string(),
                        strong(11. * s),
                        fg,
                    );
                }
            }
            "World Time" => {
                let (place, t) = self.zone(0);
                p.text(
                    pos2(x, c.y - 9. * s),
                    Align2::LEFT_CENTER,
                    short(&place, 12),
                    strong(11. * s),
                    fg,
                );
                let shift = (t - now.naive_local()).num_minutes();
                p.text(
                    pos2(x, c.y + 9. * s),
                    Align2::LEFT_CENTER,
                    veladock::local_format!("{:+.1} ч", "{:+.1} h", shift as f32 / 60.),
                    FontId::proportional(11. * s),
                    sub,
                );
                p.text(
                    pos2(r.right() - 6. * s, c.y),
                    Align2::RIGHT_CENTER,
                    t.format(veladock::clock(self.cfg.use12, false)).to_string(),
                    strong(if self.cfg.use12 { 17. } else { 22. } * s),
                    fg,
                );
            }
            "World Clocks" => {
                let count = self
                    .cfg
                    .clock_count
                    .min((r.width() / (h * 0.86)).floor().max(1.) as usize);
                for i in 0..count {
                    let (place, t) = self.zone(i);
                    let x = r.left() + r.width() * (i as f32 + 0.5) / count as f32;
                    let m = pos2(x, c.y - 5. * s);
                    let bright = (6..19).contains(&t.hour());
                    p.circle_filled(
                        m,
                        h * 0.35,
                        if bright {
                            Color32::WHITE
                        } else {
                            rgb(35, 37, 44)
                        },
                    );
                    analog(
                        ui,
                        m,
                        h * 0.30,
                        t.hour(),
                        t.minute(),
                        if bright {
                            Color32::BLACK
                        } else {
                            Color32::WHITE
                        },
                    );
                    let label = place.strip_prefix("UTC ").unwrap_or(&place);
                    text(ui, pos2(x, c.y + 17. * s), &short(label, 9), 9. * s, sub);
                }
            }
            "7 Days" => {
                let w = (r.width() - 10. * s) / 7.;
                p.text(
                    pos2(x, r.top() + 7. * s),
                    Align2::LEFT_CENTER,
                    now.format("%m.%Y").to_string(),
                    strong(10. * s),
                    fg,
                );
                p.text(
                    pos2(r.right() - 10. * s, r.top() + 7. * s),
                    Align2::RIGHT_CENTER,
                    temperature,
                    strong(10. * s),
                    fg,
                );
                for (i, label) in week().into_iter().enumerate() {
                    let d = now.date_naive() + chrono::Duration::days(i as i64 - weekday as i64);
                    let pt = pos2(r.left() + 5. * s + w * (i as f32 + 0.5), c.y + 6. * s);
                    if i == weekday {
                        p.rect_filled(
                            Rect::from_center_size(pt, vec2(w - 3., h - 18. * s)),
                            7,
                            BLUE,
                        );
                    }
                    let color = if i == weekday { Color32::WHITE } else { fg };
                    text(ui, pt - vec2(0., 8. * s), label, 9. * s, color);
                    p.text(
                        pt + vec2(0., 5. * s),
                        Align2::CENTER_CENTER,
                        d.day().to_string(),
                        strong(14. * s),
                        color,
                    );
                }
            }
            "Today" => {
                p.text(
                    pos2(x, c.y - 10. * s),
                    Align2::LEFT_CENTER,
                    week()[weekday].to_uppercase(),
                    strong(11. * s),
                    RED,
                );
                p.text(
                    pos2(x, c.y + 8. * s),
                    Align2::LEFT_CENTER,
                    now.format("%d.%m").to_string(),
                    strong(17. * s),
                    fg,
                );
                p.text(
                    pos2(r.right() - 9. * s, c.y - 10. * s),
                    Align2::RIGHT_CENTER,
                    now.format(veladock::clock(self.cfg.use12, false))
                        .to_string(),
                    strong(16. * s),
                    fg,
                );
                p.text(
                    pos2(r.right() - 9. * s, c.y + 9. * s),
                    Align2::RIGHT_CENTER,
                    temperature,
                    strong(13. * s),
                    sub,
                );
            }
            "Clock & Weather" => {
                p.rect_filled(r, 10, RED);
                let time = now
                    .format(veladock::clock(self.cfg.use12, false))
                    .to_string();
                p.text(
                    pos2(c.x, c.y - h * 0.25),
                    Align2::CENTER_CENTER,
                    time,
                    strong(if self.cfg.use12 { 12. } else { 15. } * s),
                    Color32::WHITE,
                );
                for (sign, color, t) in [
                    (-1., rgb(25, 26, 32), now.day().to_string()),
                    (1., rgb(46, 126, 210), temperature.into()),
                ] {
                    let box_at = pos2(c.x + sign * r.width() * 0.25, c.y + h * 0.25);
                    p.rect_filled(
                        Rect::from_center_size(box_at, vec2(r.width() / 2., h / 2.)),
                        CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: if sign < 0. { 10 } else { 0 },
                            se: if sign > 0. { 10 } else { 0 },
                        },
                        color,
                    );
                    text(ui, box_at, &t, 11. * s, Color32::WHITE);
                }
            }
            _ => {}
        }
    }
}
