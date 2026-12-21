use super::*;
impl Dock {
    pub(super) fn productivity(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "Timer" | "Stopwatch" | "Pomodoro" => {
                let (running, n) = match id {
                    "Timer" => (
                        self.timer.running(),
                        self.timer.remaining(self.now, self.cfg.timer),
                    ),
                    "Pomodoro" => (
                        self.pomo.running(),
                        self.pomo.remaining(self.now, self.phase()),
                    ),
                    _ => (self.watch.running(), self.watch.elapsed(self.now)),
                };
                ui.vertical_centered(|u| {
                    u.label(RichText::new(duration(n)).size(38.));
                });
                ui.horizontal(|u| {
                    if u.button(if running {
                        "II   Пауза"
                    } else {
                        "▶   Старт"
                    })
                    .clicked()
                    {
                        self.toggle(id)
                    }
                    if u.button("Сбросить").clicked() {
                        match id {
                            "Timer" => self.timer.reset(),
                            "Pomodoro" => {
                                self.pomo.reset();
                                self.resting = false
                            }
                            _ => self.watch.reset(),
                        }
                    }
                    if id == "Stopwatch" && u.button("Круг").clicked() {
                        self.watch.lap(self.now)
                    }
                    if id == "Pomodoro" && u.button("Пропустить").clicked() {
                        self.resting = !self.resting;
                        self.pomo.reset();
                        self.pomo.toggle(self.now)
                    }
                });
                if id == "Timer" {
                    ui.horizontal_wrapped(|u| {
                        for n in [1, 3, 5, 10, 15, 20, 30, 45, 60] {
                            if u.selectable_label(self.cfg.timer == n * 60, format!("{n} мин"))
                                .clicked()
                            {
                                self.cfg.timer = n * 60;
                                self.timer.reset()
                            }
                        }
                    });
                    ui.add(
                        DragValue::new(&mut self.cfg.timer)
                            .range(1..=86400)
                            .suffix(" секунд"),
                    );
                } else if id == "Pomodoro" {
                    ui.label(if self.resting {
                        "Перерыв"
                    } else {
                        "Фокус"
                    });
                    ui.add(Slider::new(&mut self.cfg.focus, 1..=180).text("Фокус, мин"));
                    ui.add(Slider::new(&mut self.cfg.rest, 1..=60).text("Отдых, мин"));
                } else {
                    for (i, lap) in self.watch.laps.iter().enumerate().rev() {
                        ui.label(format!("Круг {}     {}", i + 1, duration(*lap)));
                    }
                }
            }
            "Notes" => {
                ui.add(
                    TextEdit::multiline(&mut self.cfg.notes)
                        .desired_width(f32::INFINITY)
                        .desired_rows(3)
                        .hint_text("Новая заметка"),
                );
                if ui.button("Сохранить").clicked() && !self.cfg.notes.trim().is_empty() {
                    self.cfg
                        .notebook
                        .insert(0, std::mem::take(&mut self.cfg.notes));
                    self.save();
                }
                let mut remove = None;
                for (i, n) in self.cfg.notebook.iter_mut().enumerate() {
                    ui.horizontal(|u| {
                        u.add(TextEdit::multiline(n).desired_width(360.).desired_rows(1));
                        if u.button("×").clicked() {
                            remove = Some(i)
                        }
                    });
                }
                if let Some(i) = remove {
                    self.cfg.notebook.remove(i);
                }
            }
            "Todos" => {
                let done = self.cfg.todos.iter().filter(|t| t.0).count();
                ui.add(
                    ProgressBar::new(done as f32 / self.cfg.todos.len().max(1) as f32)
                        .text(format!("{done} из {}", self.cfg.todos.len())),
                );
                ui.horizontal(|u| {
                    let response =
                        u.add(TextEdit::singleline(&mut self.edit).hint_text("Новая задача"));
                    if (u.button("+").clicked()
                        || response.lost_focus() && u.input(|i| i.key_pressed(Key::Enter)))
                        && !self.edit.trim().is_empty()
                    {
                        self.cfg
                            .todos
                            .insert(0, (false, std::mem::take(&mut self.edit)));
                        response.request_focus();
                    }
                });
                let mut remove = None;
                for (i, (done, title)) in self.cfg.todos.iter_mut().enumerate() {
                    ui.horizontal(|u| {
                        u.checkbox(done, "");
                        u.text_edit_singleline(title);
                        if u.button("×").clicked() {
                            remove = Some(i)
                        }
                    });
                }
                if let Some(i) = remove {
                    self.cfg.todos.remove(i);
                }
                if done > 0 && ui.button("Убрать выполненные").clicked() {
                    self.cfg.todos.retain(|t| !t.0)
                }
            }
            "Calendar" | "7 Days" | "Date" | "Day Number" => self.calendar(ui),
            "Day Timeline" | "Screen Time" => {
                ui.checkbox(&mut self.cfg.track, "Учитывать активное время");
                ui.horizontal_wrapped(|u| {
                    for offset in 0..7 {
                        let d = Local::now().date_naive() - chrono::Duration::days(offset);
                        u.selectable_value(&mut self.selected, d, d.format("%d.%m").to_string());
                    }
                });
                if let Some(d) = self.cfg.days.get(&self.selected.to_string()) {
                    ui.label(format!(
                        "{}   •   Фокус × {}",
                        duration(d.total()),
                        d.rounds
                    ));
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 66.), Sense::hover());
                    for (i, n) in d.hours.iter().enumerate() {
                        let w = r.width() / 24.;
                        let x = r.left() + w * i as f32;
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                pos2(x, r.bottom() - r.height() * (*n as f32 / 3600.).min(1.)),
                                pos2(x + w - 2., r.bottom()),
                            ),
                            2,
                            BLUE,
                        );
                    }
                    let mut apps: Vec<_> = d.apps.iter().collect();
                    apps.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
                    for (app, n) in apps {
                        ui.label(format!("{}    {}", duration(*n as u64), app));
                    }
                } else {
                    ui.weak("За этот день данных нет.");
                }
            }
            _ => {
                ui.checkbox(&mut self.cfg.use12, "12-часовой формат");
                ui.checkbox(&mut self.cfg.seconds, "Секунды");
                for (i, z) in self.cfg.zones.iter_mut().enumerate() {
                    let city = &mut self.cfg.cities[i];
                    ui.horizontal(|u| {
                        u.label(format!("Город {}", i + 1));
                        u.add(
                            TextEdit::singleline(city)
                                .desired_width(164.)
                                .hint_text("Europe/Moscow"),
                        );
                        ComboBox::from_id_salt(("city", i))
                            .selected_text("Выбрать")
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
                                            "Смещение вручную"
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
                        ui.weak("Неизвестный часовой пояс. Используется ручное смещение.");
                    }
                    ui.add(
                        Slider::new(z, -720..=840)
                            .step_by(15.)
                            .text(format!("Часы {} • минуты от UTC", i + 1)),
                    );
                }
                if ui.button("Дата и время Windows").clicked() {
                    shell::open("ms-settings:dateandtime");
                }
            }
        }
    }
    fn calendar(&mut self, ui: &mut Ui) {
        ui.horizontal(|u| {
            if u.button("‹").clicked()
                && let Some(d) = self.selected.checked_sub_months(chrono::Months::new(1))
            {
                self.selected = d;
            }
            u.strong(self.selected.format("%m.%Y").to_string());
            if u.button("›").clicked()
                && let Some(d) = self.selected.checked_add_months(chrono::Months::new(1))
            {
                self.selected = d;
            }
            if u.button("Сегодня").clicked() {
                self.selected = Local::now().date_naive();
            }
        });
        let remote = self.feeds.values.get("Calendar");
        let first = self.selected.with_day(1).unwrap();
        Grid::new("dates")
            .num_columns(7)
            .spacing([12., 3.])
            .show(ui, |u| {
                for n in ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"] {
                    u.weak(n);
                }
                u.end_row();
                let pad = first.weekday().num_days_from_monday();
                for _ in 0..pad {
                    u.label(" ");
                }
                for i in 1..=31 {
                    if let Some(d) = first.with_day(i) {
                        let mark = if self.cfg.events.contains_key(&d.to_string())
                            || remote.is_some_and(|c| c.events.contains_key(&d.to_string()))
                        {
                            "•"
                        } else {
                            ""
                        };
                        u.selectable_value(&mut self.selected, d, format!("{i:02}{mark}"));
                        if (pad + i).is_multiple_of(7) {
                            u.end_row();
                        }
                    }
                }
            });
        let key = self.selected.to_string();
        ui.separator();
        ui.horizontal(|u| {
            u.strong(self.selected.format("%d.%m").to_string());
            u.add(
                DragValue::new(&mut self.event_time[0])
                    .range(0..=23)
                    .min_decimals(0)
                    .suffix(" ч"),
            );
            u.add(
                DragValue::new(&mut self.event_time[1])
                    .range(0..=59)
                    .suffix(" мин"),
            );
            let response = u.add(
                TextEdit::singleline(&mut self.edit)
                    .desired_width(180.)
                    .hint_text("Новое событие"),
            );
            if u.button("+").clicked()
                || response.lost_focus() && u.input(|i| i.key_pressed(Key::Enter))
            {
                let t = chrono::NaiveTime::from_hms_opt(self.event_time[0], self.event_time[1], 0);
                veladock::agenda::add(&mut self.cfg.events, self.selected, t, &self.edit);
                self.edit.clear();
                response.request_focus();
            }
        });
        if let Some(notes) = remote.and_then(|card| card.events.get(&key)) {
            ui.strong(notes);
        }
        let mut value = self.cfg.events.get(&key).cloned().unwrap_or_default();
        if ui
            .add(
                TextEdit::multiline(&mut value)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("14:30 Встреча • по одному событию в строке"),
            )
            .changed()
        {
            if value.trim().is_empty() {
                self.cfg.events.remove(&key);
            } else {
                self.cfg.events.insert(key, value);
            }
        }
        if self.page == "Calendar" {
            ui.collapsing("Другие календари", |u| self.connections(u));
        }
    }
    fn connections(&mut self, u: &mut Ui) {
        if let Some(card) = self.feeds.values.get("Calendar") {
            for s in &card.rows {
                u.label(s);
            }
        }
        u.label("Локальный файл .ics • iCloud или другой календарь");
        u.add(TextEdit::singleline(&mut self.cfg.ics).desired_width(f32::INFINITY));
        u.small("Повторяющиеся события файла отображаются только в дату начала.");
        u.horizontal(|u| {
            for (i, label) in net::CALENDARS.iter().enumerate() {
                if u.selectable_value(&mut self.calendar_service, i, *label)
                    .changed()
                {
                    self.token.clear();
                }
            }
        });
        u.add(
            TextEdit::singleline(&mut self.token)
                .password(true)
                .hint_text("Токен OAuth для чтения событий"),
        );
        let service = net::CALENDARS[self.calendar_service];
        let mut refresh = false;
        u.horizontal(|u| {
            if u.add_enabled(!self.token.trim().is_empty(), Button::new("Подключить"))
                .clicked()
            {
                match net::save_key(service, self.token.trim()) {
                    Ok(()) => {
                        self.cfg.calendars[self.calendar_service] = true;
                        refresh = true;
                    }
                    Err(e) => self.err = e.to_string(),
                }
            }
            if self.cfg.calendars[self.calendar_service] && u.button("Отключить").clicked()
            {
                self.cfg.calendars[self.calendar_service] = false;
                if let Err(e) = net::save_key(service, "") {
                    self.err = e.to_string();
                }
                refresh = true;
            }
            if u.button("Обновить").clicked() {
                refresh = true;
            }
        });
        if refresh {
            self.token.clear();
            self.feeds.refresh("Calendar");
            self.feeds.tick(&self.cfg);
            self.save();
        }
    }
}
