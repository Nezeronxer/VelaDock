use super::*;
use veladock::feeds::{Weather, condition, hm};

const SUN: Color32 = rgb(255, 184, 23);
fn sky(p: &Painter, at: Pos2, radius: f32, code: u8, day: bool) {
    let cloud = code >= 2;
    let sun = at - vec2(0.24, 0.3) * radius * f32::from(cloud);
    if day {
        for i in 0..8 {
            let dir = Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32) * radius;
            p.line_segment(
                [sun + dir * 0.71, sun + dir * 0.94],
                Stroke::new(radius * 0.13, SUN),
            );
        }
        p.circle_filled(sun, radius * 0.58, SUN);
    } else {
        // A curved crescent narrows at the tips.
        for n in 0..=20 {
            let t = n as f32 / 20.;
            let point =
                sun + Vec2::angled((0.01 + t * 1.42) * std::f32::consts::PI) * radius * 0.54;
            p.circle_filled(
                point,
                radius * (0.045 + 0.29 * (t * std::f32::consts::PI).sin()),
                SUN,
            );
        }
        p.circle_filled(sun + vec2(0.37, -0.48) * radius, radius * 0.13, SUN);
    }
    if cloud {
        let color = if code <= 2 {
            rgb(236, 244, 254)
        } else {
            rgb(149, 176, 202)
        };
        let ct = at + vec2(0.12, 0.18) * radius;
        for (x, y, size) in [(-0.49, 0.05, 0.34), (0., -0.13, 0.52), (0.49, 0.04, 0.35)] {
            p.circle_filled(ct + vec2(x, y) * radius, radius * size, color);
        }
        if code >= 51 {
            for i in [-1., 0., 1.] {
                let pt = ct + vec2(0.38 * i, 0.58) * radius;
                if (71..=77).contains(&code) || matches!(code, 85 | 86) {
                    p.circle_filled(pt, 0.11 * radius, Color32::WHITE);
                } else {
                    p.line_segment(
                        [pt, pt + vec2(-0.1, 0.21) * radius],
                        Stroke::new(radius * 0.13, if code >= 95 { SUN } else { BLUE }),
                    );
                }
            }
        }
    }
}
pub(super) fn draw(ui: &Ui, r: Rect, id: &str, fg: Color32, city: &str, w: &Weather) {
    let p = ui.painter();
    let s = r.height() / 52.;
    let c = r.center();
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), c.y + y * s);
    let sub = fg.gamma_multiply(0.7);
    let temp = format!("{:.0}°", w.temp);
    let (_, lo, hi, _) = w.days[0];
    let range = format!("{hi:.0}° / {lo:.0}°");
    match id {
        "Hourly" => {
            for (i, (hour, t, code, day)) in w.hours.iter().enumerate() {
                let x = (i as f32 + 0.5) / 6.;
                if i == 0 {
                    p.rect_filled(
                        Rect::from_center_size(at(x, 0.), vec2(r.width() / 6. - 4., 46. * s)),
                        9,
                        fg.gamma_multiply(0.075),
                    );
                }
                text(ui, at(x, -16.), &format!("{hour:02}:00"), 8.8 * s, sub);
                sky(p, at(x, 0.), 9. * s, *code, *day);
                p.text(
                    at(x, 16.),
                    Align2::CENTER_CENTER,
                    format!("{t:.0}°"),
                    strong(11. * s),
                    fg,
                );
            }
        }
        "Weather Forecast" => {
            for (i, (date, lo, hi, code)) in w.days.iter().enumerate() {
                let x = (i as f32 + 0.5) / w.days.len() as f32;
                let day = if i == 0 {
                    tr("Сегодня")
                } else {
                    clocks::week()[date.weekday().num_days_from_monday() as usize]
                };
                text(ui, at(x, -16.), day, 9.5 * s, sub);
                sky(p, at(x, 0.), 10. * s, *code, true);
                text(ui, at(x, 16.), &format!("{hi:.0}° {lo:.0}°"), 9.4 * s, fg);
            }
        }
        "Today & Forecast" => {
            sky(p, at(0.08, 0.), 14. * s, w.code, w.day);
            p.text(
                at(0.22, -6.),
                Align2::CENTER_CENTER,
                temp,
                strong(18. * s),
                fg,
            );
            text(ui, at(0.22, 11.), tr("Сейчас"), 9. * s, sub);
            for (i, (date, lo, hi, code)) in w.days.iter().take(4).enumerate().skip(1) {
                let x = 0.215 + i as f32 * 0.222;
                text(
                    ui,
                    at(x, -16.),
                    clocks::week()[date.weekday().num_days_from_monday() as usize],
                    10. * s,
                    sub,
                );
                sky(p, at(x, 0.), 9. * s, *code, true);
                text(ui, at(x, 16.), &format!("{hi:.0}° {lo:.0}°"), 9.4 * s, fg);
            }
        }
        "Sunrise & Sunset" => {
            if let (Some([rise, set]), Some(k)) = (w.sun, w.sun_position(Utc::now().timestamp())) {
                let point = |t: f32| {
                    at(
                        0.06 + 0.88 * t,
                        -3. - 16. * (std::f32::consts::PI * t).sin(),
                    )
                };
                p.add(Shape::line(
                    (0..=48).map(|i| point(i as f32 / 48.)).collect(),
                    Stroke::new(1.3 * s, SUN),
                ));
                p.line_segment(
                    [point(0.), point(1.)],
                    Stroke::new(s, sub.gamma_multiply(0.27)),
                );
                p.circle_filled(point(k), 4.8 * s, SUN);
                for (x, time, dir) in [(0.22, rise, "↑"), (0.78, set, "↓")] {
                    p.text(
                        at(x, 12.),
                        Align2::CENTER_CENTER,
                        format!("{dir}  {}", hm(time)),
                        strong(12. * s),
                        fg,
                    );
                }
            } else {
                text(ui, c, tr("Восход не определён"), 11. * s, sub);
            }
        }
        "Weather Status" => {
            p.rect_filled(
                r.shrink(1.),
                12,
                if w.day {
                    rgb(41, 137, 227)
                } else {
                    rgb(34, 57, 114)
                },
            );
            p.text(
                at(0.06, -10.),
                Align2::LEFT_CENTER,
                condition(w.code),
                strong(12. * s),
                Color32::WHITE,
            );
            p.text(
                at(0.06, 10.),
                Align2::LEFT_CENTER,
                short(city, 12),
                FontId::proportional(11. * s),
                Color32::WHITE,
            );
            p.text(
                at(0.79, 0.),
                Align2::RIGHT_CENTER,
                temp,
                FontId::proportional(25. * s),
                Color32::WHITE,
            );
            sky(p, at(0.91, 0.), 14. * s, w.code, w.day);
        }
        _ => {
            let details = id == "Weather Details";
            let mid = if details { 0.32 } else { 0.63 };
            sky(
                p,
                at(if details { 0.1 } else { 0.2 }, 0.),
                15. * s,
                w.code,
                w.day,
            );
            p.text(
                at(mid, -7.),
                Align2::CENTER_CENTER,
                temp,
                strong(21. * s),
                fg,
            );
            text(
                ui,
                at(mid, 11.),
                if details { condition(w.code) } else { &range },
                10. * s,
                sub,
            );
            if details {
                p.line_segment(
                    [at(0.51, -17.), at(0.51, 17.)],
                    Stroke::new(s, sub.gamma_multiply(0.23)),
                );
                for (i, row) in [
                    veladock::local_format!("↗   {:.0} км/ч", "↗   {:.0} km/h", w.wind),
                    veladock::local_format!("↓   {:.1} мм", "↓   {:.1} mm", w.rain),
                    range,
                ]
                .iter()
                .enumerate()
                {
                    p.text(
                        at(0.57, (i as f32 - 1.) * 14.),
                        Align2::LEFT_CENTER,
                        row,
                        strong(10. * s),
                        fg,
                    );
                }
            }
        }
    }
}
