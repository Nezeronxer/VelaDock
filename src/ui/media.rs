use super::*;

fn play(p: &Painter, pt: Pos2, h: f32, playing: bool, fg: Color32) {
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
impl Dock {
    pub(super) fn media_tile(&self, ui: &Ui, r: Rect, id: &str, fg: Color32) {
        let p = ui.painter();
        let song = &self.m.song;
        let c = r.center();
        let h = r.height();
        let s = h / 52.;
        let tint = fg.gamma_multiply(0.1);
        if id == "Now Playing Mini" {
            arc(ui, c, h * 0.36, 1., tint);
            arc(ui, c, h * 0.36, song.progress, fg);
            play(p, c, 12. * s, song.playing, fg);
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
            text(ui, cover.center(), "♪", 22. * s, fg);
        }
        let x = cover.right() + 7. * s;
        let right = r.right() - 21. * s;
        let mut buttons = right;
        if !compact {
            skip(p, pos2(right, c.y), 10. * s, 1., fg);
            buttons -= 30. * s;
        }
        if !bar {
            p.circle_filled(pos2(buttons, c.y), 14. * s, tint);
        }
        play(
            p,
            pos2(buttons, c.y),
            if bar { 10. } else { 12. } * s,
            song.playing,
            fg,
        );
        if !bar && !compact {
            buttons -= 30. * s;
            skip(p, pos2(buttons, c.y), 10. * s, -1., fg);
        }
        let end = buttons - 15. * s;
        let info = Rect::from_min_max(pos2(x, r.top()), pos2(end, r.bottom()));
        let p = p.with_clip_rect(p.clip_rect().intersect(info));
        let n = ((end - x) / (6.6 * s)).max(1.) as usize;
        p.text(
            pos2(x, c.y - 8. * s),
            Align2::LEFT_CENTER,
            if song.title.is_empty() {
                "Нет трека".to_string()
            } else {
                short(&song.title, n)
            },
            strong(12. * s),
            fg,
        );
        if bar {
            let base = Rect::from_min_max(pos2(x, c.y + 8. * s), pos2(end, c.y + 12. * s));
            p.rect_filled(base, 2, tint);
            p.rect_filled(
                Rect::from_min_size(base.min, vec2(base.width() * song.progress, base.height())),
                2,
                fg,
            );
        } else {
            p.text(
                pos2(x, c.y + 9. * s),
                Align2::LEFT_CENTER,
                short(&song.artist, n + 1),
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
