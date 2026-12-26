use super::*;
use veladock::catalog::{self, SECTIONS, Tile};

// These cards never enter the feed cache, the saved layout or the dock.
pub(super) fn sample(id: &str) -> veladock::feeds::Card {
    use veladock::{
        feeds::{Card, Weather},
        usage,
    };
    let mut card = Card::new(
        catalog::display(id),
        match id {
            "UV & Air" => "UV 3   AQI 32",
            "Gmail" => tr("5 входящих"),
            "WhatsApp" => tr("3 сообщения"),
            "Currency" => "1 $   ⇄   0,92 €",
            "Stock" | "Stock Chart" => "199.32",
            "Metric" | "Crypto" => "65432.10",
            "GitHub" => tr("3 новых"),
            "GitHub Overview" => "4 PR   •   78 ★",
            "DeepSeek Balance" => "$ 12.50",
            "Resend" => "287 / 291",
            "Linear" => "4 / 12",
            "Supabase" => "OK",
            "X Profile" => "3 208",
            "TikTok" => "28 510",
            "YouTube" => "12 348",
            "Instagram" => "6 415",
            "DataFast" | "DataFast Chart" | "Plausible" => "3 107",
            "Search Console" | "Dub" => tr("457 кликов"),
            _ => "$ 1 249",
        },
    );
    match id {
        "UV & Air" => {}
        _ if net::is_weather(id) => {
            let today = Local::now().date_naive();
            card.title = tr("Москва").into();
            card.weather = Some(Weather {
                temp: 19.,
                code: 2,
                day: true,
                wind: 6.,
                rain: 0.1,
                offset: 10800,
                sun: Some([365, 1205]),
                hours: (0..6)
                    .map(|n| (11 + n, 17. + n as f64, [2, 0, 0, 1, 2, 3][n as usize], true))
                    .collect(),
                days: (0..5)
                    .map(|n| {
                        (
                            today + chrono::Duration::days(n),
                            11. + n as f64,
                            19. + n as f64,
                            [2, 1, 61, 2, 0][n as usize],
                        )
                    })
                    .collect(),
            });
        }
        _ if usage::SOURCES.contains(&id) || id == "AI Limits" => {
            let labels = if id == "AI Limits" {
                ["Claude", "ChatGPT"]
            } else {
                [tr("Сеанс"), tr("Неделя")]
            };
            for (index, pct) in [48., 17.].into_iter().enumerate() {
                card.meters.push(usage::Meter {
                    label: labels[index].into(),
                    value: format!("{pct:.0}%"),
                    percent: Some(pct),
                    at: None,
                });
            }
        }
        "DeepSeek Balance" => {
            card.rows = [
                tr("Баланс    $12.50"),
                tr("Сегодня    ≈$0.16"),
                tr("7 дней    ≈$2.18"),
            ]
            .map(String::from)
            .into();
        }
        "Polar Overview" => {
            card.rows = [
                tr("Сегодня    52.00 USD"),
                tr("7 дн.    264.00 USD"),
                tr("30 дн.    1249.00 USD"),
            ]
            .map(String::from)
            .into();
        }
        "Stock Watchlist" => {
            card.stocks = [
                ("AAPL", "199.32", "+1.53%"),
                ("SBUX", "95.06", "-0.48%"),
                ("NKE", "87.42", "+0.26%"),
            ]
            .map(|(s, p, c)| (s.into(), p.into(), c.into()))
            .into()
        }
        "GitHub Activity" | "LeetCode Stats" => {
            card.activity = Some(veladock::activity::Activity {
                days: (0..39).map(|n| (n * n + 3 * n) % 7).collect(),
                week: 14,
                streak: 5,
            })
        }
        "Stock" | "Stock Chart" | "Metric" | "Crypto" | "DataFast" | "DataFast Chart"
        | "Search Console" | "Plausible" | "Dub" => {
            if matches!(id, "Stock" | "Stock Chart") {
                card.title = "AAPL  +1.53%".into();
                card.rows.push("Apple".into());
            }
            if matches!(id, "DataFast" | "DataFast Chart" | "Plausible") {
                card.title = format!("{}  +7.8%", id.trim_end_matches(" Chart"));
            }
            if matches!(id, "Metric" | "Crypto") {
                card.title = "BTCUSD  +2.12%".into();
            }
            card.points = vec![
                1., 4., 3., 8., 4., 5., 8., 12., 10., 13., 12., 16., 15., 18.,
            ];
        }
        name if name.ends_with(" Chart") => {
            card.points = vec![1., 2., 4., 3., 5., 2., 4., 7., 5., 11., 9., 10., 9., 14.]
        }
        _ => {}
    }
    card
}

struct Scan {
    programs: Vec<String>,
    folders: Vec<(&'static str, String)>,
}

#[derive(Default)]
pub(super) struct Shortcuts {
    folders: Vec<(&'static str, String)>,
    pending: Option<Receiver<Scan>>,
}

impl Shortcuts {
    pub(super) fn scan(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            use windows::Win32::UI::Shell::*;
            let folders = [
                (tr("Рабочий стол"), FOLDERID_Desktop),
                (tr("Загрузки"), FOLDERID_Downloads),
                (tr("Документы"), FOLDERID_Documents),
                (tr("Изображения"), FOLDERID_Pictures),
                (tr("Музыка"), FOLDERID_Music),
            ]
            .into_iter()
            .filter_map(|(name, guid)| {
                let path = veladock::known_folder(&guid).ok()?.to_str()?.to_owned();
                shell::local_path(&path).then_some((name, path))
            })
            .collect();
            let _ = tx.send(Scan {
                programs: files::installed(),
                folders,
            });
        });
    }
    pub(super) fn update(&mut self, programs: &mut Vec<String>) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(data) => {
                *programs = data.programs;
                self.folders = data.folders;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => {}
        }
        self.pending = None;
    }
}

fn section(i: usize) -> (&'static str, char) {
    let name = if i == 0 {
        tr("Все виджеты")
    } else if i == 1 && veladock::i18n::english() {
        "Clocks"
    } else if i == 4 {
        tr("Приложения и файлы")
    } else {
        tr(GROUPS[i - 1].0)
    };
    let icon = match i {
        0 => '\u{e80a}',
        1 => '\u{e823}',
        2 => '\u{e9d5}',
        3 => '\u{e713}',
        4 => '\u{e8d5}',
        5 => '\u{e7f6}',
        6 => '\u{e706}',
        7 => '\u{e9d9}',
        8 => '\u{e715}',
        9 => '\u{e943}',
        10 => '\u{e945}',
        11 => '\u{eb05}',
        12 => '\u{e716}',
        _ => '\u{e8c7}',
    };
    (name, icon)
}

fn heading(u: &mut Ui, name: &str, code: char) {
    u.add_space(8.);
    let (r, _) = u.allocate_exact_size(vec2(u.available_width(), 24.), Sense::hover());
    if u.is_rect_visible(r) {
        tiles::glyph(u, r.left_center() + vec2(10., 0.), code, "•", 15., BLUE);
        u.painter().text(
            r.left_center() + vec2(28., 0.),
            Align2::LEFT_CENTER,
            name,
            strong(13.),
            u.visuals().text_color().gamma_multiply(0.79),
        );
    }
}

fn caption(u: &Ui, r: Rect, name: &str, active: bool) {
    let fg = u.visuals().text_color().gamma_multiply(0.81);
    let mut job =
        egui::text::LayoutJob::simple_singleline(name.into(), FontId::proportional(11.5), fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let p = u.painter();
    let galley = p.layout_job(job);
    p.galley(
        r.center_bottom() - vec2(galley.size().x * 0.5, 17.),
        galley,
        fg,
    );
    if active {
        let c = r.right_top() + vec2(-9., 10.);
        p.circle_filled(c, 8., BLUE);
        tiles::glyph(u, c, '\u{e73e}', "✓", 10., Color32::WHITE);
    }
}

impl Dock {
    fn categories(&mut self, u: &mut Ui) -> Response {
        let query = tiles::query(u, &mut self.filter, tr("Поиск виджетов"));
        if query.changed() {
            self.selected_tile = Some(0);
            self.group = 0;
        }
        let accent = self.accent();
        u.spacing_mut().item_spacing.y = 3.;
        ScrollArea::vertical().id_salt("cats").show(u, |u| {
            for i in std::iter::once(0).chain(SECTIONS) {
                let (name, code) = section(i);
                let on = self.group == i;
                let (r, resp) =
                    u.allocate_exact_size(vec2(u.available_width() - 4., 34.), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, on, name)
                });
                let fg = u.visuals().text_color();
                let k = effects::tween(
                    u,
                    resp.id.with("category"),
                    f32::from(on),
                    0.18,
                    veladock::motion::RISE,
                );
                let hot = effects::tween(
                    u,
                    resp.id.with("hover"),
                    f32::from(resp.hovered() || resp.has_focus()),
                    0.12,
                    veladock::motion::OUT,
                );
                u.painter()
                    .rect_filled(r, 9, accent.gamma_multiply(0.22 * k + 0.09 * hot));
                if k > 0. {
                    u.painter().rect_filled(
                        Rect::from_center_size(r.left_center() + vec2(2., 0.), vec2(3., 16. * k)),
                        2,
                        accent,
                    );
                }
                tiles::glyph(
                    u,
                    r.left_center() + vec2(19., 0.),
                    code,
                    "•",
                    16.,
                    if on { fg } else { accent },
                );
                tiles::line(
                    u.painter(),
                    r.left_center() + vec2(39., 0.),
                    r.width() - 43.,
                    name,
                    strong(13.),
                    fg,
                );
                if resp.clicked() {
                    self.group = i;
                    self.filter.clear();
                    self.selected_tile = None;
                }
                if r.width() < 177. {
                    resp.on_hover_text(name);
                }
            }
        });
        query
    }

    fn select_widget(&mut self, id: &str) {
        self.selected_tile = None;
        self.cfg.insert(id, 0);
        self.offset = 0.;
        self.save();
    }
    fn gallery_keys(&mut self, u: &Ui, list: &[Tile], query: &Response) -> bool {
        let editing = query.has_focus();
        let (dx, dy, enter) = u.input_mut(|i| {
            let mut key = |k| i.consume_key(Modifiers::NONE, k);
            let dx = if editing {
                0
            } else if key(Key::ArrowLeft) {
                -1
            } else if key(Key::ArrowRight) {
                1
            } else {
                0
            };
            let dy = if key(Key::ArrowDown) {
                1
            } else if key(Key::ArrowUp) {
                -1
            } else {
                0
            };
            (dx, dy, key(Key::Enter))
        });
        if list.is_empty() {
            self.selected_tile = None;
            return false;
        }
        if dx != 0 || dy != 0 {
            let index = self.selected_tile.map_or(0, |i| {
                if dy != 0 {
                    catalog::vertical(list, i, dy)
                } else {
                    i.saturating_add_signed(dx)
                }
            });
            self.selected_tile = Some(index.min(list.len() - 1));
        }
        if enter && let Some(tile) = self.selected_tile.and_then(|n| list.get(n)) {
            self.select_widget(tile.id);
        }
        dx != 0 || dy != 0 || query.changed()
    }
    fn launcher_grid(&mut self, u: &mut Ui, items: &[(&str, &str)], folders: bool) {
        if items.is_empty() {
            return;
        }
        let (label, code) = if folders {
            (tr("Папки"), '\u{e8d5}')
        } else {
            (tr("Приложения"), '\u{e71d}')
        };
        heading(u, label, code);
        let count = ((u.available_width() / 99.) as usize).max(1);
        let width = (u.available_width() - 5.) / count as f32;
        for row in items.chunks(count) {
            let (line, _) = u.allocate_exact_size(vec2(width * count as f32, 76.), Sense::hover());
            if !u.is_rect_visible(line) {
                continue;
            }
            for (i, &(name, path)) in row.iter().enumerate() {
                let r =
                    Rect::from_min_size(line.min + vec2(width * i as f32, 0.), vec2(width, 76.));
                let pinned = self.cfg.pins.iter().any(|p| p == path)
                    || (self.cfg.apps.windows_pins
                        && self.pins.iter().any(|p| p == path)
                        && !self.cfg.hidden_pins.iter().any(|p| p == path));
                let resp = u
                    .interact(
                        r,
                        u.id().with((name, path)),
                        if path.is_empty() {
                            Sense::click()
                        } else {
                            Sense::click_and_drag()
                        },
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(name);
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, pinned, name)
                });
                let bg = u.visuals().text_color().gamma_multiply(0.05);
                let b = Rect::from_center_size(r.center_top() + vec2(0., 26.), Vec2::splat(51.));
                u.painter().rect_filled(
                    b,
                    14,
                    if resp.hovered() || resp.has_focus() {
                        BLUE.gamma_multiply(0.16)
                    } else {
                        bg
                    },
                );
                if path.is_empty() {
                    tiles::glyph(
                        u,
                        b.center(),
                        '\u{e710}',
                        "+",
                        18.,
                        u.visuals().text_color(),
                    );
                } else if !self.icon_at(u, path, b.shrink(8.)) {
                    tiles::glyph(u, b.center(), code, "•", 24., BLUE);
                }
                caption(u, r.shrink2(vec2(4., 0.)), name, false);
                if pinned {
                    let at = b.right_top() + vec2(-5., 6.);
                    u.painter().circle_filled(at, 8., BLUE);
                    tiles::glyph(u, at, '\u{e73e}', "✓", 10., Color32::WHITE);
                }
                if resp.clicked() {
                    if path.is_empty() {
                        match shell::choose(self.hwnd, true) {
                            Ok(Some(path)) if shell::local_path(&path) => self.pin(path),
                            Ok(Some(_)) => self.alert(tr("Выберите локальную папку")),
                            Err(e) => self.alert(&e.to_string()),
                            Ok(None) => continue,
                        }
                    } else if pinned {
                        self.unpin(path);
                    } else {
                        self.pin(path.into());
                    }
                    self.regroup();
                    self.save();
                } else if resp.dragged()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let rect = Rect::from_center_size(p, Vec2::splat(42.));
                    let mut ghost = u.new_child(
                        UiBuilder::new()
                            .layer_id(LayerId::new(Order::Tooltip, resp.id))
                            .max_rect(rect),
                    );
                    ghost.set_clip_rect(u.ctx().screen_rect());
                    self.icon_at(&ghost, path, rect);
                } else if resp.drag_stopped()
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let [left, width, ..] = self.geometry;
                    let top = if self.cfg.top {
                        0.
                    } else {
                        u.ctx().screen_rect().bottom() - self.height()
                    };
                    if Rect::from_min_size(pos2(left, top), vec2(width, self.height())).contains(p)
                    {
                        self.pin_at(p, path.to_owned());
                    }
                }
            }
        }
    }

    fn shortcut_rows(&mut self, u: &mut Ui, filter: &str) -> bool {
        let programs = std::mem::take(&mut self.programs);
        let folders = std::mem::take(&mut self.shortcuts.folders);
        let apps = programs
            .iter()
            .filter_map(|p| {
                let name = stem(p);
                (filter.is_empty() || name.to_lowercase().contains(filter))
                    .then_some((name, p.as_str()))
            })
            .collect::<Vec<_>>();
        let mut dirs = folders
            .iter()
            .filter(|(name, _)| filter.is_empty() || name.to_lowercase().contains(filter))
            .map(|(name, p)| (*name, p.as_str()))
            .collect::<Vec<_>>();
        if filter.is_empty() || "папки".contains(filter) || "folders".contains(filter) {
            dirs.push((tr("Другие папки"), ""));
        }
        self.launcher_grid(u, &apps, false);
        self.launcher_grid(u, &dirs, true);
        let found = !apps.is_empty() || !dirs.is_empty();
        self.programs = programs;
        self.shortcuts.folders = folders;
        found
    }
    fn gallery_row(&mut self, u: &mut Ui, row: &[Tile], start: usize, height: f32, scroll: bool) {
        let (line, _) =
            u.allocate_exact_size(vec2(u.available_width(), height + 27.), Sense::hover());
        for (i, tile) in row.iter().enumerate() {
            let rect =
                Rect::from_min_size(line.min + vec2(tile.x + 2., 1.), vec2(tile.width, height));
            let selected = self.selected_tile == Some(start + i);
            if selected && scroll {
                u.scroll_to_rect(rect.expand(12.), None);
            }
            if !u.is_rect_visible(rect.expand(23.)) {
                continue;
            }
            let id = tile.id;
            let title = catalog::display(id);
            let mut b = rect;
            b.max.y += 23.;
            let active = self.cfg.layout.iter().any(|w| w == id);
            let resp = u
                .interact(b, Id::new(("widget", id)), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::Grab)
                .on_hover_text(if title == id {
                    title.to_owned()
                } else {
                    format!("{title}  ·  {id}")
                });
            resp.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, active, title)
            });
            self.paint(u, rect, id, resp.hovered(), Face::Preview);
            if selected || resp.has_focus() {
                u.painter().rect_stroke(
                    rect.expand(1.),
                    self.cfg.style.radius,
                    Stroke::new(1.5_f32, self.accent()),
                    StrokeKind::Outside,
                );
            }
            let compact = match title {
                "Analog Classic" => "Classic",
                "Analog Classic Dark" => "Dark",
                "Analog Minimal" => "Minimal",
                _ => title,
            };
            caption(u, b, compact, active);
            if resp.clicked() {
                self.select_widget(id);
            }
            if resp.drag_started() {
                self.grab_x = u.input(|i| i.pointer.press_origin()).map_or(0., |p| {
                    (p.x - rect.center().x) * self.tile_width(id) / rect.width()
                });
                self.drag = Some(id.to_owned());
                self.selected_tile = None;
            }
        }
        u.add_space(6.);
    }

    pub(super) fn gallery(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let side = (full.width() * 0.2).clamp(144., 218.);
        let x = full.left() + side;
        let mut left = ui.new_child(
            UiBuilder::new().max_rect(Rect::from_min_max(full.min, pos2(x - 9., full.bottom()))),
        );
        let query = self.categories(&mut left);
        let fg = ui.visuals().text_color();
        ui.painter().vline(
            x,
            full.y_range().expand(11.),
            Stroke::new(1_f32, fg.gamma_multiply(0.08)),
        );
        let mut right = ui.new_child(
            UiBuilder::new().max_rect(Rect::from_min_max(pos2(x + 20., full.top()), full.max)),
        );
        let filter = self.filter.trim().to_lowercase();
        let width = (right.available_width() - 27.).max(56.);
        let height = (width / 11.4).clamp(52., 75.);
        let list = catalog::arrange(self.group, &filter, width, |id| {
            let w = self.tile_width(id);
            if id == "Apps" {
                w.min(height * 3.7)
            } else {
                w * height / self.height()
            }
        });
        let mut close = false;
        right.horizontal(|u| {
            u.label(RichText::new(section(self.group).0).font(strong(18.)));
            egui::Frame::NONE
                .fill(fg.gamma_multiply(0.07))
                .corner_radius(9)
                .inner_margin(Margin::symmetric(7, 1))
                .show(u, |u| u.weak(list.len().to_string()));
            u.weak(veladock::local_format!(
                "{} на панели",
                "{} on dock",
                self.cfg.layout.len()
            ));
            if width > 535. {
                u.weak(tr("·  Примеры")).on_hover_text(tr(
                    "Отключённые виджеты показаны с демонстрационными данными.",
                ));
            }
            u.with_layout(Layout::right_to_left(Align::Center), |u| {
                close = tiles::close(u)
            });
        });
        if close {
            self.dismiss();
            return;
        }
        let scroll = self.gallery_keys(&right, &list, &query);
        ScrollArea::vertical()
            .id_salt(("gallery", self.group, &filter))
            .auto_shrink([false, false])
            .show(&mut right, |u| {
                let mut start = 0;
                let mut found = false;
                for i in SECTIONS {
                    if self.group != 0 && self.group != i {
                        continue;
                    }
                    if list.get(start).is_some_and(|t| t.section == i) {
                        if self.group == 0 {
                            let (name, code) = section(i);
                            heading(u, name, code);
                        } else {
                            u.add_space(10.);
                        }
                        while let Some(t) = list.get(start).filter(|t| t.section == i) {
                            let len = list[start..].iter().take_while(|b| b.row == t.row).count();
                            self.gallery_row(u, &list[start..start + len], start, height, scroll);
                            start += len;
                        }
                    }
                    if i == 4 {
                        found = self.shortcut_rows(u, &filter);
                    }
                }
                if list.is_empty() && !found {
                    u.weak(tr("По этому запросу ничего не найдено"));
                }
            });
    }
}
