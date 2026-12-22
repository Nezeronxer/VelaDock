use super::*;
use veladock::launcher::{Item, START};

#[derive(Default)]
pub(super) struct State {
    pub(super) attention: HashMap<usize, Instant>,
    pub(super) selected: usize,
    pub(super) window: usize,
    pub(super) drag: Option<String>,
    over: Option<(String, Instant)>,
    remove: bool,
    folder: String,
    files: Vec<String>,
    pub(super) docs: Vec<String>,
    hung: Option<u32>,
    pub(super) stack: String,
    pub(super) bin: Option<Rect>,
    pub(super) bar: Option<Rect>,
    pub(super) hit: Option<Rect>,
    pub(super) pending: Vec<String>,
    pub(super) external: bool,
    front: Option<(HWND, Instant)>,
    shift: f32,
    row: veladock::motion::Row,
}
impl State {
    pub(super) fn stop_drag(&mut self) {
        self.drag = None;
        self.over = None;
        self.remove = false;
    }
}

impl Dock {
    fn drop_index(&self, p: Pos2) -> Option<usize> {
        let r = self.launch.bar?;
        if !self.launch.hit?.contains(p) {
            return None;
        }
        let n = self.launchers.len() + usize::from(self.cfg.style.start);
        Some((((p.x - r.left() - 4.) / (self.tile_height() - 1.)).round() as usize).min(n))
    }
    pub(super) fn icon_at(&mut self, u: &Ui, target: &str, r: Rect) -> bool {
        let image = self
            .cfg
            .apps
            .icons
            .get(target)
            .map_or(target, String::as_str);
        if image.is_empty() {
            return false;
        }
        let icon = self.icons.get(u.ctx(), image, image != target);
        if let Some(icon) = icon {
            let dim = icon.size_vec2();
            let size = dim * (r.width() / dim.x).min(r.height() / dim.y);
            // The DX11 renderer samples an opaque white border outside the texture.
            let inset = vec2(0.5 / dim.x, 0.5 / dim.y);
            u.painter().image(
                icon.id(),
                Rect::from_center_size(r.center(), size),
                Rect::from_min_max(Pos2::ZERO + inset, pos2(1., 1.) - inset),
                Color32::WHITE,
            );
            true
        } else {
            false
        }
    }
    fn icon_size(&self) -> f32 {
        [24., 31., 39.][self.cfg.apps.icon_size] * self.tile_height() / 52.
    }
    pub fn hold_icons(&self) -> bool {
        (self.page == "preview" || (self.page == "menu" && self.context == "Apps"))
            && self.lens.slots.len() == self.launchers.len() + usize::from(self.cfg.style.start)
    }

    pub(super) fn update_apps(&mut self, ui: &Ui, area: Rect, origin: f32) -> f32 {
        if !self.cfg.layout.iter().any(|id| id == "Apps") {
            self.lens = Default::default();
            self.raised = [0.; 3];
            self.launch.row = Default::default();
            return 0.;
        }
        let time = ui.input(|i| i.time);
        let x = origin + self.tiles.position("Apps", time).map_or(0., |slot| slot.x);
        let step = self.tile_height() - 1.;
        let count = self.launchers.len() + usize::from(self.cfg.style.start);
        let width = self.tile_width("Apps");
        let local = self.frame_pointer;
        let inside = local.x >= x.max(area.left())
            && local.x <= (x + width).min(area.right())
            && (area.y_range().contains(local.y)
                || self.launch.hit.is_some_and(|r| r.contains(local)));
        // The thumbnail opens while the entry animation is still running. Freeze the row
        // only when crossing the gap to the card or using the app menu.
        let preview = self.page == "preview";
        if self.hold_icons() && !(preview && inside) {
            return self.launch.shift;
        }
        let allowed = (self.page.is_empty() || preview)
            && self.drag.is_none()
            && self.launch.drag.is_none()
            && !self.launch.external
            && self.resizing.is_none()
            && self.cfg.apps.zoom > 0
            && self.alarm.is_empty();
        let icon = self.icon_size();
        let gain = f32::from(self.cfg.apps.zoom) * 0.01;
        let speed = if self.animate && allowed {
            [1.7, 1., 0.55][self.cfg.apps.speed]
        } else {
            0.
        };
        let busy = self.lens.update(
            ui.input(|i| i.time),
            (allowed && inside).then_some(local.x - x - 4.),
            (count, step),
            (icon, gain),
            speed,
            self.composed,
        );
        let keys = self.cfg.apps.keys(&self.launchers, self.cfg.style.start);
        let moving = self.launch.row.layout(
            time,
            keys.iter().map(|k| (k.as_str(), step)),
            self.animate && !self.changing_size(),
        );
        if busy || moving {
            ui.ctx().request_repaint();
        }
        let length = width + self.lens.extra;
        let shift = if length <= area.width() {
            (0.5 * self.lens.extra)
                .max((x + length - area.right()).min(self.lens.extra))
                .min((x - area.left()).max(0.))
        } else {
            self.lens.extra * 0.5
        };
        self.raised = if self.composed && allowed && (busy || self.lens.extra > 0.) {
            let start = (x - shift).max(area.left()) - self.geometry[0];
            let end = (x - shift + length).min(area.right()) - self.geometry[0];
            [
                start,
                end,
                (icon * (1. + gain) - self.height() + 17.).ceil().max(1.),
            ]
        } else if self.launch.drag.is_some() && self.composed {
            // Keep the swap chain at its current size until the pointer is released.
            [0., 0., self.raised[2]]
        } else {
            [0.; 3]
        };
        self.launch.shift = shift;
        shift
    }
    pub(super) fn paint_apps(&mut self, u: &mut Ui, r: Rect, fg: Color32, hover: bool) {
        let s = r.height() / 52.;
        let p = u.painter().clone();
        let start = self
            .cfg
            .apps
            .start_slot(&self.launchers, self.cfg.style.start);
        let live = self.launch.bar == Some(r);
        let pressed = u.input(|i| {
            i.pointer
                .press_origin()
                .filter(|_| i.pointer.primary_down())
        });
        let cursor = u.input(|i| i.pointer.hover_pos()).filter(|_| hover);
        let count = self.launchers.len() + usize::from(self.cfg.style.start);
        let count = if live { count } else { count.min(4) };
        let step = if live {
            self.tile_height() - 1.
        } else {
            (r.width() - 8.) / count.max(1) as f32
        };
        let pointer = self.frame_pointer;
        let gap = if live && self.launch.external {
            self.drop_index(pointer)
        } else {
            None
        };
        let dragged = if live {
            self.launch
                .drag
                .as_ref()
                .and_then(|key| {
                    if key == START {
                        Some(start)
                    } else {
                        self.launchers
                            .iter()
                            .position(|a| a.key() == *key)
                            .map(|i| i + usize::from(i >= start))
                    }
                })
                .filter(|i| *i < count)
        } else {
            None
        };
        let time = u.input(|i| i.time);
        if live {
            for (key, slot) in self.launch.row.departing(time) {
                let size = self.icon_size() * (0.5 + 0.5 * slot.opacity);
                let pt = pos2(r.left() + 4. + 0.5 * step + slot.x, r.center().y);
                let mut ghost = u.new_child(UiBuilder::new().max_rect(r));
                ghost.multiply_opacity(slot.opacity);
                self.icon_at(
                    &ghost,
                    key.split('|').next().unwrap_or_default(),
                    Rect::from_center_size(pt, Vec2::splat(size)),
                );
            }
        }
        if count == 0 {
            text(u, r.center(), "+", 22. * s, fg);
        }
        if let Some(i) = gap {
            let x = r.left() + 4. + i as f32 * step;
            p.vline(x, r.y_range().shrink(5.), Stroke::new(2_f32, self.accent()));
        }
        for i in (0..count).filter(|&i| Some(i) != dragged).chain(dragged) {
            let moving = Some(i) == dragged;
            let index = if i == start {
                None
            } else {
                Some(i - usize::from(i > start))
            };
            let name = index.map_or_else(|| START.into(), |n| self.launchers[n].key());
            let slot = if live {
                self.launch.row.position(&name, time)
            } else {
                None
            };
            let (middle, scale) = if live {
                self.lens.slots.get(i).copied()
            } else {
                None
            }
            .unwrap_or(((i as f32 + 0.5) * step, 1.));
            let key = u.id().with(("icon", &name));
            let spread = gap.map_or(0., |at| {
                if at == i {
                    0.18
                } else if at == i + 1 {
                    -0.18
                } else {
                    0.
                }
            });
            let dx = effects::tween(
                u,
                key.with("gap"),
                spread * step,
                0.18,
                veladock::motion::RISE,
            );
            let dx = slot.map_or(0., |s| s.x - i as f32 * step) + dx;
            let mut pt = pos2(r.left() + 4. + middle + dx, r.center().y);
            if moving {
                pt.x = pointer
                    .x
                    .clamp(r.left() + 0.4 * step, r.right() - 0.4 * step);
                pt.y += (pointer.y - pt.y).clamp(-4., 4.);
                u.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            let growth = if self.composed {
                (scale - 1.) * self.icon_size()
            } else {
                0.
            };
            let cell = Rect::from_center_size(pt, vec2(step + growth, r.height()));
            if !u.is_rect_visible(cell) {
                continue;
            }
            let down = pressed.is_some_and(|p| cell.contains(p)) && self.launch.drag.is_none();
            let press = effects::tween(
                u,
                key.with("press"),
                f32::from(down),
                if down { 0. } else { 0.3 },
                veladock::motion::PRESS,
            );
            let target = self
                .launch
                .over
                .as_ref()
                .is_some_and(|(k, at)| at.elapsed().as_millis() > 550 && name == *k);
            let group = effects::tween(
                u,
                key.with("group"),
                f32::from(target),
                0.20,
                veladock::motion::RISE,
            );
            let base = if live {
                self.icon_size()
            } else {
                (step * 0.72).min(r.height() * 0.74)
            };
            let lift = effects::tween(
                u,
                key.with("lift"),
                f32::from(moving),
                0.15,
                veladock::motion::OUT,
            );
            let pixels = base * scale * (1. - 0.08 * press + 0.12 * group + 0.12 * lift);
            let dy = growth * 0.5 * if self.cfg.top { 1. } else { -1. };
            let icon = Rect::from_center_size(pt + vec2(0., dy), Vec2::splat(pixels));
            let hot = effects::tween(
                u,
                key.with("hover"),
                f32::from(cursor.is_some_and(|c| cell.contains(c))),
                0.20,
                veladock::motion::OUT,
            );
            if hot > 0. {
                p.rect_filled(
                    icon.expand(4. * s),
                    self.cfg_radius(10. * s),
                    fg.gamma_multiply(0.09 * hot),
                );
            }
            if moving {
                p.rect_filled(
                    icon.expand(5. * s),
                    self.cfg_radius(10. * s),
                    Color32::from_black_alpha(42),
                );
                if self.launch.remove {
                    let at = icon.right_top() + vec2(1., 2.) * s;
                    p.circle_filled(at, 8. * s, RED);
                    text(u, at, "−", 14. * s, Color32::WHITE);
                }
            }
            let Some(index) = index else {
                if !self.icon_at(u, "", icon) {
                    p.rect_filled(icon, self.cfg_radius(8. * s), fg);
                    let unit = pixels / 5.7;
                    for a in [-1., 1.] {
                        for b in [-1., 1.] {
                            p.rect_filled(
                                Rect::from_center_size(
                                    icon.center() + vec2(a, b) * unit,
                                    Vec2::splat(1.78 * unit),
                                ),
                                1,
                                if self.light_tile() {
                                    Color32::WHITE
                                } else {
                                    rgb(28, 30, 37)
                                },
                            );
                        }
                    }
                }
                continue;
            };
            let item = self.launchers[index].clone();
            if live
                && let Some(start) = std::iter::once(&item)
                    .chain(&item.members)
                    .flat_map(|a| &a.windows)
                    .filter_map(|idx| {
                        self.launch
                            .attention
                            .get(&self.apps.get(*idx)?.handle.0.addr())
                    })
                    .max()
            {
                let t = start.elapsed().as_secs_f32();
                let opacity = veladock::motion::attention(t, self.animate);
                p.rect_filled(
                    icon.expand(5. * s),
                    self.cfg_radius(10. * s),
                    Color32::from_rgba_unmultiplied(245, 158, 11, opacity),
                );
                if self.animate && t < 2.7 {
                    u.ctx().request_repaint();
                }
            }
            let mut icon_ui = u.new_child(UiBuilder::new().max_rect(cell));
            if let Some(slot) = slot {
                icon_ui.multiply_opacity(slot.opacity);
            }
            let u = &icon_ui;
            let p = u.painter();
            if !item.members.is_empty() {
                p.rect_filled(icon, self.cfg_radius(8. * s), fg.gamma_multiply(0.12));
                for (j, member) in item.members.iter().take(4).enumerate() {
                    let at = icon.center()
                        + vec2((j % 2) as f32 - 0.5, (j / 2) as f32 - 0.5) * pixels * 0.48;
                    self.icon_at(
                        u,
                        &member.path,
                        Rect::from_center_size(at, Vec2::splat(pixels * 0.4)),
                    );
                }
                continue;
            }
            if !self.icon_at(u, &item.path, icon) {
                let name = item
                    .windows
                    .first()
                    .and_then(|idx| self.apps.get(*idx))
                    .map_or_else(|| stem(&item.path), |a| &a.title);
                p.rect_filled(icon, self.cfg_radius(8. * s), rgb(73, 116, 189));
                text(
                    u,
                    icon.center(),
                    &name
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string(),
                    pixels * 0.54,
                    Color32::WHITE,
                );
            }
            if !item.windows.is_empty() {
                let active = item
                    .windows
                    .iter()
                    .any(|idx| self.apps[*idx].handle == self.last);
                let (w, h) = match self.cfg.apps.indicator {
                    1 => (5.5, 5.5),
                    2 => (21., 3.),
                    _ if active => (12., 3.),
                    _ => (4., 3.5),
                };
                let width =
                    effects::tween(u, key.with("indicator"), w, 0.15, veladock::motion::OUT);
                p.rect_filled(
                    Rect::from_center_size(
                        pos2(
                            pt.x,
                            if self.cfg.top {
                                r.top() + 3.6 * s
                            } else {
                                r.bottom() - 3.6 * s
                            },
                        ),
                        vec2(width, h) * s,
                    ),
                    3,
                    self.accent(),
                );
            }
            let badge = if self.cfg.style.badges {
                item.windows
                    .iter()
                    .find_map(|n| veladock::launcher::badge(&self.apps[*n].title))
            } else {
                None
            };
            if item.ordinal > 0 || badge.is_some() {
                let number = item.ordinal.to_string();
                let label = badge.unwrap_or(&number);
                let center = icon.right_top() + vec2(-2., 4.) * s;
                let w = (9. + label.len() as f32 * 5.).max(15.);
                p.rect_filled(
                    Rect::from_center_size(center, vec2(w, 15.) * s),
                    8,
                    if badge.is_some() { RED } else { self.accent() },
                );
                text(u, center, label, 10. * s, Color32::WHITE);
            }
        }
    }
    fn cfg_radius(&self, r: f32) -> u8 {
        self.cfg.style.radius.min(r as u8)
    }
    fn group_index(&self, path: &str) -> Option<usize> {
        self.cfg
            .apps
            .groups
            .iter()
            .position(|g| g.paths.iter().any(|p| p == path))
    }
    pub(super) fn open_item(&mut self, item: &Item, new: bool) {
        if !item.members.is_empty() {
            self.launch.folder = item.path.clone();
            self.go("group");
            return;
        }
        if !new
            && let Some(window) = item
                .windows
                .iter()
                .filter_map(|idx| self.apps.get(*idx))
                .min_by_key(|a| a.handle != self.last)
        {
            let h = window.handle;
            self.dismiss();
            shell::activate(h, self.last);
            return;
        }
        let path = self.resolved.get(&item.path).unwrap_or(&item.path);
        if !new && shell::local_path(path) && Path::new(path).is_dir() {
            self.launch.stack = path.clone();
            self.launch.files = match std::fs::read_dir(path) {
                Ok(entries) => entries
                    .flatten()
                    .take(512)
                    .map(|e| e.path().to_string_lossy().to_string())
                    .collect(),
                Err(e) => {
                    self.alert(&short(&e.to_string(), 24));
                    return;
                }
            };
            self.launch
                .files
                .sort_by_cached_key(|p| stem(p).to_lowercase());
            self.go("stack");
        } else {
            self.dismiss();
            if !shell::open(&item.path) {
                self.alert(tr("Не удалось открыть"));
            }
        }
    }
    pub(super) fn click_app(&mut self, i: usize, new: bool) {
        if i == 0 {
            self.dismiss();
            shell::shortcut(&[VK_LWIN]);
        } else if let Some(item) = self.launchers.get(i - 1).cloned() {
            self.open_item(&item, new)
        } else {
            self.go("Apps");
        }
    }

    pub(super) fn file_height(&self) -> f32 {
        match self.page.as_str() {
            "group" => {
                116. + self
                    .group_index(&self.launch.folder)
                    .map_or(1, |i| self.cfg.apps.groups[i].paths.len())
                    as f32
                    * 41.
            }
            "stack" => 114. + self.launch.files.len().max(1) as f32 * 32.,
            _ => 145. + self.launch.pending.len() as f32 * 41.,
        }
        .min(450.)
    }
    pub(super) fn stack(&mut self, ui: &mut Ui) {
        if ui.button(tr("Открыть в Проводнике")).clicked() {
            shell::open(&self.launch.stack);
            self.dismiss();
        }
        let mut selected = None;
        for path in self.launch.files.clone() {
            ui.horizontal(|u| {
                let (rect, _) = u.allocate_exact_size(vec2(24., 24.), Sense::hover());
                self.icon_at(u, &path, rect);
                let name = Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&path);
                if u.button(short(name, 52)).on_hover_text(&path).clicked() {
                    selected = Some(path.clone());
                }
            });
        }
        if let Some(path) = selected {
            shell::open(&path);
            self.dismiss();
        }
        if self.launch.files.is_empty() {
            ui.weak(tr("Папка пуста"));
        }
        if self.launch.files.len() == 512 {
            ui.weak(tr("Все файлы доступны в Проводнике"));
        }
    }
    pub(super) fn folder(&mut self, ui: &mut Ui) {
        let Some(index) = self.group_index(&self.launch.folder) else {
            self.dismiss();
            return;
        };
        let Some(item) = self
            .launchers
            .iter()
            .find(|i| i.path == self.launch.folder)
            .cloned()
        else {
            self.dismiss();
            return;
        };
        ui.horizontal(|u| {
            u.add(TextEdit::singleline(&mut self.cfg.apps.groups[index].name).char_limit(40));
            if u.button(tr("Разгруппировать")).clicked() {
                self.cfg.apps.groups.remove(index);
                self.regroup();
                self.dismiss();
            }
        });
        for member in &item.members {
            ui.horizontal(|u| {
                let (rect, resp) = u.allocate_exact_size(vec2(33., 33.), Sense::click());
                self.icon_at(u, &member.path, rect);
                if resp.clicked() || u.button(short(stem(&member.path), 28)).clicked() {
                    self.open_item(member, false);
                }
                if !member.windows.is_empty() {
                    u.weak(veladock::local_format!(
                        "Окон • {}",
                        "Windows • {}",
                        member.windows.len()
                    ));
                }
                if u.button(tr("Извлечь из группы")).clicked() {
                    self.cfg.apps.detach(&member.path);
                    self.regroup();
                    self.dismiss();
                }
            });
        }
    }
    pub(super) fn app_input(&mut self, u: &Ui, rect: Rect, resp: &Response) {
        let pos = u.input(|i| i.pointer.interact_pos());
        if resp.middle_clicked()
            && let Some(p) = pos
        {
            self.click_app(self.app_position(p.x - rect.left()), true);
        }
        if self.cfg.style.locked {
            self.launch.stop_drag();
            return;
        }
        if resp.drag_started()
            && let Some(origin) = u.input(|i| i.pointer.press_origin())
        {
            let keys = self.cfg.apps.keys(&self.launchers, self.cfg.style.start);
            if let Some(key) = keys.get(self.app_slot(origin.x - rect.left())) {
                self.launch.drag = Some(key.clone());
                self.drag = None;
                self.page.clear();
                self.hover = None;
            }
        }
        let Some(key) = self.launch.drag.clone() else {
            return;
        };
        let keys = self.cfg.apps.keys(&self.launchers, self.cfg.style.start);
        let Some(from) = keys.iter().position(|k| *k == key) else {
            self.launch.stop_drag();
            return;
        };
        let step = self.tile_height() - 1.;
        let p = self.frame_pointer;
        let rel = p.x - rect.left() - 4.;
        let to = rect
            .contains(p)
            .then(|| ((rel / step) as usize).min(keys.len() - 1))
            .filter(|i| *i != from);
        let item = self
            .app_at(from)
            .checked_sub(1)
            .and_then(|i| self.launchers.get(i));
        let can_remove = key == START || item.is_some_and(|a| a.pinned && a.members.is_empty());
        self.launch.remove = can_remove && !rect.expand(step).contains(p);
        let released = u.input(|i| i.pointer.primary_released());
        let target = to
            .and_then(|i| self.app_at(i).checked_sub(1))
            .and_then(|i| self.launchers.get(i));
        let can_group = item.zip(target).is_some_and(|(a, b)| {
            a.members.is_empty()
                && a.path != b.path
                && shell::local_path(&a.path)
                && shell::local_path(&b.path)
        });
        if can_group && let Some(other) = target {
            if self
                .launch
                .over
                .as_ref()
                .is_none_or(|(k, _)| *k != other.key())
            {
                self.launch.over = Some((other.key(), Instant::now()));
            }
        } else {
            self.launch.over = None;
        }
        let group = self
            .launch
            .over
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed().as_millis() > 550);
        if let Some(b) = to {
            let x = rect.left() + 4. + (b as f32 + 0.5) * step;
            if group {
                u.painter().rect_stroke(
                    Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(step)),
                    8,
                    Stroke::new(2_f32, GREEN),
                    StrokeKind::Inside,
                );
            } else {
                u.painter().vline(
                    x + if from < b { step / 2. } else { -step / 2. },
                    rect.y_range(),
                    Stroke::new(3_f32, self.accent()),
                );
            }
        }
        if !released {
            if !u.input(|i| i.pointer.primary_down()) {
                self.launch.stop_drag();
            }
            return;
        }
        if self.animate {
            self.launch.row.release(
                &key,
                (rel - 0.5 * step).clamp(0., step * (keys.len() - 1) as f32),
                u.input(|i| i.time),
            );
        }
        if self.launch.remove {
            if let Some(item) = item {
                self.unpin(&item.path.clone());
            } else {
                self.cfg.style.start = false;
            }
        } else if let Some(to) = to {
            if group && let (Some(a), Some(b)) = (item, target) {
                let (a, b) = (a.path.clone(), b.path.clone());
                self.pin(a.clone());
                self.pin(b.clone());
                self.cfg.apps.collect(&a, &b);
                self.cfg.apps.order = keys.into_iter().filter(|k| *k != key).collect();
            } else {
                if target.is_some_and(|b| b.pinned)
                    && let Some(a) = item
                    && !a.pinned
                    && shell::local_path(&a.path)
                {
                    self.pin(a.path.clone());
                }
                self.cfg.apps.reorder(keys, from, to);
            }
        }
        self.launch.stop_drag();
        self.regroup();
        self.save();
        u.ctx().request_repaint();
    }
    pub(super) fn app_actions(&mut self, u: &mut Ui, path: &str, h: Option<HWND>) {
        if let Some(idx) = self.group_index(path) {
            if u.button(veladock::local_format!(
                "Группа • {}",
                "Group • {}",
                self.cfg.apps.groups[idx].name
            ))
            .clicked()
            {
                self.launch.folder = path.into();
                self.go("group");
            }
        } else {
            if u.button(tr("Открыть ещё одно окно")).clicked() {
                if !shell::open(path) {
                    self.alert(tr("Не удалось открыть"));
                }
                self.dismiss();
            }
            let location = self.resolved.get(path).map_or(path, String::as_str);
            if shell::local_path(location) && u.button(tr("Расположение файла")).clicked()
            {
                if let Err(e) = shell::apps::reveal(location) {
                    self.err = e.to_string();
                } else {
                    self.dismiss();
                }
            }
            self.pick_icon(u, path);
            if let Some(hwnd) = h.filter(|h| shell::apps::hung(*h)) {
                if let Some(process) = self.launch.hung {
                    u.weak(tr("Несохранённые изменения будут потеряны."));
                    if u.button(tr("Подтвердить завершение")).clicked() {
                        if let Err(e) = shell::apps::end_hung(hwnd, process) {
                            self.err = e.to_string();
                        } else {
                            self.dismiss();
                        }
                    }
                } else if u.button(tr("Завершить зависшую задачу…")).clicked()
                {
                    self.launch.hung = Some(shell::pid(hwnd));
                }
            }
            if !self.launch.docs.is_empty() {
                u.strong(tr("Недавние документы"));
                for doc in self.launch.docs.clone() {
                    if u.button(short(stem(&doc), 30))
                        .on_hover_text(&doc)
                        .clicked()
                    {
                        shell::open(&doc);
                        self.dismiss();
                    }
                }
            }
        }
    }
    pub(super) fn pick_icon(&mut self, u: &mut Ui, target: &str) {
        if u.button(if target.is_empty() {
            tr("Значок «Пуск»…")
        } else {
            tr("Сменить значок…")
        })
        .on_hover_text(tr("PNG, ICO, BMP или JPEG с локального диска"))
        .clicked()
        {
            match shell::choose(self.hwnd, false) {
                Ok(Some(path)) if shell::local_path(&path) => {
                    if self.icons.set_custom(u.ctx(), &path) {
                        self.cfg.apps.icons.insert(target.into(), path);
                        self.save();
                    } else {
                        self.err = tr("Поддерживаются PNG, JPEG, BMP и ICO").into();
                    }
                }
                Ok(None) => {}
                Ok(_) => self.err = tr("Выберите локальное изображение").into(),
                Err(e) => self.err = e.to_string(),
            }
        }
        if self.cfg.apps.icons.contains_key(target)
            && u.button(tr("Вернуть исходный значок")).clicked()
        {
            self.cfg.apps.icons.remove(target);
        }
    }
    pub(super) fn switch_windows(&mut self, ui: &mut Ui) {
        let items = self
            .launchers
            .iter()
            .flat_map(|item| std::iter::once(item).chain(&item.members))
            .filter(|item| !item.windows.is_empty())
            .collect::<Vec<_>>();
        let n = items.len();
        if n == 0 {
            ui.label(tr("Нет открытых окон"));
            return;
        }
        let mut activate = None;
        let selected = &mut self.launch.selected;
        let win = &mut self.launch.window;
        *selected = (*selected).min(n - 1);
        let mut moved = false;
        ui.input_mut(|i| {
            let mut key = |k| i.consume_key(Modifiers::NONE, k);
            let step = if key(Key::ArrowRight) || key(Key::ArrowDown) {
                1
            } else if key(Key::ArrowLeft) || key(Key::ArrowUp) {
                n - 1
            } else {
                0
            };
            if step != 0 {
                *selected = (*selected + step) % n;
                *win = 0;
                moved = true;
            }
            let item = items[*selected];
            *win = (*win + usize::from(key(Key::Tab))) % item.windows.len();
            if key(Key::Enter) {
                activate = Some(item.windows[*win]);
            }
        });
        ui.weak(tr("Стрелки • приложения    Tab • окна    Enter • открыть"));
        for (i, item) in items.iter().enumerate() {
            let cur = if *selected == i { *win } else { 0 };
            let index = item.windows[cur];
            let label = format!(
                "{}   {}   {}/{}",
                short(stem(&item.path), 14),
                short(&self.apps[index].title, 28),
                cur + 1,
                item.windows.len()
            );
            let resp = ui.add_sized(
                [ui.available_width(), 28.],
                Button::selectable(i == *selected, label),
            );
            if moved && *selected == i {
                resp.scroll_to_me(None);
            }
            if resp.clicked() {
                activate = Some(index);
            }
        }
        if let Some(index) = activate {
            let hwnd = self.apps[index].handle;
            self.dismiss();
            shell::activate(hwnd, HWND::default());
        }
    }
    pub(super) fn app_settings(&mut self, u: &mut Ui) {
        u.horizontal_wrapped(|u| {
            u.label(tr("Сочетания для T и цифр 1–0"));
            for (i, label) in [tr("Выкл."), "Win", "Ctrl+Alt"].into_iter().enumerate() {
                u.selectable_value(&mut self.cfg.apps.keys, i, label);
            }
        });
        if self.cfg.apps.keys == 1 {
            u.weak(tr("Win+T и Win+цифра управляют панелью VelaDock, пока она запущена. Для передачи команды временно требуется свободная F24."));
        }
        let busy = self.smart.keys.unavailable();
        if !busy.is_empty() {
            u.colored_label(
                RED,
                veladock::local_format!("Заняты системой • {busy}", "Reserved • {busy}"),
            );
        }

        u.horizontal_wrapped(|u| {
            u.switch(&mut self.cfg.style.start, tr("Кнопка «Пуск»"));
            u.switch(&mut self.cfg.style.previews, tr("Миниатюры окон"));
            if u.switch(&mut self.cfg.apps.grouped, tr("Группировать окна"))
                .changed()
            {
                self.regroup();
            }
            u.switch(&mut self.cfg.apps.cards, tr("Подложка"));
            u.switch(&mut self.cfg.style.badges, tr("Счётчики приложений"));
            if u.switch(
                &mut self.cfg.apps.windows_pins,
                tr("Закреплённые в Windows"),
            )
            .changed()
            {
                self.regroup();
            }
        });
        u.horizontal_wrapped(|u| {
            u.label(tr("Значки"));
            for (i, title) in ["S", "M", "L"].into_iter().enumerate() {
                u.selectable_value(&mut self.cfg.apps.icon_size, i, title);
            }
            u.separator();
            self.pick_icon(u, "");
        });
        u.horizontal_wrapped(|u| {
            u.label(tr("Индикатор"));
            for (i, title) in [tr("Точка"), tr("Крупная точка"), tr("Линия")]
                .into_iter()
                .enumerate()
            {
                u.selectable_value(&mut self.cfg.apps.indicator, i, title);
            }
        });
        u.horizontal_wrapped(|u| {
            u.add(
                Slider::new(&mut self.cfg.apps.zoom, 0..=200)
                    .suffix("%")
                    .text(tr("Увеличение")),
            );
            for (i, title) in [tr("Медленно"), tr("Обычно"), tr("Быстро")]
                .into_iter()
                .enumerate()
            {
                u.selectable_value(&mut self.cfg.apps.speed, i, title);
            }
        });
        u.weak(tr("Чтобы создать группу, задержите один значок над другим. Сразу отпустите, чтобы переставить. Перетащите за панель, чтобы открепить."));
    }
    pub(super) fn start_menu(&mut self, i: usize) {
        self.launch.hung = None;
        self.launch.docs.clear();
        self.app_menu = i.checked_sub(1).and_then(|index| {
            let item = self.launchers.get(index)?;
            let window = self.launcher_window(i).map(|a| a.handle);
            self.launch.docs = shell::apps::recent_documents(window, &item.path);
            Some((item.path.clone(), window, item.pinned))
        });
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some() || self.launch.drag.is_some()
    }
    pub fn file_hovering(&self) -> bool {
        self.launch.external
    }
    pub fn file_hover(&mut self, active: bool) {
        self.launch.external = active;
        if !active {
            self.launch.front = None;
        }
    }
    pub fn external_hover(&mut self, p: Pos2) {
        if !self.launch.external {
            return;
        }
        let app = self
            .launch
            .bar
            .filter(|_| self.launch.hit.is_some_and(|r| r.contains(p)))
            .and_then(|r| self.launcher_window(self.app_position(p.x - r.left())))
            .map(|a| a.handle);
        if let Some(h) = app {
            match self.launch.front {
                Some((hwnd, since)) if hwnd == h => {
                    if since.elapsed().as_millis() >= 480 {
                        shell::activate(h, HWND::default());
                        self.launch.front = None;
                    }
                }
                _ => self.launch.front = Some((h, Instant::now())),
            }
        } else {
            self.launch.front = None;
        }
    }
    pub fn drop_file(&mut self, p: Pos2, path: String) {
        self.file_hover(false);
        if !shell::local_path(&path) {
            self.alert(tr("Только локальные файлы"));
            return;
        }
        if self.page == "recycle" || self.launch.bin.is_some_and(|r| r.contains(p)) {
            if !self.launch.pending.contains(&path) {
                self.launch.pending.push(path);
            }
            self.page = "recycle".into();
            return;
        }
        self.pin_at(p, path);
    }
    pub(super) fn pin_at(&mut self, p: Pos2, path: String) {
        let idx = self.drop_index(p);
        self.pin(path.clone());
        self.regroup();
        if let Some(to) = idx
            && let Some(from) = self.launchers.iter().position(|a| a.path == path)
        {
            let keys = self.cfg.apps.keys(&self.launchers, self.cfg.style.start);
            let from = from
                + usize::from(
                    from >= self
                        .cfg
                        .apps
                        .start_slot(&self.launchers, self.cfg.style.start),
                );
            self.cfg
                .apps
                .reorder(keys, from, to - usize::from(from < to));
            self.regroup();
        }
        self.save();
    }
    pub(super) fn show_recycle(&mut self, u: &mut Ui) {
        u.label(tr("Переместить выбранные объекты в корзину Windows?"));
        for file in &self.launch.pending {
            u.label(file);
        }
        u.horizontal(|u| {
            if u.button(tr("В корзину")).clicked() {
                match shell::apps::recycle(self.hwnd, &self.launch.pending) {
                    Ok(done) => {
                        self.dismiss();
                        if done {
                            self.alert(tr("Перемещено в корзину"));
                        }
                    }
                    Err(e) => self.err = e.to_string(),
                }
            }
            if u.button(tr("Отмена")).clicked() {
                self.dismiss();
            }
        });
    }
}
