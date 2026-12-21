use super::*;
const COLORS: [Color32; 5] = [
    BLUE,
    GREEN,
    rgb(154, 103, 235),
    rgb(247, 157, 24),
    rgb(135, 146, 155),
];
pub(super) fn bars(ui: &Ui, r: Rect, numbers: &[u64], tone: Color32) {
    let scale = numbers.iter().max().copied().unwrap_or(1).max(1) as f32;
    let w = r.width() / numbers.len() as f32;
    let gap = (w * 0.16).min(5.);
    let p = ui.painter();
    for (i, n) in numbers.iter().enumerate() {
        let x = r.left() + w * i as f32;
        let bottom = r.bottom();
        let a = Rect::from_min_max(
            pos2(x + gap, bottom - r.height() * (*n as f32 / scale)),
            pos2(x + w - gap, bottom),
        );
        if *n > 0 {
            p.rect_filled(a, 2, tone);
        } else {
            p.hline(
                a.x_range(),
                bottom,
                Stroke::new(1_f32, tone.gamma_multiply(0.3)),
            );
        }
    }
}
impl Dock {
    pub(super) fn timeline(&self, u: &Ui, r: Rect, date: NaiveDate) {
        let painter = u.painter();
        let w = r.width() / 24.;
        let track = r.shrink2(vec2(0., r.height() * 0.2));
        let day = self.cfg.days.get(&date.to_string());
        let x = |minute: u16| r.left() + r.width() * minute.min(1440) as f32 / 1440.;
        let muted = u.visuals().text_color().gamma_multiply(0.22);
        for h in 0..24 {
            let left = r.left() + w * h as f32;
            let right = left + w - 1.;
            painter.hline(left..=right, track.bottom(), Stroke::new(1_f32, muted));
            if let Some(d) = day {
                let mut y = track.bottom();
                let max = d.hours.iter().max().copied().unwrap_or(0).max(1) as f32;
                let mut b = d.hours[h];
                for (i, color) in COLORS.iter().enumerate() {
                    let n = b.min(u32::from(d.categories[i][h]));
                    b -= n;
                    let up = y - track.height() * n as f32 / max;
                    if n > 0 {
                        painter.rect_filled(
                            Rect::from_min_max(pos2(left, up), pos2(right, y)),
                            1,
                            *color,
                        );
                    }
                    y = up;
                }
                if b > 0 {
                    painter.rect_filled(
                        Rect::from_min_max(
                            pos2(left, y - track.height() * b as f32 / max),
                            pos2(right, y),
                        ),
                        1,
                        COLORS[4],
                    );
                }
            }
        }
        if let Some(d) = day {
            for m in &d.rounds_at {
                painter.circle_filled(pos2(x(*m), r.bottom() - 2.), 2., RED);
            }
        }
        for events in std::iter::once(&self.cfg.events)
            .chain(self.feeds.values.get("Calendar").map(|v| &v.events))
        {
            if let Some(s) = events.get(&date.to_string()) {
                for line in s.lines() {
                    if let Some((clock, _)) = line.split_once(' ')
                        && let Ok(t) = chrono::NaiveTime::parse_from_str(clock, "%H:%M")
                    {
                        painter.circle_filled(
                            pos2(x((t.hour() * 60 + t.minute()) as u16), r.top() + 2.),
                            2.5,
                            COLORS[2],
                        );
                    }
                }
            }
        }
        if date == Local::now().date_naive() {
            if let Some(times) = self.feeds.values.values().find_map(|c| {
                let w = c.weather.as_ref()?;
                let delta = (Local::now().offset().local_minus_utc() - w.offset) / 60;
                Some(
                    w.sun?
                        .map(|m| (i32::from(m) + delta).rem_euclid(1440) as u16),
                )
            }) {
                for m in times {
                    painter.circle_filled(pos2(x(m), r.top() + 2.), 2.5, COLORS[3]);
                }
            }
            let t = Local::now();
            painter.vline(
                x((t.hour() * 60 + t.minute()) as u16),
                track.y_range(),
                Stroke::new(1.5_f32, u.visuals().text_color()),
            );
        }
    }
    fn activity(&mut self, ui: &mut Ui, id: &str) {
        ui.checkbox(&mut self.cfg.track, "Учитывать активное время");
        let today = Local::now().date_naive();
        let week = chrono::Duration::weeks(1);
        ui.horizontal(|u| {
            u.selectable_value(&mut self.weekly, false, "День");
            u.selectable_value(&mut self.weekly, true, "Неделя");
            if u.add_enabled(
                self.selected > today - chrono::Duration::days(364),
                Button::new("‹"),
            )
            .clicked()
            {
                self.selected = (self.selected - week).max(today - chrono::Duration::days(364));
            }
            if u.button("Сегодня").clicked() {
                self.selected = today;
            }
            if u.add_enabled(self.selected < today, Button::new("›"))
                .clicked()
            {
                self.selected = (self.selected + week).min(today);
            }
        });
        let monday = self.selected
            - chrono::Duration::days(i64::from(self.selected.weekday().num_days_from_monday()));
        ui.horizontal_wrapped(|u| {
            for i in 0..7 {
                let date = monday + chrono::Duration::days(i);
                if u.add_enabled(
                    date <= today,
                    Button::new(date.format("%d.%m").to_string())
                        .selected(date == self.selected && !self.weekly),
                )
                .clicked()
                {
                    self.selected = date;
                    self.weekly = false;
                }
            }
        });
        if !self.weekly && id == "Day Timeline" {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 82.), Sense::hover());
            self.timeline(ui, r, self.selected);
            ui.horizontal_wrapped(|u| {
                for (color, label) in COLORS.into_iter().zip(veladock::CATEGORIES) {
                    u.colored_label(color, label);
                }
            });
            ui.small("Метки сверху — встречи, восход и закат при включённой погоде. Снизу — завершённые раунды.");
        }
        let (numbers, apps, rounds): (Vec<_>, _, _) = if self.weekly {
            let (days, apps, n) = self.cfg.week(self.selected);
            (days.to_vec(), apps, n)
        } else if let Some(d) = self.cfg.days.get(&self.selected.to_string()) {
            (
                d.hours.map(u64::from).to_vec(),
                d.apps
                    .iter()
                    .map(|(k, v)| (k.as_str(), u64::from(*v)))
                    .collect(),
                u64::from(d.rounds),
            )
        } else {
            ui.weak("За этот день данных нет.");
            return;
        };
        let total = numbers.iter().sum::<u64>();
        ui.strong(format!("{}   •   Фокус × {rounds}", duration(total)));
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 66.), Sense::hover());
        bars(ui, rect, &numbers, BLUE);
        if let Some(p) = response.hover_pos() {
            let i = (((p.x - rect.left()) / rect.width()) * numbers.len() as f32) as usize;
            if let Some(n) = numbers.get(i) {
                let key = if self.weekly {
                    (monday + chrono::Duration::days(i as i64))
                        .format("%d.%m")
                        .to_string()
                } else {
                    format!("{i:02}:00")
                };
                response.on_hover_text(format!("{key}    {}", duration(*n)));
            }
        }
        let mut apps: Vec<_> = apps.into_iter().collect();
        apps.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
        for (app, n) in apps {
            ui.horizontal(|u| {
                u.monospace(duration(n));
                u.add(
                    ProgressBar::new(n as f32 / total.max(1) as f32)
                        .desired_width(95.)
                        .desired_height(6.),
                );
                u.label(app);
            });
        }
    }
    pub(super) fn productivity(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "Timer" | "Stopwatch" | "Pomodoro" => {
                let ms = self.millis();
                let (running, n) = match id {
                    "Timer" => (
                        self.timer.running(),
                        self.timer.remaining_seconds(ms, self.cfg.timer),
                    ),
                    "Pomodoro" => (
                        self.pomo.running(),
                        self.pomo
                            .remaining_seconds(ms, self.cycle.seconds(&self.cfg)),
                    ),
                    _ => (self.watch.running(), self.watch.elapsed(ms)),
                };
                ui.vertical_centered(|u| {
                    u.label(
                        RichText::new(if id == "Stopwatch" {
                            stopwatch(n)
                        } else {
                            duration(n)
                        })
                        .size(38.),
                    );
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
                                self.cycle = Cycle::default()
                            }
                            _ => self.watch.reset(),
                        }
                    }
                    if id == "Stopwatch" && u.add_enabled(running, Button::new("Круг")).clicked()
                    {
                        self.clock_action(id)
                    }
                    if id == "Pomodoro" && u.button("Пропустить").clicked() {
                        self.advance()
                    }
                });
                if id == "Timer" {
                    ui.add_space(10.);
                    let w = (ui.available_width() - ui.spacing().item_spacing.x * 2.) / 3.;
                    Grid::new("presets").num_columns(3).show(ui, |u| {
                        for (idx, n) in [1, 3, 5, 10, 15, 20, 30, 45, 60].into_iter().enumerate() {
                            if u.add_sized(
                                [w, 32.],
                                Button::new(format!("{n} мин")).selected(self.cfg.timer == n * 60),
                            )
                            .clicked()
                            {
                                self.cfg.timer = n * 60;
                                self.timer.reset()
                            }
                            if idx % 3 == 2 {
                                u.end_row();
                            }
                        }
                    });
                    self.timer_settings(ui);
                } else if id == "Pomodoro" {
                    ui.label(format!(
                        "{}  {}/4",
                        if self.cycle.resting() {
                            "Перерыв"
                        } else {
                            "Фокус"
                        },
                        self.cycle.index()
                    ));
                    ui.add(Slider::new(&mut self.cfg.focus, 1..=180).text("Фокус, мин"));
                    ui.add(Slider::new(&mut self.cfg.rest, 1..=60).text("Отдых, мин"));
                    ui.add(
                        Slider::new(&mut self.cfg.long_rest, 1..=90).text("После 4 раундов, мин"),
                    );
                    ui.separator();
                    ui.label("Открывать музыку в начале фокуса");
                    ui.add(
                        TextEdit::singleline(&mut self.cfg.focus_music)
                            .hint_text("Ссылка YouTube или Spotify")
                            .desired_width(f32::INFINITY),
                    );
                    if !self.cfg.focus_music.trim().is_empty()
                        && veladock::timer::music_url(&self.cfg.focus_music).is_none()
                    {
                        ui.colored_label(RED, "Укажите HTTPS-ссылку на YouTube или Spotify.");
                    }
                } else {
                    for (i, lap) in self.watch.laps.iter().enumerate().rev() {
                        let start = if i == 0 { 0 } else { self.watch.laps[i - 1] };
                        ui.label(format!(
                            "Круг {}     {}     всего {}",
                            i + 1,
                            stopwatch(*lap - start),
                            stopwatch(*lap)
                        ));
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
                let now = Local::now().naive_local();
                let (streak, week) = self.cfg.streak(now.date());
                ui.strong(format!(
                    "За неделю    {}    •    Дней подряд    {streak}",
                    week.iter().sum::<u64>()
                ));
                let (area, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::hover());
                bars(
                    ui,
                    Rect::from_min_max(area.min + vec2(0., 12.), area.max - vec2(0., 17.)),
                    &week,
                    GREEN,
                );
                for (i, label) in ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"]
                    .iter()
                    .enumerate()
                {
                    let x = area.left() + area.width() * (i as f32 + 0.5) / 7.;
                    let color = ui.visuals().text_color();
                    text(ui, pos2(x, area.bottom() - 7.), label, 11., color);
                    text(
                        ui,
                        pos2(x, area.top() + 5.),
                        &week[i].to_string(),
                        10.,
                        color,
                    );
                }
                let done = self.cfg.todos.iter().filter(|t| t.done).count();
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
                        self.cfg.todos.insert(
                            0,
                            veladock::timer::Todo::new(std::mem::take(&mut self.edit)),
                        );
                        response.request_focus();
                    }
                });
                let mut remove = None;
                let mut changed = None;
                for (i, task) in self.cfg.todos.iter_mut().enumerate() {
                    ui.horizontal(|u| {
                        let mut checked = task.done;
                        if u.checkbox(&mut checked, "").changed() {
                            changed = Some((i, checked));
                        }
                        u.add(TextEdit::singleline(&mut task.title).desired_width(215.));
                        if !task.done {
                            let label = task
                                .due
                                .map(|t| t.format("%d.%m %H:%M").to_string())
                                .unwrap_or("Напомнить".into());
                            u.menu_button(label, |u| {
                                for (caption, n) in [
                                    ("Через 5 минут", 5),
                                    ("Через 15 минут", 15),
                                    ("Через час", 60),
                                    ("Через сутки", 1440),
                                ] {
                                    if u.button(caption).clicked() {
                                        task.due = Some(now + chrono::Duration::minutes(n));
                                        u.close();
                                    }
                                }
                                if u.button("Отменить").clicked() {
                                    task.due = None;
                                    u.close();
                                }
                            });
                        }
                        if u.button("×").clicked() {
                            remove = Some(i)
                        }
                    });
                }
                if let Some((i, value)) = changed {
                    self.cfg.set_done(i, value, now.date());
                }
                if let Some(i) = remove {
                    self.cfg.todos.remove(i);
                }
                if done > 0 && ui.button("Убрать выполненные").clicked() {
                    self.cfg.todos.retain(|t| !t.done)
                }
            }
            "7 Days" => {
                self.calendar(ui);
                ui.separator();
                self.online(ui, id);
            }
            "Calendar" | "Date" | "Day Number" => self.calendar(ui),
            "Day Timeline" | "Screen Time" => self.activity(ui, id),
            _ => {
                ui.checkbox(&mut self.cfg.use12, "12-часовой формат");
                ui.checkbox(&mut self.cfg.seconds, "Секунды");
                ui.add(Slider::new(&mut self.cfg.clock_count, 1..=6).text("Часов на панели"));
                for (i, z) in self
                    .cfg
                    .zones
                    .iter_mut()
                    .take(self.cfg.clock_count)
                    .enumerate()
                {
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
        u.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.cfg.ics);
            files::browse(ui, self.hwnd, &mut self.cfg.ics, &mut self.err, false);
        });
        u.small("Повторяющиеся события файла отображаются только в дату начала.");
        u.horizontal(|u| {
            for (i, label) in net::CALENDARS.iter().enumerate() {
                if u.selectable_value(&mut self.calendar_service, i, *label)
                    .changed()
                {
                    self.token.clear();
                    self.client.clear();
                    self.client_secret.clear();
                }
            }
        });
        u.add(
            TextEdit::singleline(&mut self.token)
                .password(true)
                .hint_text("Токен OAuth для чтения событий"),
        );
        let service = net::CALENDARS[self.calendar_service];
        self.sign_in(u, service);
        let mut refresh = false;
        u.horizontal(|u| {
            if u.add_enabled(!self.token.trim().is_empty(), Button::new("Подключить"))
                .clicked()
            {
                match net::save_key(service, self.token.trim()) {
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
            if self.cfg.calendars[self.calendar_service] && u.button("Отключить").clicked()
            {
                self.cfg.calendars[self.calendar_service] = false;
                if self.login.as_ref().is_some_and(|l| l.service == service) {
                    self.login = None;
                }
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
