use super::*;
use std::f32::consts::{PI, TAU};

const AMBER: Color32 = rgb(245, 152, 20);
pub(super) fn battery(ui: &Ui, r: Rect, id: &str, fg: Color32, n: u8, ac: bool) {
    let p = ui.painter();
    let c = r.center();
    let h = r.height();
    let s = h / 52.;
    let level = effects::tween(
        ui,
        ui.id().with(("battery", id)),
        n as f32 / 100.,
        1.2,
        veladock::motion::Curve(0.22, 1., 0.36, 1.),
    );
    let tint = fg.gamma_multiply(0.15);
    let color = if n <= 15 {
        RED
    } else if n <= 30 {
        AMBER
    } else {
        GREEN
    };
    let label = format!(
        "{}{n}",
        if ac && id != "Battery Gauge" {
            "ϟ "
        } else {
            ""
        }
    );
    let number = |pt: Pos2, fg: Color32| {
        p.text(pt, Align2::CENTER_CENTER, &label, strong(14. * s), fg);
    };
    match id {
        "Battery Gauge" => {
            let center = c + vec2(0., 4. * s);
            let dir = |f: f32| Vec2::angled(PI * (1.06 + f * 0.88));
            for i in 0..=16 {
                let d = dir(i as f32 / 16.);
                let len = if i % 4 == 0 { 5. } else { 3. };
                p.line_segment(
                    [center + d * (21. - len) * s, center + d * 21. * s],
                    Stroke::new(1.5 * s, if i < 4 { RED } else { fg.gamma_multiply(0.68) }),
                );
            }
            text(ui, center + vec2(-19., 5.) * s, "E", 8. * s, fg);
            text(ui, center + vec2(19., 5.) * s, "F", 8. * s, fg);
            p.line_segment(
                [center, center + dir(level) * 16. * s],
                Stroke::new(2. * s, AMBER),
            );
            p.circle_filled(center, 3.4 * s, fg);
            p.text(
                c + vec2(0., 15.) * s,
                Align2::CENTER_CENTER,
                n.to_string(),
                strong(12. * s),
                fg,
            );
            if ac {
                p.circle_filled(c + vec2(13., 16.) * s, 1.9 * s, color);
            }
        }
        "Battery Dots" => {
            const DIGITS: [[u8; 5]; 10] = [
                [7, 5, 5, 5, 7],
                [2, 6, 2, 2, 7],
                [7, 1, 7, 4, 7],
                [7, 1, 7, 1, 7],
                [5, 5, 7, 1, 1],
                [7, 4, 7, 1, 7],
                [7, 4, 7, 5, 7],
                [7, 1, 1, 1, 1],
                [7, 5, 7, 5, 7],
                [7, 5, 7, 1, 7],
            ];
            let value = n.to_string();
            let x = c.x - (value.len() as f32 * 4. - 2.) * 1.32 * s;
            for (k, d) in value.bytes().enumerate() {
                for (i, row) in DIGITS[(d - b'0') as usize].iter().enumerate() {
                    for j in 0..3 {
                        let pt = pos2(
                            x + (k * 4 + j) as f32 * 2.64 * s,
                            c.y + (i as f32 * 2.64 - 19.) * s,
                        );
                        p.circle_filled(
                            pt,
                            1.06 * s,
                            if row & (4 >> j) > 0 { color } else { tint },
                        );
                    }
                }
            }
            for i in 0..32 {
                let pos = c + vec2(((i % 8) as f32 - 3.5) * 5.5, -2. + (i / 8) as f32 * 6.) * s;
                p.circle_filled(
                    pos,
                    2.2 * s,
                    if (i as f32) < (level * 32.).round() {
                        color
                    } else {
                        tint
                    },
                );
            }
        }
        "Battery Core" => {
            p.circle_filled(c, h * 0.39, color.gamma_multiply(0.24));
            p.circle_filled(c, h * 0.32, rgb(10, 25, 33));
            for i in 0..12 {
                let pts = (0..=5)
                    .map(|j| {
                        c + Vec2::angled(TAU * (i as f32 - 3. + j as f32 * 0.153) / 12.) * h * 0.44
                    })
                    .collect();
                p.add(Shape::line(
                    pts,
                    Stroke::new(
                        s * 2.6,
                        if (i as f32) < (level * 12.).round() {
                            color
                        } else {
                            tint
                        },
                    ),
                ));
            }
            number(c, Color32::WHITE);
        }
        "Battery Ring" => {
            arc(ui, c, h * 0.39, 1., tint);
            arc(ui, c, h * 0.39, level, color);
            if ac && n < 100 && effects::enabled(ui) {
                let k = ui.input(|i| i.time.rem_euclid(3.) as f32 / 3.);
                let pt = c + Vec2::angled(TAU * (k - 0.25)) * h * 0.39;
                p.circle_filled(pt, 4. * s, color.gamma_multiply(0.45));
                p.circle_filled(pt, 2. * s, Color32::WHITE);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
            }
            number(c, fg);
        }
        _ => {
            let bg = if n <= 15 { RED } else { rgb(6, 149, 241) };
            let fill = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
                pos2(r.left(), r.bottom() - h * level),
                r.max,
            )));
            fill.rect_filled(r.shrink(1.), (h * 0.25) as u8, bg);
            let mut water = fill.clip_rect();
            water.max.y = water.min.y + 3. * s;
            fill.with_clip_rect(water.intersect(fill.clip_rect()))
                .rect_filled(
                    r.shrink(1.),
                    (h * 0.25) as u8,
                    Color32::from_white_alpha(90),
                );
            number(c, if level >= 0.5 { Color32::WHITE } else { fg });
        }
    }
}

fn degrees(t: f32, fahrenheit: bool) -> f32 {
    if fahrenheit { t * 1.8 + 32. } else { t }
}
pub(super) fn sensors(ui: &mut Ui, m: &Metrics, fahrenheit: &mut bool) {
    ui.horizontal(|u| {
        u.strong(format!("CPU {:.0}%    RAM {:.0}%", m.cpu, m.ram));
        u.selectable_value(fahrenheit, false, "°C");
        u.selectable_value(fahrenheit, true, "°F");
    });
    if m.sensors.readings.is_empty() {
        ui.weak(tr("Датчики недоступны. Поддерживаются ACPI и запущенные LibreHardwareMonitor или OpenHardwareMonitor."));
    }
    if m.heat.len() > 1 {
        let values: Vec<_> = m
            .heat
            .iter()
            .map(|(_, t)| degrees(*t, *fahrenheit))
            .collect();
        let lo = values.iter().copied().fold(f32::MAX, f32::min);
        let hi = values.iter().copied().fold(f32::MIN, f32::max);
        ui.label(veladock::local_format!(
            "За последние 10 мин    {lo:.0}° – {hi:.0}°",
            "Last 10 minutes    {lo:.0}° – {hi:.0}°"
        ));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 70.), Sense::hover());
        plot_series(ui, r, &values, BLUE, lo - 3., hi + 3.);
    }
    for (label, t) in &m.sensors.readings {
        ui.label(format!("{label}    {:.1}°", degrees(*t, *fahrenheit)));
    }
    if ui.button(tr("Диспетчер задач")).clicked() {
        shell::shortcut(&[VK_CONTROL, VK_SHIFT, VK_ESCAPE]);
    }
}
pub(super) fn temperature(ui: &Ui, r: Rect, fg: Color32, m: &Metrics, fahrenheit: bool) {
    let p = ui.painter();
    let s = r.height() / 52.;
    let c = pos2(r.left() + 28. * s, r.center().y);
    let tint = fg.gamma_multiply(0.16);
    arc(ui, c, 19. * s, 1., tint);
    let (value, source) = match m.sensors.primary {
        Some((t, label)) => {
            arc(
                ui,
                c,
                19. * s,
                t / 100.,
                if t >= 90. {
                    RED
                } else if t >= 75. {
                    AMBER
                } else {
                    GREEN
                },
            );
            (format!("{:.0}°", degrees(t, fahrenheit)), label)
        }
        None => ("—".to_string(), tr("нет")),
    };
    p.text(
        c - vec2(0., 4. * s),
        Align2::CENTER_CENTER,
        value,
        strong(14. * s),
        fg,
    );
    text(ui, c + vec2(0., 9. * s), source, 8. * s, fg);
    for (i, name, pct) in [(-1., "CPU", m.cpu), (1., "RAM", m.ram)] {
        let y = c.y + 10. * s * i;
        p.text(
            pos2(c.x + 31. * s, y),
            Align2::LEFT_CENTER,
            name,
            strong(11. * s),
            fg.gamma_multiply(0.73),
        );
        let line = Rect::from_min_max(
            pos2(c.x + 60. * s, y - 2. * s),
            pos2(r.right() - 48. * s, y + 2. * s),
        );
        if line.width() > 0. {
            p.rect_filled(line, 2, tint);
            p.rect_filled(
                Rect::from_min_size(line.min, vec2(line.width() * pct / 100., line.height())),
                2,
                BLUE,
            );
        }
        p.text(
            pos2(r.right() - 8. * s, y),
            Align2::RIGHT_CENTER,
            format!("{pct:.0}%"),
            strong(12. * s),
            fg,
        );
    }
}
pub(super) fn network(ui: &Ui, r: Rect, fg: Color32, m: &Metrics) {
    let s = r.height() / 52.;
    let p = ui.painter();
    let plot = Rect::from_min_max(
        pos2(r.left() + 9. * s, r.center().y - 2. * s),
        r.max - vec2(9., 7.) * s,
    );
    for (left, rate, color) in [(true, m.down, BLUE), (false, m.up, rgb(130, 97, 229))] {
        let x = if left { plot.left() } else { plot.right() };
        let y = r.top() + 13. * s;
        text(ui, pos2(x, y), if left { "↓" } else { "↑" }, 14. * s, color);
        p.text(
            pos2(x + if left { 8. * s } else { -8. * s }, y),
            if left {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            },
            metrics::speed(rate),
            strong(11. * s),
            fg,
        );
    }
    traffic(ui, plot, m);
}
pub(super) fn traffic(ui: &Ui, plot: Rect, m: &Metrics) {
    let peak = m
        .incoming
        .iter()
        .chain(&m.outgoing)
        .copied()
        .fold(1., f32::max);
    let t = if effects::enabled(ui) && peak > 1. {
        m.sampled
            .map_or(1., |at| at.elapsed().as_secs_f32().min(1.))
    } else {
        1.
    };
    if t < 1. {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    let p = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(plot.expand(1.)));
    let dx = plot.width() / 58.;
    for (data, color) in [(&m.incoming, BLUE), (&m.outgoing, rgb(130, 97, 229))] {
        let pts = data
            .iter()
            .rev()
            .enumerate()
            .map(|(i, n)| {
                pos2(
                    plot.right() + (1. - t - i as f32) * dx,
                    plot.bottom() - plot.height() * n / peak,
                )
            })
            .collect();
        p.add(Shape::line(
            pts,
            Stroke::new(1.5_f32, color.gamma_multiply(0.8)),
        ));
    }
}
