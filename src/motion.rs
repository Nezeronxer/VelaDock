//! Motion is measured in seconds, independent of the display refresh rate.
#[derive(Clone, Copy, Debug)]
pub struct Curve(pub f32, pub f32, pub f32, pub f32);

pub const RISE: Curve = Curve(0.23, 1., 0.32, 1.);
pub const GLIDE: Curve = Curve(0.25, 0.46, 0.45, 0.94);
pub const PRESS: Curve = Curve(0.32, 0.72, 0., 1.);
pub const OUT: Curve = Curve(0., 0., 0.58, 1.);
pub const IN: Curve = Curve(0.42, 0., 1., 1.);

impl Curve {
    pub fn at(self, t: f32) -> f32 {
        if t <= 0. || t >= 1. {
            return t.clamp(0., 1.);
        }
        let cubic = |a: f32, b: f32, u: f32| {
            let v = 1. - u;
            3. * u * v * (a * v + b * u) + u * u * u
        };
        let (mut low, mut high) = (0., 1.);
        // Invert the time component even when one tangent is vertical.
        for _ in 0..16 {
            let u = (low + high) / 2.;
            if cubic(self.0, self.2, u) < t {
                low = u;
            } else {
                high = u;
            }
        }
        cubic(self.1, self.3, (low + high) / 2.)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    at: f64,
    duration: f32,
    curve: Curve,
}

impl Tween {
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            at: 0.,
            duration: 0.,
            curve: OUT,
        }
    }
    pub fn goal(&self) -> f32 {
        self.to
    }
    fn value(&self, now: f64) -> f32 {
        if self.duration <= 0. || self.from == self.to || now - self.at >= self.duration as f64 {
            return self.to;
        }
        let t = self.curve.at((now - self.at) as f32 / self.duration);
        self.from + (self.to - self.from) * t
    }
    pub fn update(&mut self, now: f64, goal: f32, duration: f32, curve: Curve) -> f32 {
        if duration <= 0. {
            *self = Self::new(goal);
            return goal;
        }
        let value = self.value(now);
        if self.to != goal {
            *self = Self {
                from: value,
                to: goal,
                at: now,
                duration,
                curve,
            };
        }
        value
    }
}

pub fn preview_wait(open: bool, hovered: std::time::Duration) -> std::time::Duration {
    use std::time::Duration;
    if open {
        Duration::ZERO
    } else {
        Duration::from_millis(150).saturating_sub(hovered)
    }
}

pub fn lens(distance: f32, radius: f32) -> f32 {
    if distance.abs() >= radius {
        return 0.;
    }
    (1. + (std::f32::consts::PI * distance / radius).cos()) * 0.5
}

#[derive(Clone, Copy, Default)]
pub struct Water {
    pub front: f32,
    pub back: f32,
    pub bob: f32,
    pub bubbles: f32,
    last: Option<f64>,
}
impl Water {
    pub fn advance(&mut self, now: f64, charging: bool, active: bool) -> Option<f64> {
        if !active {
            self.last = Some(now);
            return None;
        }
        let interval = if charging { 1. / 16. } else { 1. / 8. };
        let elapsed = (now - *self.last.get_or_insert(now)).clamp(0., 0.5);
        if elapsed < interval {
            return Some(interval - elapsed);
        }
        // Other widgets may redraw at the monitor rate. Keep the water on its own clock.
        let remainder = elapsed % interval;
        self.last = Some(now - remainder);
        let dt = (elapsed - remainder) as f32;
        let (a, b, f) = if charging {
            (21., 13., 0.55)
        } else {
            (8., 5., 0.3)
        };
        self.front = (self.front + a * dt) % 64.;
        self.back = (self.back + b * dt) % 64.;
        self.bob = (self.bob + f * dt) % 1.;
        if charging {
            self.bubbles += dt;
        }
        Some(interval - remainder)
    }
    pub fn wave(x: f32) -> f32 {
        let t = x.rem_euclid(16.) / 8. - 1.;
        let sign = if x.rem_euclid(32.) < 16. { -1. } else { 1. };
        sign * (1. - t * t)
    }
}

pub fn flip_angle(seconds: f32) -> f32 {
    let t = seconds / 0.260;
    if t < 1. {
        IN.at(t)
    } else {
        1. + OUT.at(t - 1.)
    }
}

pub fn attention(seconds: f32, animate: bool) -> u8 {
    if !animate || !(0. ..2.7).contains(&seconds) {
        return 82;
    }
    let half = seconds.rem_euclid(0.9) / 0.45;
    (56. + 72. * Curve(0.42, 0., 0.58, 1.).at(1. - (1. - half).abs())).round() as u8
}

pub fn equalizer(seconds: f32, bar: usize) -> f32 {
    let t = (seconds - bar.abs_diff(2) as f32 * 0.2).max(0.) % 0.9;
    let gain = if t < 0.3 {
        Curve(0.14, 0.73, 0.34, 1.).at(t / 0.3)
    } else {
        1. - Curve(0.65, 0.26, 0.82, 0.45).at((t - 0.3) / 0.3)
    };
    1. + gain * 0.8333
}

#[derive(Default)]
pub struct Magnifier {
    values: Vec<Tween>,
    pub slots: Vec<(f32, f32)>,
    pub extra: f32,
    entered: bool,
}

impl Magnifier {
    pub fn update(
        &mut self,
        now: f64,
        x: Option<f32>,
        cells: (usize, f32),
        growth: (f32, f32),
        speed: f32,
        expand: bool,
    ) -> bool {
        let (count, step) = cells;
        let (icon, mut max_scale) = growth;
        if !expand {
            // Without DirectComposition the surface is fixed. Leave a gap between neighbours.
            max_scale = max_scale.min(((step - 4.) / icon.max(1.) - 1.).max(0.));
        }
        let (duration, curve) = match (x.is_some(), self.entered) {
            (false, _) => (0.32, GLIDE),
            (true, false) => (0.26, GLIDE),
            (true, true) => (0.13, RISE),
        };
        self.entered = x.is_some();
        self.values.resize(count, Tween::new(0.));
        self.slots.clear();
        self.extra = 0.;
        let mut busy = false;
        for (i, tween) in self.values.iter_mut().enumerate() {
            let middle = (i as f32 + 0.5) * step;
            let goal = x.map_or(0., |p| lens(p - middle, 3.6 * step) * max_scale);
            let goal = if goal < 0.004 { 0. } else { goal };
            let value = tween.update(now, goal, duration * speed, curve);
            busy |= value != goal;
            let grow = if expand { icon * value } else { 0. };
            self.slots
                .push((middle + self.extra + grow * 0.5, 1. + value));
            self.extra += grow;
        }
        busy
    }

    pub fn nearest(&self, x: f32) -> Option<usize> {
        self.slots
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
            .map(|(i, _)| i)
    }
}

#[derive(Default)]
pub struct Row {
    ready: bool,
    items: std::collections::HashMap<String, Slot>,
}

struct Slot {
    x: Tween,
    opacity: Tween,
    width: f32,
    live: bool,
}

#[derive(Clone, Copy)]
pub struct Position {
    pub x: f32,
    pub opacity: f32,
    pub width: f32,
}

/// Preview an insertion without changing the saved order. The destination is in
/// the original coordinate system, as expected by Settings::insert.
pub fn drag_position(widths: &mut Vec<(&str, f32)>, key: &str, x: f32) -> usize {
    let mut start = 0.;
    let dest = widths
        .iter()
        .position(|&(_, w)| {
            start += w;
            x < start - w * 0.5
        })
        .unwrap_or(widths.len());
    if let Some(from) = widths.iter().position(|&(k, _)| k == key) {
        let item = widths.remove(from);
        widths.insert(dest - usize::from(from < dest), item);
    }
    dest
}

const LAYOUT: Curve = Curve(0.25, 0.1, 0.25, 1.);

impl Row {
    pub fn release(&mut self, key: &str, x: f32, now: f64) {
        if let Some(slot) = self.items.get_mut(key) {
            let goal = slot.x.goal();
            slot.x = Tween::new(x);
            slot.x.update(now, goal, 0.30, LAYOUT);
        }
    }
    pub fn layout<'a>(
        &mut self,
        now: f64,
        widths: impl Iterator<Item = (&'a str, f32)>,
        animate: bool,
    ) -> bool {
        let mut x = 0.;
        let mut moving = false;
        let play = animate && self.ready;
        for item in self.items.values_mut() {
            item.live = false;
        }
        for (key, width) in widths {
            let slot = match self.items.get_mut(key) {
                Some(existing) => existing,
                None => self.items.entry(key.to_owned()).or_insert_with(|| Slot {
                    x: Tween::new(x),
                    width,
                    opacity: Tween::new(if play { 0. } else { 1. }),
                    live: true,
                }),
            };
            slot.live = true;
            slot.width = width;
            let previous = slot.x.update(now, x, if play { 0.25 } else { 0. }, LAYOUT);
            moving |= previous != x;
            x += width;
        }
        self.items.retain(|_, slot| {
            let duration = if !play {
                0.
            } else if slot.live {
                0.12
            } else {
                0.2
            };
            let opacity = slot
                .opacity
                .update(now, f32::from(slot.live), duration, RISE);
            moving |= opacity != f32::from(slot.live);
            slot.live || opacity > 0.
        });
        self.ready = true;
        moving
    }

    pub fn position(&self, key: &str, now: f64) -> Option<Position> {
        self.items.get(key).map(|slot| Position {
            x: slot.x.value(now),
            opacity: slot.opacity.value(now),
            width: slot.width,
        })
    }

    pub fn departing(&self, now: f64) -> Vec<(String, Position)> {
        self.items
            .iter()
            .filter(|(_, v)| !v.live)
            .filter_map(|(k, _)| Some((k.clone(), self.position(k, now)?)))
            .collect()
    }
}

// An inward normal field for Direct2D. Neutral red/green at the centre keeps text behind the dock level.
pub fn glass_map(width: u32, height: u32, radius: u32) -> Option<Vec<u8>> {
    let count = width.checked_mul(height)?.checked_mul(4)?;
    if count == 0 || count > 32 * 1024 * 1024 {
        return None;
    }
    let (w, h) = (width as f32 * 0.5, height as f32 * 0.5);
    let edge = w.min(h);
    let radius = (radius as f32).min(edge);
    let mut out = vec![255u8; count as usize];
    for (j, row) in out.chunks_exact_mut(width as usize * 4).enumerate() {
        let y = j as f32 + 0.5 - h;
        for (i, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = i as f32 + 0.5 - w;
            let (dx, dy) = (x.abs() - w + radius, y.abs() - h + radius);
            let (nx, ny, depth) = if dx > 0. && dy > 0. {
                let l = (dx * dx + dy * dy).sqrt();
                (dx / l, dy / l, radius - l)
            } else if dx > dy {
                (1., 0., radius - dx)
            } else {
                (0., 1., radius - dy)
            };
            let strength = 126. * (1. - depth / (edge * 0.64)).clamp(0., 1.).powi(2);
            pixel[0] = (127.5 - x.signum() * nx * strength).round() as u8;
            pixel[1] = (127.5 - y.signum() * ny * strength).round() as u8;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn preview_waits_only_for_the_first_icon() {
        use super::preview_wait;
        use std::time::Duration;
        let ms = Duration::from_millis;
        assert_eq!(preview_wait(false, ms(0)), ms(150));
        assert_eq!(preview_wait(false, ms(149)), ms(1));
        assert_eq!(preview_wait(false, ms(150)), ms(0));
        assert_eq!(preview_wait(false, ms(500)), ms(0));
        assert_eq!(preview_wait(true, ms(0)), ms(0));
    }

    #[test]
    fn water_mirrors_the_two_surfaces_and_keeps_time_across_power_changes() {
        use super::Water;
        let mut w = Water::default();
        assert_eq!(w.advance(1., false, true), Some(0.125));
        assert_eq!(w.advance(1.0625, false, true), Some(0.0625));
        assert_eq!(w.front, 0.);
        w.advance(1.5, false, true);
        assert_eq!((w.front, w.back, w.bubbles), (4., 2.5, 0.));
        w.advance(9., true, false);
        assert_eq!((w.front, w.back, w.bubbles), (4., 2.5, 0.));
        w.advance(9.5, true, true);
        assert_eq!((w.front, w.back, w.bubbles), (14.5, 9., 0.5));
        assert_eq!(Water::wave(-8.), Water::wave(56.));
        assert_eq!(Water::wave(8.), -1.);
        assert_eq!(Water::wave(24.), 1.);
        assert_eq!(Water::wave(32.), 0.);
    }
    #[test]
    fn glass_bends_edges_and_rounds_corners_only() {
        let pixels = super::glass_map(120, 60, 18).unwrap();
        let at = |x: usize, y: usize| &pixels[(y * 120 + x) * 4..][..2];
        assert_eq!(at(60, 30), [128, 128]);
        assert!(at(0, 30)[0] > 230 && at(119, 30)[0] < 25);
        assert!(at(60, 0)[1] > 230 && at(60, 59)[1] < 25);
        assert!(at(5, 5).iter().all(|&v| v > 180));
        assert_eq!(super::glass_map(2, 2, 50).unwrap().len(), 16);
        assert!(super::glass_map(0, 23, 12).is_none());
        assert!(super::glass_map(u32::MAX, 100, 12).is_none());
    }
    use super::*;
    #[test]
    fn curve_solves_time_and_preserves_endpoints() {
        assert_eq!(PRESS.at(-0.1), 0.);
        assert_eq!(RISE.at(1.1), 1.);
        assert!((OUT.at(0.5) - 0.68464).abs() < 0.0001);
        for i in 0..101 {
            let t = i as f32 / 100.;
            assert!((IN.at(t) + OUT.at(1. - t) - 1.).abs() < 0.0001);
            assert!((Curve(0.23, 0.23, 0.5, 0.5).at(t) - t).abs() < 0.0001);
        }
    }
    #[test]
    fn reverse_during_motion_has_no_jump() {
        let mut m = Tween::new(0.);
        assert_eq!(m.update(2., 1., 0.26, GLIDE), 0.);
        let halfway = m.update(2.13, 1., 0.26, GLIDE);
        assert!((0.7..0.9).contains(&halfway));
        assert_eq!(m.update(2.13, 0., 0.32, RISE), halfway);
        assert!(m.update(2.17, 0., 0.32, RISE) < halfway);
        assert_eq!(m.update(2.45, 0., 0.32, RISE), 0.);
        assert_eq!(m.update(2.46, 1., 0., GLIDE), 1.);
    }
    #[test]
    fn pointer_hits_moving_icon_through_rise_and_return() {
        let mut row = Magnifier::default();
        let args = ((8, 50.), (32., 0.75));
        assert!(row.update(0., Some(175.), args.0, args.1, 1., true));
        for ms in [50, 150, 260, 310, 530, 630] {
            let cursor = (ms <= 260).then_some(175.);
            row.update(ms as f64 / 1000., cursor, args.0, args.1, 1., true);
            for (i, (x, _)) in row.slots.iter().enumerate() {
                assert_eq!(row.nearest(*x), Some(i));
            }
            if ms == 260 {
                assert_eq!(row.slots[3].1, 1.75);
                assert!(row.slots[2].1 > 1.);
            }
        }
        assert_eq!(row.extra, 0.);
    }

    #[test]
    fn fixed_surface_keeps_the_clock_and_volume_in_place_during_zoom() {
        let mut row = Magnifier::default();
        for (time, x) in [(0., 25.), (0.3, 25.), (0.4, 225.), (0.6, 225.)] {
            row.update(time, Some(x), (5, 50.), (32., 2.), 1., false);
            assert_eq!(row.extra, 0.);
            for (i, &(center, scale)) in row.slots.iter().enumerate() {
                assert_eq!(center, 25. + i as f32 * 50.);
                assert!(scale * 32. <= 46.);
            }
        }
        assert_eq!(row.slots[4].1 * 32., 46.);
    }

    #[test]
    fn drag_moves_neighbors_and_releases_from_the_cursor() {
        let mut row = Row::default();
        let mut items = vec![("a", 40.), ("b", 80.), ("c", 30.)];
        row.layout(0., items.iter().copied(), true);
        assert_eq!(drag_position(&mut items, "a", 91.), 2);
        assert_eq!(items[1].0, "a");
        assert!(row.layout(1., items.iter().copied(), true));
        row.release("a", 71., 1.3);
        assert_eq!(row.position("a", 1.3).unwrap().x, 71.);
        assert!((71. ..80.).contains(&row.position("a", 1.45).unwrap().x));
        assert_eq!(row.position("a", 1.61).unwrap().x, 80.);
        assert_eq!(drag_position(&mut items, "a", -2.), 0);
        assert_eq!(items[0].0, "a");
        assert_eq!(drag_position(&mut items, "new", 180.), 3);
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn removed_tiles_fade_once_and_neighbors_fill_the_gap() {
        let mut row = Row::default();
        assert!(!row.layout(0., [("a", 75.), ("b", 24.)].into_iter(), true));
        assert!(row.layout(1., [("b", 24.), ("c", 20.)].into_iter(), true));
        assert_eq!(row.position("c", 1.).unwrap().opacity, 0.);
        assert_eq!(row.position("c", 1.12).unwrap().opacity, 1.);
        let alpha = row.departing(1.05)[0].1.opacity;
        assert!(alpha > 0. && alpha < 1.);
        assert!((0. ..75.).contains(&row.position("b", 1.12).unwrap().x));
        assert!(!row.layout(1.26, [("b", 24.), ("c", 20.)].into_iter(), true));
        assert!(row.departing(1.26).is_empty());
        assert_eq!(row.position("b", 1.26).unwrap().x, 0.);
        assert!(!row.layout(2., [("a", 24.)].into_iter(), false));
        assert_eq!(row.position("a", 2.).unwrap().opacity, 1.);
        assert!(row.departing(2.).is_empty());
    }

    #[test]
    fn neighboring_icons_and_widget_keyframes() {
        assert_eq!(lens(0., 72.), 1.);
        assert_eq!(lens(-18., 72.), lens(18., 72.));
        assert!((lens(36., 72.) - 0.5).abs() < 1e-5);
        assert_eq!(lens(73., 72.), 0.);
        assert_eq!(flip_angle(0.), 0.);
        assert_eq!(flip_angle(0.26), 1.);
        assert_eq!(flip_angle(0.52), 2.);
        for i in 0..3 {
            let start = i as f32 * 0.9;
            assert_eq!(attention(start, true), 56);
            assert_eq!(attention(start + 0.45, true), 128);
        }
        assert_eq!(attention(2.7, true), 82);
        assert_eq!(attention(0.45, false), 82);
        assert_eq!(equalizer(0.3, 0), 1.);
        assert!((equalizer(0.3, 2) - 1.8333).abs() < 1e-4);
        assert_eq!(equalizer(0.5, 1), equalizer(0.5, 3));
    }
}
