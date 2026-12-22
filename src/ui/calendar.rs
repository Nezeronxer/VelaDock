use super::*;
use chrono::NaiveTime;
use veladock::{agenda, motion::OUT};

const MONTH: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];

pub(super) fn opens(id: &str) -> bool {
    id == "Calendar" || GROUPS[0].1.contains(&id)
}

fn time_picker(u: &mut Ui, at: &mut [u32; 2], use12: bool) {
    let value = NaiveTime::from_hms_opt(at[0], at[1], 0).unwrap_or_default();
    let label = value.format(veladock::clock(use12, false)).to_string();
    let response = u
        .add_sized(
            [if use12 { 92. } else { 68. }, 29.],
            Button::new(label).corner_radius(13),
        )
        .on_hover_text(tr("Время события"));
    let popup = Popup::from_toggle_button_response(&response)
        .align(RectAlign::TOP_START)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(if use12 { 161. } else { 105. });
    let fresh = response.clicked();
    popup.show(|u| {
        u.horizontal_top(|u| {
            u.spacing_mut().item_spacing = vec2(3., 2.);
            for (which, n) in [if use12 { 12 } else { 24 }, 60, if use12 { 2 } else { 0 }]
                .into_iter()
                .enumerate()
            {
                if n == 0 {
                    break;
                }
                let selected = match which {
                    0 if use12 => (at[0] + 11) % 12,
                    0 => at[0],
                    1 => at[1],
                    _ => at[0] / 12,
                };
                u.vertical(|u| {
                    u.set_width(49.);
                    ScrollArea::vertical()
                        .id_salt(("unit", which))
                        .max_height(196.)
                        .show(u, |u| {
                            for i in 0..n {
                                let label = if which == 2 {
                                    if i == 0 { "AM".into() } else { "PM".into() }
                                } else {
                                    format!("{:02}", i + u32::from(which == 0 && use12))
                                };
                                let b = u.add_sized(
                                    [44., 26.],
                                    Button::new(label).selected(selected == i),
                                );
                                if fresh && selected == i {
                                    b.scroll_to_me(Some(Align::Center));
                                }
                                if b.clicked() {
                                    match which {
                                        0 if use12 => {
                                            at[0] = agenda::period_hour(i + 1, at[0] >= 12)
                                        }
                                        0 => at[0] = i,
                                        1 => at[1] = i,
                                        _ => at[0] = agenda::period_hour(at[0], i == 1),
                                    }
                                }
                            }
                        });
                });
            }
        });
    });
}

fn action(u: &Ui, r: Rect, name: &str, icon: char, fallback: &str) -> bool {
    let b = u
        .interact(r, u.id().with(name), Sense::click())
        .on_hover_text(name)
        .on_hover_cursor(CursorIcon::PointingHand);
    let fg = u.visuals().text_color();
    if b.hovered() {
        u.painter()
            .circle_filled(r.center(), 12., fg.gamma_multiply(0.08));
    }
    tiles::glyph(u, r.center(), icon, fallback, 12., fg.gamma_multiply(0.8));
    b.clicked()
}

impl Dock {
    pub(super) fn calendar(&mut self, u: &mut Ui) {
        let full = u.max_rect();
        let side = self.calendar_options;
        if side {
            let mut settings = full;
            if full.width() >= 670. {
                settings.min.x += 357.;
                u.painter().vline(
                    settings.left() - 11.,
                    settings.y_range(),
                    Stroke::new(1_f32, u.visuals().faint_bg_color),
                );
            }
            let mut right = u.new_child(UiBuilder::new().id_salt("cal-options").max_rect(settings));
            right.set_clip_rect(settings);
            ScrollArea::vertical()
                .id_salt("cal-opts")
                .show(&mut right, |ui| {
                    if ui.button(tr("‹  К календарю")).clicked() {
                        self.calendar_options = false;
                        self.token.clear();
                        self.client_secret.clear();
                    }
                    ui.heading(tr("Синхронизация"));
                    if !self.err.is_empty() {
                        ui.colored_label(RED, &self.err);
                    }
                    self.connections(ui);
                    ui.separator();
                    let page = self.page.clone();
                    if matches!(page.as_str(), "Today" | "Clock & Weather" | "7 Days") {
                        ui.collapsing(tr("Погода"), |ui| self.online(ui, &page));
                    }
                    ui.collapsing(tr("Настройки часов"), |ui| {
                        self.clock_options(ui)
                    });
                    ui.collapsing(tr("Изменить события за день"), |ui| {
                        let key = self.selected.to_string();
                        let mut value = self.cfg.events.get(&key).cloned().unwrap_or_default();
                        if ui
                            .add(
                                TextEdit::multiline(&mut value)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(tr("14:30 Встреча • по одному событию в строке")),
                            )
                            .changed()
                        {
                            if value.trim().is_empty() {
                                self.cfg.events.remove(&key);
                            } else {
                                self.cfg.events.insert(key, value);
                            }
                        }
                    });
                });
            if full.width() < 670. {
                return;
            }
        }
        let r = Rect::from_min_size(full.min, vec2(full.width().min(336.), full.height()));
        let p = u.painter();
        let fg = u.visuals().text_color();
        let soft = fg.gamma_multiply(0.62);
        let fill = fg.gamma_multiply(0.055);
        let today = Local::now().date_naive();
        let top = r.top() + 13.;
        let date = self.selected;
        p.text(
            pos2(r.left() + 2., top),
            Align2::LEFT_CENTER,
            format!("{} {}", tr(MONTH[date.month0() as usize]), date.year()),
            strong(15.),
            fg,
        );
        let icon = |index: f32| {
            Rect::from_center_size(pos2(r.right() - 12. - index * 26., top), Vec2::splat(25.))
        };
        if action(u, icon(0.), tr("Закрыть"), '\u{e711}', "×") {
            self.dismiss();
            return;
        }
        if action(u, icon(1.), tr("Следующий месяц"), '\u{e76c}', "›")
            && let Some(d) = date.checked_add_months(chrono::Months::new(1))
        {
            self.selected = d;
        }
        if action(u, icon(2.), tr("Предыдущий месяц"), '\u{e76b}', "‹")
            && let Some(d) = date.checked_sub_months(chrono::Months::new(1))
        {
            self.selected = d;
        }
        let current = Rect::from_center_size(pos2(r.right() - 109., top), vec2(61., 24.));
        let b = u
            .interact(current, u.id().with("today"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if b.hovered() {
            p.rect_filled(current, 9, RED.gamma_multiply(0.08));
        }
        text(u, current.center(), tr("Сегодня"), 12., RED);
        if b.clicked() {
            self.selected = today;
        }
        if action(
            u,
            icon(5.9),
            tr("Синхронизация и настройки"),
            '\u{e713}',
            "⚙",
        ) {
            self.calendar_options = !side;
            self.token.clear();
            self.client_secret.clear();
        }
        if self.cfg.sync_calendar() {
            if self.feeds.syncing() {
                u.put(icon(6.9), Spinner::new().size(13.));
            } else if action(u, icon(6.9), tr("Синхронизировать"), '\u{e895}', "↻")
            {
                self.sync_calendar();
            }
        }
        let fg = u.visuals().text_color();
        let p = u.painter();
        let x = |i: usize| r.left() + (i as f32 + 0.5) * (r.width() / 7.);
        let h = ((r.height() - 231.) / 6.).clamp(23., 40.);
        for (i, day) in clocks::week().iter().enumerate() {
            text(u, pos2(x(i), top + 29.), day, 11., soft);
        }
        let event_time = |time: Option<NaiveTime>| {
            time.map(|t| t.format(veladock::clock(self.cfg.use12, false)).to_string())
                .unwrap_or_else(|| tr("Весь день").into())
        };
        let remote = self.feeds.values.get("Calendar").map(|v| &v.events);
        let small = h * 0.38;
        for (i, d) in agenda::grid(self.selected).into_iter().enumerate() {
            let at = pos2(x(i % 7), top + 43. + (0.5 + (i / 7) as f32) * h);
            let key = d.to_string();
            let local = self.cfg.events.get(&key);
            let external = remote.and_then(|events| events.get(&key));
            let cell = Rect::from_center_size(at, vec2(r.width() / 7., h));
            let b = u
                .interact(cell, u.id().with(("date", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            b.widget_info(|| {
                WidgetInfo::selected(WidgetType::Button, true, d == self.selected, &key)
            });
            if b.clicked() {
                self.selected = d;
            }
            let k = effects::tween(
                u,
                b.id.with("pick"),
                f32::from(d == self.selected),
                0.14,
                OUT,
            );
            if k > 0. {
                p.circle_filled(at, small * (0.9 + k * 0.1), RED.gamma_multiply(k));
            } else if b.hovered() {
                p.circle_filled(at, small, fill);
            }
            let ink = if k > 0.55 {
                Color32::WHITE
            } else if d == today {
                RED
            } else if d.month() == self.selected.month() {
                fg
            } else {
                fg.gamma_multiply(0.27)
            };
            p.text(at, Align2::CENTER_CENTER, d.day(), strong(13.), ink);
            if local.is_some() || external.is_some() {
                let mark = at + vec2(0., h * 0.435);
                if local.is_some() {
                    p.circle_filled(
                        mark - vec2(if external.is_some() { 2.4 } else { 0. }, 0.),
                        1.55,
                        RED,
                    );
                }
                if external.is_some() {
                    p.circle_filled(
                        mark + vec2(if local.is_some() { 2.4 } else { 0. }, 0.),
                        1.55,
                        BLUE,
                    );
                }
                let id = b.id.with("peek");
                if b.hovered() && !b.clicked() {
                    let start = u.input(|i| i.time);
                    let elapsed =
                        u.data_mut(|d| start - *d.get_temp_mut_or_insert_with(id, || start));
                    if elapsed < 0.2 {
                        u.ctx()
                            .request_repaint_after(std::time::Duration::from_secs_f64(
                                0.2 - elapsed,
                            ));
                    } else {
                        let k = if effects::enabled(u) {
                            OUT.at(((elapsed - 0.2) / 0.14) as f32)
                        } else {
                            1.
                        };
                        if k < 1. {
                            u.ctx().request_repaint();
                        }
                        let mut lines = agenda::day(local, external);
                        lines.truncate(5);
                        let size = vec2(227_f32.min(r.width()), 17. + lines.len() as f32 * 19.);
                        let x = (at.x - size.x / 2.)
                            .clamp(r.left(), (r.right() - size.x).max(r.left()));
                        let y = if cell.top() - size.y - 6. >= r.top() {
                            cell.top() - size.y - 6.
                        } else {
                            cell.bottom() + 6.
                        };
                        let rect = Rect::from_min_size(pos2(x, y + 3. * (1. - k)), size);
                        let mut tip = u
                            .ctx()
                            .layer_painter(LayerId::new(Order::Tooltip, id))
                            .with_clip_rect(r);
                        tip.multiply_opacity(k);
                        tip.rect_filled(
                            rect.translate(vec2(0., 2.)),
                            10,
                            Color32::from_black_alpha(25),
                        );
                        tip.rect_filled(
                            rect,
                            10,
                            if u.visuals().dark_mode {
                                rgb(51, 51, 57)
                            } else {
                                Color32::WHITE
                            },
                        );
                        tip.rect_stroke(
                            rect,
                            10,
                            Stroke::new(1_f32, fg.gamma_multiply(0.12)),
                            StrokeKind::Inside,
                        );
                        for (j, (time, title, _)) in lines.into_iter().enumerate() {
                            tiles::line(
                                &tip,
                                rect.min + vec2(10., 18. + j as f32 * 19.),
                                size.x - 20.,
                                &format!("{}  {title}", event_time(time)),
                                FontId::proportional(12.),
                                fg,
                            );
                        }
                    }
                } else {
                    u.data_mut(|d| d.remove::<f64>(id));
                }
            }
        }
        let split = top + 49. + h * 6.;
        p.hline(r.x_range(), split, Stroke::new(1_f32, fill));
        let day_label = if self.selected == today {
            tr("Сегодня").into()
        } else {
            self.selected.format("%d.%m.%Y").to_string()
        };
        p.text(
            pos2(r.left() + 3., split + 18.),
            Align2::LEFT_CENTER,
            day_label,
            strong(13.),
            fg,
        );
        let key = self.selected.to_string();
        let events = agenda::day(self.cfg.events.get(&key), remote.and_then(|e| e.get(&key)));
        p.text(
            pos2(r.right() - 3., split + 18.),
            Align2::RIGHT_CENTER,
            veladock::local_format!("Событий  {}", "Events  {}", events.len()),
            FontId::proportional(11.),
            soft,
        );
        let add = Rect::from_min_size(r.left_bottom() - vec2(0., 36.), vec2(r.width(), 34.));
        p.rect_filled(add, 16, fill);
        let list = Rect::from_min_max(pos2(r.left(), split + 33.), pos2(r.right(), add.top() - 5.));
        if events.is_empty() {
            text(u, list.center(), tr("Событий нет"), 13., soft);
        }
        let mut rows = u.new_child(UiBuilder::new().id_salt(self.selected).max_rect(list));
        rows.set_clip_rect(list);
        let mut remove = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut rows, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                for (time, title, local) in events {
                    let (row, b) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
                    if !ui.is_rect_visible(row) {
                        continue;
                    }
                    let p = ui.painter();
                    p.rect_filled(row, 9, fill);
                    p.vline(
                        row.left() + 9.,
                        (row.top() + 7.)..=(row.bottom() - 7.),
                        Stroke::new(2_f32, if local.is_some() { soft } else { BLUE }),
                    );
                    let start = row.left_center() + vec2(19., 0.);
                    tiles::line(
                        p,
                        start - vec2(0., 8.),
                        row.width() - 52.,
                        title,
                        strong(12.),
                        fg,
                    );
                    let clock = event_time(time);
                    tiles::line(
                        p,
                        start + vec2(0., 8.),
                        row.width() - 52.,
                        &clock,
                        FontId::proportional(11.),
                        soft,
                    );
                    b.on_hover_text(title);
                    if let Some(i) = local {
                        let del = Rect::from_center_size(
                            row.right_center() - vec2(15., 0.),
                            Vec2::splat(26.),
                        );
                        if ui
                            .push_id(i, |u| {
                                action(u, del, tr("Удалить событие"), '\u{e74d}', "×")
                            })
                            .inner
                        {
                            remove = Some(i);
                        }
                    }
                }
            });
        if let Some(i) = remove {
            agenda::remove(&mut self.cfg.events, self.selected, i);
            self.save();
        }
        let mut input = u.new_child(
            UiBuilder::new()
                .max_rect(add.shrink(2.))
                .layout(Layout::left_to_right(Align::Center)),
        );
        time_picker(&mut input, &mut self.event_time, self.cfg.use12);
        let b = input.add(
            TextEdit::singleline(&mut self.edit)
                .frame(false)
                .char_limit(256)
                .desired_width((input.available_width() - 40.).max(60.))
                .hint_text(tr("Новое событие")),
        );
        if input
            .add_sized([27., 27.], Button::new("+").corner_radius(13))
            .clicked()
            || b.lost_focus() && u.input(|i| i.key_pressed(Key::Enter))
        {
            let t = NaiveTime::from_hms_opt(self.event_time[0], self.event_time[1], 0);
            agenda::add(&mut self.cfg.events, self.selected, t, &self.edit);
            self.edit.clear();
            self.save();
            b.request_focus();
        }
    }

    fn sync_calendar(&mut self) {
        self.feeds.refresh("Calendar");
        self.feeds.tick(&self.cfg);
        self.save();
    }

    fn clock_options(&mut self, ui: &mut Ui) {
        ui.switch(&mut self.cfg.use12, tr("12-часовой формат"));
        ui.switch(&mut self.cfg.seconds, tr("Секунды"));
        ui.add(Slider::new(&mut self.cfg.clock_count, 1..=6).text(tr("Часов на панели")));
        for (i, z) in self
            .cfg
            .zones
            .iter_mut()
            .take(self.cfg.clock_count)
            .enumerate()
        {
            let city = &mut self.cfg.cities[i];
            ui.horizontal(|u| {
                u.label(veladock::local_format!("Город {}", "City {}", i + 1));
                u.add(
                    TextEdit::singleline(city)
                        .desired_width(164.)
                        .hint_text("Europe/Moscow"),
                );
                ComboBox::from_id_salt(("city", i))
                    .selected_text(tr("Выбрать"))
                    .show_ui(u, |u| {
                        for zone in [
                            "",
                            "Europe/Moscow",
                            "Europe/London",
                            "Europe/Paris",
                            "Asia/Tokyo",
                            "Asia/Kolkata",
                            "Asia/Shanghai",
                            "Asia/Dubai",
                            "America/New_York",
                            "America/Chicago",
                            "America/Los_Angeles",
                            "Australia/Sydney",
                        ] {
                            u.selectable_value(
                                city,
                                zone.to_owned(),
                                if zone.is_empty() {
                                    tr("Смещение вручную")
                                } else {
                                    zone
                                },
                            );
                        }
                    });
            });
            if city.parse::<chrono_tz::Tz>().is_ok() {
                continue;
            }
            if !city.is_empty() {
                ui.weak(tr(
                    "Неизвестный часовой пояс. Используется ручное смещение.",
                ));
            }
            ui.add(
                Slider::new(z, -720..=840)
                    .step_by(15.)
                    .text(veladock::local_format!(
                        "Часы {} • минуты от UTC",
                        "Clock {} • minutes from UTC",
                        i + 1
                    )),
            );
        }
        if ui.button(tr("Дата и время Windows")).clicked() {
            shell::open("ms-settings:dateandtime");
        }
    }

    fn connections(&mut self, u: &mut Ui) {
        if let Some(card) = self.feeds.values.get("Calendar") {
            for s in &card.rows {
                u.label(s);
            }
        }
        let mut refresh = false;
        let old = self.cfg.ics.clone();
        u.horizontal_wrapped(|ui| {
            ui.label(tr("Локальный .ics"));
            files::browse(ui, self.hwnd, &mut self.cfg.ics, &mut self.err, false);
            if !self.cfg.ics.is_empty() {
                ui.label(short(stem(&self.cfg.ics), 17))
                    .on_hover_text(&self.cfg.ics);
                if ui
                    .button("×")
                    .on_hover_text(tr("Убрать файл из календаря"))
                    .clicked()
                {
                    self.cfg.ics.clear();
                }
            }
        });
        if self.cfg.ics != old {
            if !self.cfg.ics.is_empty() && !self.cfg.ics.to_lowercase().ends_with(".ics") {
                self.cfg.ics = old;
                self.err = tr("Выберите файл календаря .ics").into();
            } else {
                refresh = true;
            }
        }
        u.weak(tr("Повторы из .ics • за последний месяц и на год вперёд."));
        u.horizontal_wrapped(|u| {
            for (i, label) in net::CALENDARS.iter().enumerate() {
                if u.selectable_value(&mut self.calendar_service, i, *label)
                    .changed()
                {
                    self.token.clear();
                    self.client.clear();
                    self.client_secret.clear();
                    self.err.clear();
                }
            }
        });
        let service = net::CALENDARS[self.calendar_service];
        let apple = service == net::ICLOUD;
        if apple {
            u.label(tr("Календарь по опубликованной ссылке iCloud доступен всем, кто её знает. Для закрытого календаря используйте локальный файл."));
            u.weak(tr("Ссылка хранится в диспетчере учётных данных Windows."));
        } else {
            self.sign_in(u, service);
        }
        u.add(
            TextEdit::singleline(&mut self.token)
                .char_limit(2560)
                .password(true)
                .hint_text(if apple {
                    tr("Ссылка webcal://… или https://…")
                } else {
                    tr("Токен OAuth для чтения событий")
                }),
        );
        u.horizontal_wrapped(|u| {
            if u.add_enabled(!self.token.trim().is_empty(), Button::new(tr("Подключить")))
                .clicked()
            {
                let value = self.token.trim();
                if apple && agenda::icloud_link(value).is_none() {
                    self.err = tr("Укажите ссылку на календарь с сервера iCloud").into();
                    return;
                }
                match net::save_key(service, value) {
                    Ok(()) => {
                        self.cfg.calendars[self.calendar_service] = true;
                        if self.login.as_ref().is_some_and(|l| l.service == service) {
                            self.login = None;
                        }
                        refresh = true;
                    }
                    Err(e) => self.err = e.to_string(),
                }
            }
            if self.cfg.calendars[self.calendar_service] && u.button(tr("Отключить")).clicked()
            {
                if self.login.as_ref().is_some_and(|l| l.service == service) {
                    self.login = None;
                }
                match net::save_key(service, "") {
                    Ok(()) => {
                        self.cfg.calendars[self.calendar_service] = false;
                        refresh = true;
                    }
                    Err(e) => self.err = e.to_string(),
                }
            }
            if u.add_enabled(!self.feeds.syncing(), Button::new(tr("Обновить")))
                .clicked()
            {
                refresh = true;
            }
        });
        if refresh {
            self.token.clear();
            self.err.clear();
            self.sync_calendar();
        }
    }
}
