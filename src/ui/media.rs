use super::*;

use veladock::motion::{OUT, RISE};

pub(super) fn symbol(ui: &mut Ui, code: char, fallback: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(17.), Sense::hover());
    let ink = ui
        .visuals()
        .selection
        .stroke
        .color
        .lerp_to_gamma(ui.visuals().text_color(), 0.32);
    tiles::glyph(ui, r.center(), code, fallback, 16., ink);
}

fn feedback(ui: &Ui, id: Id, at: Pos2, radius: f32, hot: bool, color: Color32) -> f32 {
    let down = hot && ui.input(|i| i.pointer.primary_down() || i.pointer.primary_clicked());
    if down {
        ui.ctx().request_repaint();
    }
    let hover = effects::tween(ui, id.with("over"), f32::from(hot), 0.15, OUT);
    let press = effects::tween(
        ui,
        id.with("down"),
        f32::from(down),
        if down { 0. } else { 0.18 },
        RISE,
    );
    ui.painter().circle_filled(
        at,
        radius * (1. + 0.12 * hover),
        color.gamma_multiply(0.11 * hover + 0.14 * press),
    );
    1. + 0.05 * hover - 0.17 * press
}

fn meter(ui: &Ui, center: Pos2, side: f32, elapsed: f32, ink: Color32) {
    for i in 0..5 {
        let x = (i as f32 - 2.) * 0.2 * side;
        let height = veladock::motion::equalizer(elapsed, i) * 0.5 * side;
        ui.painter().rect_filled(
            Rect::from_center_size(center + vec2(x, 0.), vec2(side * 0.11667, height)),
            2,
            ink,
        );
    }
    ui.ctx().request_repaint();
}

pub(super) fn play(p: &Painter, pt: Pos2, h: f32, playing: bool, fg: Color32) {
    if playing {
        for sign in [-1., 1.] {
            p.rect_filled(
                Rect::from_center_size(pt + vec2(sign * h * 0.25, 0.), vec2(h * 0.26, h)),
                h * 0.08,
                fg,
            );
        }
    } else {
        let points = [vec2(-0.32, -0.57), vec2(0.62, 0.), vec2(-0.32, 0.57)].map(|v| pt + v * h);
        p.add(Shape::convex_polygon(points.to_vec(), fg, Stroke::NONE));
    }
}
fn skip(p: &Painter, pt: Pos2, h: f32, dir: f32, fg: Color32) {
    for n in [-0.31, 0.31] {
        let points = [vec2(-0.32, -0.49), vec2(0.39, 0.), vec2(-0.32, 0.49)]
            .map(|v| pt + vec2((v.x + n) * dir, v.y) * h);
        p.add(Shape::convex_polygon(points.to_vec(), fg, Stroke::NONE));
    }
}
pub(super) fn speaker(p: &Painter, c: Pos2, s: f32, color: Color32, muted: bool) {
    p.circle_filled(c, 10. * s, color.gamma_multiply(0.09));
    let stroke = Stroke::new(1.3 * s, color);
    p.add(Shape::closed_line(
        [
            (-6., -2.),
            (-4., -2.),
            (-0.4, -5.),
            (-0.4, 5.),
            (-4., 2.),
            (-6., 2.),
        ]
        .map(|(x, y)| c + vec2(x, y) * s)
        .to_vec(),
        stroke,
    ));
    if muted {
        p.line_segment([c + vec2(-6., -6.) * s, c + vec2(6., 6.) * s], stroke);
    } else {
        for r in [3.5, 6.5] {
            p.add(Shape::line(
                (0..=8)
                    .map(|i| c + Vec2::angled((i as f32 - 4.) * 0.17) * r * s)
                    .collect(),
                stroke,
            ));
        }
    }
}

impl Dock {
    pub(super) fn refresh_mixer(&mut self) {
        match crate::audio::Mixer::read() {
            Ok(mixer) => self.mixer = Some(mixer),
            Err(e) => {
                self.mixer = None;
                self.err = e.to_string();
            }
        }
    }
    pub(super) fn mixer_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|u| {
            let level = self.m.volume.unwrap_or_default();
            let mut v = (level * 100.).round();
            symbol(u, if self.m.muted { '\u{e74f}' } else { '\u{e767}' }, "♪");
            u.strong(tr("Громкость"));
            u.spacing_mut().slider_width = 214.;
            if u.add_enabled(
                self.m.volume.is_some(),
                Slider::new(&mut v, 0.0..=100.).integer().suffix("%"),
            )
            .changed()
            {
                match metrics::volume(v / 100.) {
                    Ok(()) => {
                        self.m.volume = Some(v / 100.);
                        self.m.muted = false
                    }
                    Err(e) => self.err = e.to_string(),
                }
            }
        });
        ui.horizontal_wrapped(|u| {
            for (mic, title, muted) in [
                (false, tr("Выход"), self.m.muted),
                (true, tr("Микрофон"), self.m.mic_muted.unwrap_or(false)),
            ] {
                symbol(
                    u,
                    match (mic, muted) {
                        (true, true) => '\u{ec3c}',
                        (true, false) => '\u{e720}',
                        (false, true) => '\u{e74f}',
                        _ => '\u{e767}',
                    },
                    if mic { "M" } else { "♪" },
                );
                if u.selectable_label(
                    !muted,
                    format!("{title}   {}", if muted { tr("выкл") } else { tr("вкл") }),
                )
                .clicked()
                {
                    match metrics::mute(mic) {
                        Err(e) => self.err = e.to_string(),
                        Ok(()) if mic => self.m.mic_muted = Some(!muted),
                        Ok(()) => self.m.muted = !muted,
                    }
                }
            }
            if u.link(tr("Настройки Windows")).clicked() {
                shell::open("ms-settings:sound");
            }
        });
        let Some(mixer) = self.mixer.as_mut() else {
            return;
        };
        ui.separator();
        ui.horizontal(|u| {
            symbol(u, '\u{e7f5}', "♫");
            u.strong(tr("Устройства вывода"));
        });
        let mut change = None;
        for output in &mixer.outputs {
            if ui
                .radio(output.selected, short(&output.name, 57))
                .on_hover_text(&output.name)
                .clicked()
                && !output.selected
            {
                change = Some(output.id.clone());
            }
        }
        ui.separator();
        ui.horizontal(|u| {
            symbol(u, '\u{e9e9}', "≋");
            u.strong(tr("Громкость приложений"));
        });
        if mixer.channels.is_empty() {
            ui.weak(tr("Сейчас нет звуковых сеансов"));
        }
        for channel in &mut mixer.channels {
            ui.horizontal(|u| {
                symbol(
                    u,
                    if channel.muted {
                        '\u{e74f}'
                    } else {
                        '\u{e995}'
                    },
                    "♪",
                );
                u.add_sized(
                    [125., 22.],
                    Label::new(short(&channel.name, 17))
                        .halign(Align::Min)
                        .truncate(),
                );
                u.spacing_mut().slider_width = 172.;
                let mut v = channel.volume * 100.;
                if u.add(Slider::new(&mut v, 0.0..=100.).integer().suffix("%"))
                    .changed()
                    && let Err(e) = channel.gain(v / 100.)
                {
                    self.err = e.to_string();
                }
                if u.button(if channel.muted {
                    tr("Включить")
                } else {
                    tr("Без звука")
                })
                .clicked()
                    && let Err(e) = channel.toggle()
                {
                    self.err = e.to_string();
                }
            });
        }
        if let Some(id) = change {
            match crate::audio::select(&id) {
                Ok(()) => {
                    self.err.clear();
                    self.refresh_mixer();
                }
                Err(e) => {
                    self.err = veladock::local_format!(
                        "Выберите устройство в настройках Windows. {e}",
                        "Choose a device in Windows Settings. {e}"
                    )
                }
            }
        }
    }

    fn playback_progress(&self, running: bool) -> f32 {
        let song = &self.m.song;
        if running && song.duration > 0 {
            (song.progress
                + self
                    .m
                    .sampled
                    .map_or(0., |at| at.elapsed().as_secs_f32().min(1.1))
                    / song.duration as f32)
                .min(1.)
        } else {
            song.progress
        }
    }

    pub(super) fn player_panel(&mut self, ui: &mut Ui) {
        let song = &self.m.song;
        let fg = ui.visuals().text_color();
        let accent = self.accent();
        let running = song.playing && effects::enabled(ui);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
        let cover = Rect::from_min_size(row.min, Vec2::splat(112.));
        if let Some(tex) = &self.cover {
            tiles::image_at(ui, tex, cover, 15.);
        } else {
            ui.painter()
                .rect_filled(cover, 15, accent.gamma_multiply(0.14));
            tiles::glyph(ui, cover.center(), '\u{e8d6}', "♪", 38., fg);
        }
        if running {
            let at = cover.right_bottom() - vec2(17., 17.);
            ui.painter()
                .circle_filled(at, 12., Color32::from_black_alpha(162));
            meter(
                ui,
                at,
                15.,
                song.started.map_or(0., |t| t.elapsed().as_secs_f32()),
                Color32::WHITE,
            );
        }
        let x = cover.right() + 18.;
        let width = row.right() - x;
        let title = if song.title.is_empty() {
            tr("Нет активного плеера")
        } else {
            &song.title
        };
        tiles::line(
            ui.painter(),
            pos2(x, row.top() + 15.),
            width,
            title,
            strong(19.),
            fg,
        );
        tiles::line(
            ui.painter(),
            pos2(x, row.top() + 39.),
            width,
            &song.artist,
            FontId::proportional(14.),
            fg.gamma_multiply(0.7),
        );
        for (dir, key, label) in [
            (-1, VK_MEDIA_PREV_TRACK, tr("Предыдущий трек")),
            (
                0,
                VK_MEDIA_PLAY_PAUSE,
                if song.playing {
                    tr("Пауза")
                } else {
                    tr("Воспроизвести")
                },
            ),
            (1, VK_MEDIA_NEXT_TRACK, tr("Следующий трек")),
        ] {
            let at = pos2(x + width * 0.5 + dir as f32 * 64., row.bottom() - 28.);
            let hit = Rect::from_center_size(at, Vec2::splat(50.));
            let resp = ui
                .interact(hit, ui.id().with(("transport", dir)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            let k = feedback(
                ui,
                resp.id,
                at,
                24.,
                resp.hovered() || resp.has_focus(),
                accent,
            );
            if dir == 0 {
                ui.painter().circle_filled(at, 23. * k, fg);
                play(
                    ui.painter(),
                    at,
                    18. * k,
                    song.playing,
                    if ui.visuals().dark_mode {
                        rgb(24, 24, 34)
                    } else {
                        Color32::WHITE
                    },
                );
            } else {
                skip(ui.painter(), at, 14. * k, dir as f32, fg);
            }
            if resp.on_hover_text(label).clicked() {
                shell::shortcut(&[key]);
            }
        }
        let length = song.duration;
        let mut progress = self.playback_progress(running);
        ui.horizontal(|u| {
            let stamp = if length >= 3600 { 62. } else { 40. };
            u.spacing_mut().slider_width =
                (u.available_width() - 2. * (stamp + u.spacing().item_spacing.x)).max(40.);
            u.add_sized(
                [stamp, 22.],
                Label::new(duration((length as f32 * progress) as u64)),
            );
            let r = u.add_enabled(
                length > 0,
                Slider::new(&mut progress, 0.0..=1.)
                    .show_value(false)
                    .trailing_fill(true),
            );
            if r.drag_stopped() || r.changed() && !r.dragged() {
                metrics::seek(progress);
            }
            if r.changed() {
                self.m.song.progress = progress;
            }
            u.add_sized([stamp, 22.], Label::new(duration(length)));
        });
    }

    pub(super) fn media_tile(&mut self, ui: &Ui, r: Rect, id: &str, fg: Color32) {
        let p = ui.painter();
        let song = &self.m.song;
        let elapsed = song
            .started
            .map_or(0., |start| start.elapsed().as_secs_f32());
        let running = song.playing && effects::enabled(ui);
        let progress = self.playback_progress(running);
        let s = r.height() / 52.;
        let pulse = |at: Pos2, slot: i8| {
            let hit = Rect::from_center_size(at, vec2(30. * s, r.height()));
            feedback(
                ui,
                ui.id().with((id, slot)),
                at,
                14. * s,
                ui.rect_contains_pointer(hit),
                fg,
            )
        };
        let c = r.center();
        let h = r.height();
        let tint = fg.gamma_multiply(0.1);
        if id == "Now Playing Mini" {
            let k = pulse(c, 0);
            arc(ui, c, h * 0.36, 1., tint);
            arc(ui, c, h * 0.36, progress, fg);
            if running && !ui.rect_contains_pointer(r) {
                meter(ui, c, 18. * s, elapsed, fg);
            } else {
                play(p, c, 12. * s * k, song.playing, fg);
            }
            return;
        }
        let compact = id.ends_with("(compact)");
        let bar = id == "Now Playing Bar";
        let cover = Rect::from_min_size(r.min + vec2(6., 6.) * s, Vec2::splat(h - 12. * s));
        if let Some(art) = &self.cover {
            p.add(Shape::from(
                egui::epaint::RectShape::filled(cover, 7, Color32::WHITE)
                    .with_texture(art.id(), Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))),
            ));
        } else {
            p.rect_filled(cover, 7, tint);
            let source = Path::new(&song.source)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let path = self
                .apps
                .iter()
                .find(|app| !source.is_empty() && stem(&app.path).eq_ignore_ascii_case(source))
                .map(|app| app.path.clone());
            if !path.is_some_and(|path| self.icon_at(ui, &path, cover.shrink(3. * s))) {
                text(ui, cover.center(), "♪", 22. * s, fg);
            }
        }
        let song = &self.m.song;
        if running {
            let center = cover.right_bottom() - vec2(7., 7.) * s;
            p.circle_filled(center, 9.5 * s, Color32::from_black_alpha(172));
            meter(ui, center, 11. * s, elapsed, Color32::WHITE);
        }
        let x = cover.right() + 7. * s;
        let right = r.right() - 21. * s;
        let mut buttons = right;
        if !compact {
            let at = pos2(right, c.y);
            skip(p, at, 10. * s * pulse(at, 1), 1., fg);
            buttons -= 30. * s;
        }
        let k = pulse(pos2(buttons, c.y), 0);
        if !bar {
            p.circle_filled(pos2(buttons, c.y), 13. * s * k, fg);
        }
        play(
            p,
            pos2(buttons, c.y),
            if bar { 10. } else { 12. } * s * k,
            song.playing,
            if bar {
                fg
            } else if self.light_tile() {
                Color32::WHITE
            } else {
                rgb(27, 24, 40)
            },
        );
        if !bar && !compact {
            buttons -= 30. * s;
            let at = pos2(buttons, c.y);
            skip(p, at, 10. * s * pulse(at, -1), -1., fg);
        }
        let end = buttons - 15. * s;
        let info = Rect::from_min_max(pos2(x, r.top()), pos2(end, r.bottom()));
        let p = p.with_clip_rect(p.clip_rect().intersect(info));
        let line = |value: &str, y: f32, font: FontId, color: Color32| {
            let text = p.layout_no_wrap(value.to_owned(), font, color);
            let at = pos2(x, y - text.size().y * 0.5);
            let width = text.size().x;
            let loop_width = width + 32. * s;
            let distance = elapsed * 26. * s;
            if running && width > info.width() && distance < loop_width * 3. {
                let pos = at - vec2(distance % loop_width, 0.);
                p.galley(pos, text.clone(), color);
                p.galley(pos + vec2(loop_width, 0.), text, color);
            } else {
                p.galley(at, text, color);
            }
        };
        line(
            if song.title.is_empty() {
                tr("Нет трека")
            } else {
                &song.title
            },
            c.y - 8. * s,
            strong(12. * s),
            fg,
        );
        if bar {
            let base = Rect::from_min_max(pos2(x, c.y + 8. * s), pos2(end, c.y + 12. * s));
            p.rect_filled(base, 2, tint);
            p.rect_filled(
                Rect::from_min_size(base.min, vec2(base.width() * progress, base.height())),
                2,
                fg,
            );
        } else {
            line(
                &song.artist,
                c.y + 9. * s,
                FontId::proportional(10.5 * s),
                fg.gamma_multiply(0.7),
            );
        }
    }
    pub(super) fn media_click(&mut self, r: Rect, id: &str, pos: Pos2) {
        let s = r.height() / 52.;
        let from_right = (r.right() - pos.x) / s;
        let compact = id.ends_with("(compact)");
        let key = if id == "Now Playing Mini" || (compact && from_right < 41.) {
            VK_MEDIA_PLAY_PAUSE
        } else if !compact && from_right < 36. {
            VK_MEDIA_NEXT_TRACK
        } else if !compact && from_right < 66. {
            VK_MEDIA_PLAY_PAUSE
        } else if id == "Now Playing" && from_right < 97. {
            VK_MEDIA_PREV_TRACK
        } else if id == "Now Playing Bar" && pos.y > r.center().y && pos.x >= r.left() + 53. * s {
            metrics::seek((pos.x - r.left() - 53. * s) / (r.width() - 119. * s));
            return;
        } else {
            self.go(id);
            return;
        };
        shell::shortcut(&[key]);
    }
}
