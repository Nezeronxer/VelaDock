use crate::i18n::tr;
use crate::{Settings, known};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub fn panel_conflict(exe: &str, class: &str, rect: [i32; 4], screen: [i32; 4]) -> bool {
    // Smooth has separate drawing and input windows, both spanning the monitor.
    if class == "SmoothShell" && exe.eq_ignore_ascii_case("smooth.exe") {
        return rect == screen;
    }
    let [x, y, right, bottom] = rect;
    let width = i64::from(right) - i64::from(x);
    let height = i64::from(bottom) - i64::from(y);
    let wide = i64::from(screen[2]) - i64::from(screen[0]);
    let tall = i64::from(screen[3]) - i64::from(screen[1]);
    height > 0
        && height <= tall / 5
        && width >= wide / 5
        && width >= 3 * height
        && (y.abs_diff(screen[1]) <= 64 || bottom.abs_diff(screen[3]) <= 64)
        && [
            "smooth.exe",
            "rocketdock.exe",
            "nexus.exe",
            "nexus-ultimate.exe",
            "lumabar.exe",
            "mydockfinder.exe",
        ]
        .iter()
        .any(|name| exe.eq_ignore_ascii_case(name))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Style {
    pub display: usize,
    pub keep_taskbar: bool,
    pub align: i8,
    pub spacing: u8,
    pub padding: u8,
    pub radius: u8,
    pub height: u16,
    pub width: u16,
    pub full_width: bool,
    pub locked: bool,
    pub float: bool,
    pub desktop: bool,
    pub clean: bool,
    pub clear: u8,
    pub recordings: bool,
    pub accent: [u8; 3],
    pub previews: bool,
    pub names: bool,
    pub badges: bool,
    pub switcher: bool,
    pub start: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            display: 0,
            keep_taskbar: true,
            align: 0,
            spacing: 4,
            padding: 25,
            radius: 16,
            height: 0,
            width: 0,
            full_width: false,
            locked: false,
            float: false,
            desktop: false,
            clean: false,
            clear: 0,
            recordings: false,
            accent: [10, 132, 255],
            previews: true,
            names: true,
            badges: true,
            switcher: true,
            start: true,
        }
    }
}

impl Style {
    pub fn inset(&self, height: f32) -> f32 {
        (f32::from(self.padding) * 0.16)
            .round()
            .min(((height - 32.) * 0.5).floor().max(0.))
    }
    pub fn offset(&self, extra: f32) -> f32 {
        extra.max(0.) * (1. + f32::from(self.align)) / 2.
    }
    pub fn place(&self, screen: i32, strip: i32, panel: i32, anchor: Option<i32>) -> [i32; 4] {
        let bar = self.offset((screen - strip) as f32) as i32;
        if panel == 0 {
            return [bar, strip, 0, 0];
        }
        let left = anchor.map_or_else(
            || self.offset((screen - panel) as f32) as i32,
            |x| (bar + x - panel / 2).clamp(0, (screen - panel).max(0)),
        );
        let start = bar.min(left);
        [
            start,
            (bar + strip).max(left + panel) - start,
            bar - start,
            left - start,
        ]
    }
    pub fn strip_width(&self, natural: f32, screen: f32) -> f32 {
        if self.full_width {
            return screen;
        }
        let limit = if self.width == 0 {
            screen
        } else {
            f32::from(self.width).min(screen)
        };
        natural.max(130.).min(limit)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layout: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: tr("Основной").into(),
            layout: vec![],
        }
    }
}

impl Settings {
    pub fn compact_islands(&mut self) {
        self.theme = 4;
        self.size = 0;
        self.style.height = 0;
        self.style.clear = 3;
        self.style.radius = 20;
        self.style.spacing = 7;
        self.style.accent = [142, 128, 248];
        self.lift = 8;
    }

    pub fn height(&self) -> u16 {
        if self.style.height == 0 {
            [48, 60, 74][self.size]
        } else {
            self.style.height
        }
    }
    fn restore_layout(widgets: &mut Vec<String>) {
        let mut seen = HashSet::new();
        widgets.retain(|w| known(w) && seen.insert(w.clone()));
    }
    pub(crate) fn normalize_layout(&mut self) {
        self.style.display = self.style.display.min(2);
        self.style.clear = self.style.clear.min(3);
        self.style.align = self.style.align.clamp(-1, 1);
        self.style.spacing = self.style.spacing.min(24);
        self.style.padding = self.style.padding.min(100);
        self.style.radius = self.style.radius.min(50);
        if self.style.width > 0 {
            self.style.width = self.style.width.max(130);
        }
        if self.style.height > 0 {
            self.style.height = self.style.height.clamp(40, 112);
        }
        Self::restore_layout(&mut self.layout);
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        self.active = self.active.min(self.profiles.len() - 1);
        for p in &mut self.profiles {
            Self::restore_layout(&mut p.layout);
        }
    }
    // The active profile lives in layout to preserve existing settings files.
    pub fn switch(&mut self, index: usize) {
        if index != self.active && index < self.profiles.len() {
            self.profiles[self.active].layout = std::mem::take(&mut self.layout);
            self.layout = std::mem::take(&mut self.profiles[index].layout);
            self.active = index;
        }
    }
    pub fn duplicate(&mut self) {
        let index = self.profiles.len();
        self.profiles.push(Profile {
            name: crate::local_format!("Профиль {}", "Profile {}", index + 1),
            layout: self.layout.clone(),
        });
        self.switch(index);
    }
    pub fn remove_active(&mut self) {
        if self.profiles.len() > 1 {
            let index = self.active;
            self.switch(if index == 0 { 1 } else { index - 1 });
            self.profiles.remove(index);
            self.active = index.saturating_sub(1);
        }
    }
}

/// Slots 0–3 select the screen, window, region or folder. Slots 4–6 show thumbnails.
pub fn shot_slots(id: &str, separate: bool, count: usize) -> &'static [usize] {
    if id == "Recent Screenshots" {
        if count == 0 { &[3] } else { &[4, 5, 6] }
    } else if separate {
        &[0, 2, 1]
    } else {
        &[0, 1, 2, 3, 4, 5, 6][..4 + count.min(3)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn competing_bars_only_at_horizontal_edges() {
        let screen = [-1920, 0, 0, 1080];
        for y in [0, 1010] {
            assert!(panel_conflict(
                "Smooth.EXE",
                "",
                [-1650, y, -240, y + 64],
                screen
            ));
        }
        assert!(!panel_conflict(
            "editor.exe",
            "",
            [-1650, 0, -240, 64],
            screen
        ));
        assert!(!panel_conflict(
            "Smooth.exe",
            "",
            [-1650, 0, -240, 600],
            screen
        ));
        assert!(!panel_conflict(
            "Smooth.exe",
            "",
            [-1650, 400, -240, 465],
            screen
        ));
    }

    #[test]
    fn fullscreen_pair_requires_both_smooth_class_and_process() {
        let bounds = [0, 0, 1920, 1080];
        assert!(panel_conflict("smooth.exe", "SmoothShell", bounds, bounds));
        assert!(!panel_conflict(
            "smooth.exe",
            "SmoothShellHost",
            bounds,
            bounds
        ));
        assert!(!panel_conflict("other.exe", "SmoothShell", bounds, bounds));
    }
    #[test]
    fn compact_style_preserves_layout_and_taskbar_choice() {
        let mut cfg = Settings {
            mode: 0,
            top: true,
            ..Default::default()
        };
        cfg.style.height = 96;
        let order = cfg.layout.clone();
        cfg.compact_islands();
        assert_eq!(cfg.height(), 48);
        assert_eq!(cfg.style.clear, 3);
        assert!(cfg.top && cfg.mode == 0);
        assert_eq!(cfg.layout, order);
    }

    #[test]
    fn separate_screenshot_strip_keeps_the_three_capture_modes() {
        assert_eq!(shot_slots("Recent Screenshots", true, 0), [3]);
        assert_eq!(shot_slots("Recent Screenshots", true, 2), [4, 5, 6]);
        assert_eq!(shot_slots("Screenshot Capture", true, 2), [0, 2, 1]);
        assert_eq!(
            shot_slots("Screenshot Capture", false, 2),
            [0, 1, 2, 3, 4, 5]
        );
    }
    #[test]
    fn old_style_keeps_shortcuts_labels_and_badges() {
        let s: Style = serde_json::from_str(r#"{"radius":22}"#).unwrap();
        assert!(s.names && s.switcher && s.badges);
        assert_eq!(s.radius, 22);
        assert_eq!(s.inset(60.), 4.);
        let large = Style {
            padding: 100,
            ..Style::default()
        };
        assert_eq!(large.inset(40.), 4.);
        assert_eq!(large.inset(70.), 16.);
    }
    #[test]
    fn profiles_preserve_widgets_order_and_shared_data() {
        let mut s = Settings {
            layout: vec!["Clock".into()],
            notes: "Общая".into(),
            ..Default::default()
        };
        s.duplicate();
        s.insert("Timer", 0);
        let mut s: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        s.normalize_layout();
        s.switch(0);
        assert_eq!(s.layout, ["Clock"]);
        s.switch(1);
        assert_eq!(s.layout, ["Timer", "Clock"]);
        s.switch(99);
        s.remove_active();
        assert_eq!(s.layout, ["Clock"]);
        s.duplicate();
        s.layout.clear();
        s.switch(0);
        s.remove_active();
        s.remove_active();
        assert!(s.layout.is_empty());
        assert_eq!(s.notes, "Общая");
        assert_eq!((s.profiles.len(), s.active), (1, 0));
    }
    #[test]
    fn popups_stay_on_screen_without_moving_the_dock() {
        for align in [-1, 0, 1] {
            let s = Style {
                align,
                ..Default::default()
            };
            let original = s.place(1024, 800, 0, None)[0];
            for width in [230, 420, 1024] {
                for x in [None, Some(0), Some(120), Some(520), Some(799)] {
                    let [left, w, bar, panel] = s.place(1024, 800, width, x);
                    assert_eq!(bar + left, original);
                    assert!(
                        left >= 0
                            && panel >= 0
                            && bar >= 0
                            && panel + width <= w
                            && bar + 800 <= w
                            && left + w <= 1024
                    );
                }
            }
        }
    }
    #[test]
    fn strip_clamps_width_and_alignment() {
        let mut s = Settings::default();
        assert_eq!(s.style.offset(33.), 16.5);
        s.style.align = 9;
        s.style.width = 1;
        s.style.height = u16::MAX;
        s.style.clear = 99;
        s.profiles.clear();
        s.normalize_layout();
        assert_eq!(s.height(), 112);
        assert_eq!(s.style.clear, 3);
        assert_eq!(s.style.strip_width(700., 480.), 130.);
        assert_eq!(s.style.offset(150.), 150.);
        s.style.full_width = true;
        assert_eq!(s.style.strip_width(700., 480.), 480.);
        assert_eq!(s.profiles.len(), 1);
    }
}
