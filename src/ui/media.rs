use super::*;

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
        ui.strong(tr("Устройства вывода"));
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
        ui.strong(tr("Громкость приложений"));
        if mixer.channels.is_empty() {
            ui.weak(tr("Сейчас нет звуковых сеансов"));
        }
        for channel in &mut mixer.channels {
            ui.horizontal(|u| {
                u.add_sized([150., 22.], Label::new(short(&channel.name, 19)));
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

    pub(super) fn media_tile(&mut self, ui: &Ui, r: Rect, id: &str, fg: Color32) {
        let p = ui.painter();
        let song = self.m.song.clone();
        let elapsed = song
            .started
            .map_or(0., |start| start.elapsed().as_secs_f32());
        let running = song.playing && effects::enabled(ui);
        let progress = if running && song.duration > 0 {
            (song.progress
                + self
                    .m
                    .sampled
                    .map_or(0., |at| at.elapsed().as_secs_f32().min(1.1))
                    / song.duration as f32)
                .min(1.)
        } else {
            song.progress
        };
        let c = r.center();
        let h = r.height();
        let s = h / 52.;
        let tint = fg.gamma_multiply(0.1);
        if id == "Now Playing Mini" {
            arc(ui, c, h * 0.36, 1., tint);
            arc(ui, c, h * 0.36, progress, fg);
            if running && !ui.rect_contains_pointer(r) {
                meter(ui, c, 18. * s, elapsed, fg);
            } else {
                play(p, c, 12. * s, song.playing, fg);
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
        if running {
            let center = cover.right_bottom() - vec2(7., 7.) * s;
            p.circle_filled(center, 9.5 * s, Color32::from_black_alpha(172));
            meter(ui, center, 11. * s, elapsed, Color32::WHITE);
        }
        let x = cover.right() + 7. * s;
        let right = r.right() - 21. * s;
        let mut buttons = right;
        if !compact {
            skip(p, pos2(right, c.y), 10. * s, 1., fg);
            buttons -= 30. * s;
        }
        if !bar {
            p.circle_filled(pos2(buttons, c.y), 13. * s, fg);
        }
        play(
            p,
            pos2(buttons, c.y),
            if bar { 10. } else { 12. } * s,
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
            skip(p, pos2(buttons, c.y), 10. * s, -1., fg);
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
