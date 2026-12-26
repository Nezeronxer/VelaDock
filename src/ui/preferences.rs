use super::*;
use veladock::motion::OUT;

fn swatch(u: &Ui, r: Rect, light: Color32, dark: Color32) {
    let mut mesh = Mesh::default();
    let radius = 8.;
    let center = r.shrink(radius);
    for (n, corner) in [
        center.right_bottom(),
        center.left_bottom(),
        center.left_top(),
        center.right_top(),
    ]
    .into_iter()
    .enumerate()
    {
        for j in 0..=6 {
            let v = Vec2::angled((n as f32 + j as f32 / 6.) * std::f32::consts::FRAC_PI_2);
            let pt = corner + radius * v;
            let f = ((pt.x - r.left()) / r.width() + (pt.y - r.top()) / r.height()) * 0.5;
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(pt, light.lerp_to_gamma(dark, f));
            if i > 1 {
                mesh.add_triangle(0, i - 1, i);
            }
        }
    }
    u.painter().add(mesh);
}

fn segments(u: &Ui, r: Rect, title: &str, labels: &[&str], selected: usize) -> Option<usize> {
    let id = u.id().with(title);
    let p = u.painter();
    let fg = u.visuals().text_color();
    let width = 40.;
    let group = Rect::from_min_size(
        r.right_center() - vec2(width * labels.len() as f32, 16.),
        vec2(width * labels.len() as f32, 32.),
    );
    p.rect_filled(group, 8, fg.gamma_multiply(0.12));
    let x = effects::tween(u, id, selected as f32, 0.2, OUT);
    let cell = Rect::from_min_size(group.min, vec2(width, 32.));
    let thumb = cell.translate(vec2(width * x, 0.)).shrink(1.5);
    p.rect_filled(
        thumb.translate(vec2(0., 1.)),
        7,
        Color32::from_black_alpha(16),
    );
    p.rect_filled(
        thumb,
        7,
        if u.visuals().dark_mode {
            rgb(76, 77, 83)
        } else {
            Color32::WHITE
        },
    );
    let mut choose = None;
    for (i, label) in labels.iter().enumerate() {
        let b = cell.translate(vec2(width * i as f32, 0.));
        let resp = u
            .interact(b, id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::RadioButton,
                true,
                i == selected,
                format!("{title} {label}"),
            )
        });
        text(
            u,
            b.center(),
            label,
            13.,
            fg.gamma_multiply(if selected == i || resp.hovered() {
                1.
            } else {
                0.58
            }),
        );
        if resp.clicked() {
            choose = Some(i);
        }
    }
    choose
}

impl Dock {
    pub(super) fn set_display_mode(&mut self, mode: usize) -> Result<(), String> {
        let light = mode == 0;
        if mode == 2 && self.night.is_some() {
            return Ok(());
        }
        let filter = if mode == 2 {
            Some(crate::display::Night::start()?)
        } else {
            None
        };
        shell::theme(light).map_err(|e| e.to_string())?;
        self.night = filter;
        self.light_theme = light;
        Ok(())
    }
    pub(super) fn display_mode(&mut self, u: &mut Ui) {
        let fg = u.visuals().text_color();
        u.horizontal(|u| {
            u.strong(tr("Режим экрана"));
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                if tiles::close(u) {
                    self.dismiss();
                }
            });
        });
        u.add_space(5.);
        let current = if self.night.is_some() {
            2
        } else {
            usize::from(!self.light_theme)
        };
        let modes = [
            (
                tr("Дневной"),
                tr("Светлая тема Windows и приложений."),
                '\u{e706}',
                rgb(247, 249, 252),
                rgb(220, 230, 241),
                rgb(242, 157, 31),
            ),
            (
                tr("Тёмный"),
                tr("Тёмная тема Windows и приложений."),
                '\u{e793}',
                rgb(49, 53, 62),
                rgb(20, 23, 28),
                Color32::WHITE,
            ),
            (
                tr("Ночной"),
                tr("Тёмная тема и тёплый фильтр до выхода из VelaDock."),
                '\u{e708}',
                rgb(75, 52, 22),
                rgb(30, 19, 10),
                rgb(255, 185, 64),
            ),
        ];
        let mut info = modes[current].1;
        let width = (u.available_width() - 20.) / 3.;
        u.horizontal(|u| {
            u.spacing_mut().item_spacing.x = 10.;
            for (i, (name, description, code, top, bottom, mark)) in modes.into_iter().enumerate() {
                let (r, b) = u.allocate_exact_size(vec2(width, 94.), Sense::click());
                let screen = Rect::from_min_size(r.min, vec2(width, 69.));
                swatch(u, screen, top, bottom);
                let hot = b.hovered() || b.has_focus();
                if hot {
                    info = description;
                }
                let k = effects::tween(u, b.id.with("hot"), f32::from(hot), 0.13, OUT);
                u.painter().rect_stroke(
                    screen,
                    8,
                    Stroke::new(1. + k, fg.gamma_multiply(0.13).lerp_to_gamma(BLUE, k)),
                    StrokeKind::Inside,
                );
                tiles::glyph(
                    u,
                    screen.center(),
                    code,
                    ["☀", "◐", "☾"][i],
                    25. + 2. * k,
                    mark,
                );
                let checked =
                    effects::tween(u, b.id.with("choice"), f32::from(i == current), 0.16, OUT);
                if checked > 0. {
                    let at = screen.right_top() + vec2(-13., 13.);
                    u.painter().circle_filled(at, 8. * checked, BLUE);
                    tiles::glyph(u, at, '\u{e73e}', "✓", 9. * checked, Color32::WHITE);
                }
                text(u, r.center_bottom() - vec2(0., 10.), name, 11.5, fg);
                b.widget_info(|| {
                    WidgetInfo::selected(WidgetType::RadioButton, true, i == current, name)
                });
                if b.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.err = self.set_display_mode(i).err().unwrap_or_default();
                }
            }
        });
        u.weak(info);
        if !self.err.is_empty() {
            u.colored_label(RED, &self.err);
            if u.link(tr("Ночной свет Windows")).clicked() {
                shell::open("ms-settings:nightlight");
            }
        }
    }
    pub(super) fn compact_settings(&mut self, u: &mut Ui) {
        let (area, _) = u.allocate_exact_size(vec2(u.available_width(), 376.), Sense::hover());
        let rect = area.shrink2(vec2(4., 0.));
        let p = u.painter();
        let fg = u.visuals().text_color();
        let mut at = rect.left_top();
        at.x += 4.;
        let soft = fg.gamma_multiply(0.66);
        let block = fg.gamma_multiply(if u.visuals().dark_mode { 0.068 } else { 0.052 });
        p.text(
            at + vec2(0., 17.),
            Align2::LEFT_CENTER,
            tr("Настройки"),
            strong(21.),
            fg,
        );
        for (i, code, alt, label) in [
            (0, '\u{e711}', "×", tr("Закрыть")),
            (1, '\u{e713}', "⚙", tr("Все настройки")),
        ] {
            let c = rect.right_top() + vec2(-15. - i as f32 * 35., 17.);
            let r = Rect::from_center_size(c, Vec2::splat(30.));
            let resp = u
                .interact(r, u.id().with(label), Sense::click())
                .on_hover_text(label)
                .on_hover_cursor(CursorIcon::PointingHand);
            let k = effects::tween(
                u,
                resp.id.with("highlight"),
                f32::from(resp.hovered() || resp.has_focus()),
                0.14,
                OUT,
            );
            p.circle_filled(
                c,
                15.,
                if i == 0 { RED } else { self.accent() }.gamma_multiply(0.18 * k),
            );
            tiles::glyph(u, c, code, alt, if i == 0 { 12. } else { 16. }, soft);
            if resp.clicked() {
                if i == 0 {
                    self.dismiss()
                } else {
                    self.go("options")
                };
                return;
            }
        }
        p.text(
            at + vec2(0., 61.),
            Align2::LEFT_CENTER,
            tr("Оформление"),
            FontId::proportional(12.),
            soft,
        );
        let theme_box = Rect::from_min_size(rect.min + vec2(0., 76.), vec2(rect.width(), 82.));
        p.rect_filled(theme_box, 12, block);
        let step = (theme_box.width() - 12.) / 5.;
        for (index, (theme, title, light, dark)) in [
            (2, "Black", rgb(32, 32, 36), rgb(28, 28, 31)),
            (3, "White", rgb(255, 255, 255), rgb(241, 241, 245)),
            (0, "Liquid", rgb(76, 86, 113), rgb(29, 42, 61)),
            (1, "iOS", rgb(85, 120, 175), rgb(25, 29, 44)),
            (4, "Midnight", rgb(40, 45, 62), rgb(13, 14, 19)),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                theme_box.min + vec2(6. + step * index as f32, 5.),
                vec2(step, 72.),
            );
            let response = u
                .interact(r, u.id().with(("theme", theme)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let selected = self.cfg.theme == theme;
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, selected, title)
            });
            let k = effects::tween(u, response.id.with("check"), f32::from(selected), 0.16, OUT);
            let hover = effects::tween(
                u,
                response.id.with("lift"),
                f32::from(response.hovered()),
                0.16,
                OUT,
            );
            let sample = Rect::from_center_size(
                r.center_top() + vec2(0., 27. - 1.5 * hover),
                vec2(step - 8., 44.),
            );
            swatch(u, sample, light, dark);
            p.rect_stroke(
                sample,
                8,
                Stroke::new(1_f32, fg.gamma_multiply(0.09)),
                StrokeKind::Inside,
            );
            if k > 0. {
                p.rect_stroke(
                    sample.expand(1.5),
                    9,
                    Stroke::new(2_f32, self.accent().gamma_multiply(k)),
                    StrokeKind::Inside,
                );
                let center = sample.center();
                let mark = [vec2(-5., 0.), vec2(-1.5, 3.5), vec2(5., -4.)].map(|v| center + v * k);
                p.add(Shape::line(
                    mark.to_vec(),
                    Stroke::new(1.7_f32, if theme == 3 { BLUE } else { Color32::WHITE }),
                ));
            }
            text(
                u,
                r.center_bottom() - vec2(0., 10.),
                title,
                10.5,
                if selected { fg } else { soft },
            );
            if response.clicked() {
                self.cfg.style.clear = 0;
                self.cfg.theme = theme;
                self.save();
            }
        }
        p.text(
            at + vec2(0., 183.),
            Align2::LEFT_CENTER,
            tr("Панель"),
            FontId::proportional(12.),
            soft,
        );
        let box_rect = Rect::from_min_size(rect.min + vec2(0., 198.), vec2(rect.width(), 178.));
        p.rect_filled(box_rect, 12, block);
        for (i, title) in [tr("Размер"), tr("Часы"), tr("Автозапуск"), tr("Окно")]
            .iter()
            .enumerate()
        {
            let row = Rect::from_min_size(
                box_rect.min + vec2(12., 44.5 * i as f32),
                vec2(box_rect.width() - 24., 44.5),
            );
            p.text(
                row.left_center(),
                Align2::LEFT_CENTER,
                *title,
                FontId::proportional(15.),
                fg,
            );
            if i > 0 {
                p.hline(
                    row.x_range(),
                    row.top(),
                    Stroke::new(1_f32, fg.gamma_multiply(0.09)),
                );
            }
            match i {
                0 => {
                    if let Some(n) = segments(u, row, title, &["S", "M", "L"], self.cfg.size) {
                        self.cfg.size = n;
                        self.cfg.style.height = 0;
                    }
                }
                1 => {
                    if let Some(n) = segments(
                        u,
                        row,
                        title,
                        &[tr("24 ч"), tr("12 ч")],
                        usize::from(self.cfg.use12),
                    ) {
                        self.cfg.use12 = n == 1;
                    }
                }
                2 => {
                    let mut run = shell::startup();
                    let b =
                        Rect::from_center_size(row.right_center() - vec2(22., 0.), vec2(44., 26.));
                    let resp = u.interact(row, u.id().with("boot"), Sense::click());
                    if effects::switch_at(u, b, resp, &mut run, title).changed()
                        && let Err(e) = shell::autorun(run)
                    {
                        self.alert(&short(&e.to_string(), 24));
                    }
                }
                _ => {
                    for (i, name, icon) in [
                        (0, tr("Выйти из VelaDock"), '\u{e711}'),
                        (1, tr("Свернуть настройки"), '\u{e70d}'),
                    ] {
                        let c = row.right_center() - vec2(16. + i as f32 * 41., 0.);
                        let b = Rect::from_center_size(c, Vec2::splat(32.));
                        let resp = u
                            .interact(b, u.id().with(name), Sense::click())
                            .on_hover_text(name)
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let ink = if i == 0 { RED } else { soft };
                        p.circle_filled(
                            c,
                            16.,
                            ink.gamma_multiply(if resp.hovered() { 0.26 } else { 0.12 }),
                        );
                        tiles::glyph(u, c, icon, if i == 0 { "×" } else { "⌄" }, 12., ink);
                        if resp.clicked() {
                            if i == 0 {
                                self.quit = true;
                            } else {
                                self.dismiss();
                            }
                        }
                    }
                }
            }
        }
    }
}
