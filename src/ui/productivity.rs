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
        ui.switch(&mut self.cfg.track, tr("Учитывать активное время"));
        ui.horizontal_wrapped(|u| {
            u.add_enabled_ui(self.cfg.track, |u| {
                let mut collect = self.cfg.track_sites;
                if u.switch(&mut collect, tr("Сайты в Edge и Firefox")).changed()
                    && (!collect || shell::confirm(self.hwnd,
                        tr("Учитывать время по сайтам?\n\nVelaDock получает адрес открытой страницы активного окна Edge или Firefox. В локальном файле до 365 дней активности хранятся только домены и время. Приватные окна могут распознаваться не во всех версиях браузера.")))
                {
                    self.cfg.track_sites = collect;
                    self.sites = None;
                    self.save();
                }
            });
            if self.cfg.days.values().any(|d| !d.sites.is_empty())
                && u.small_button(tr("Стереть сайты")).clicked()
                && shell::confirm(self.hwnd, tr("Удалить статистику сайтов за все дни и отключить сбор?"))
            {
                self.cfg.clear_sites();
                self.sites = None;
                self.save();
            }
        });
        let today = Local::now().date_naive();
        let week = chrono::Duration::weeks(1);
        ui.horizontal(|u| {
            u.selectable_value(&mut self.weekly, false, tr("День"));
            u.selectable_value(&mut self.weekly, true, tr("Неделя"));
            if u.add_enabled(
                self.selected > today - chrono::Duration::days(364),
                Button::new("‹"),
            )
            .clicked()
            {
                self.selected = (self.selected - week).max(today - chrono::Duration::days(364));
            }
            if u.button(tr("Сегодня")).clicked() {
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
                    u.colored_label(color, tr(label));
                }
            });
            ui.small(tr("Метки сверху — встречи, восход и закат при включённой погоде. Снизу — завершённые раунды."));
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
            ui.weak(tr("За этот день данных нет."));
            return;
        };
        let total = numbers.iter().sum::<u64>();
        ui.strong(veladock::local_format!(
            "{}   •   Фокус × {rounds}",
            "{}   •   Focus × {rounds}",
            duration(total)
        ));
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
        let sites = self.cfg.sites_from(
            if self.weekly { monday } else { self.selected },
            self.weekly,
        );
        for (label, items) in [(tr("Сайты"), sites), (tr("Приложения"), apps)] {
            if items.is_empty() {
                continue;
            }
            ui.strong(label);
            let mut rows: Vec<_> = items.into_iter().collect();
            rows.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
            for (name, n) in rows {
                ui.horizontal(|u| {
                    u.monospace(duration(n));
                    u.add(
                        ProgressBar::new(n as f32 / total.max(1) as f32)
                            .desired_width(95.)
                            .desired_height(6.),
                    );
                    u.label(name);
                });
            }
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
                        tr("II   Пауза")
                    } else {
                        tr("▶   Старт")
                    })
                    .clicked()
                    {
                        self.toggle(id)
                    }
                    if u.button(tr("Сбросить")).clicked() {
                        match id {
                            "Timer" => self.timer.reset(),
                            "Pomodoro" => {
                                self.pomo.reset();
                                self.cycle = Cycle::default()
                            }
                            _ => self.watch.reset(),
                        }
                    }
                    if id == "Stopwatch"
                        && u.add_enabled(running, Button::new(tr("Круг"))).clicked()
                    {
                        self.clock_action(id)
                    }
                    if id == "Pomodoro" && u.button(tr("Пропустить")).clicked() {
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
                                Button::new(veladock::local_format!("{n} мин", "{n} min"))
                                    .selected(self.cfg.timer == n * 60),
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
                            tr("Перерыв")
                        } else {
                            tr("Фокус")
                        },
                        self.cycle.index()
                    ));
                    ui.add(Slider::new(&mut self.cfg.focus, 1..=180).text(tr("Фокус, мин")));
                    ui.add(Slider::new(&mut self.cfg.rest, 1..=60).text(tr("Отдых, мин")));
                    ui.add(
                        Slider::new(&mut self.cfg.long_rest, 1..=90)
                            .text(tr("После 4 раундов, мин")),
                    );
                    ui.separator();
                    ui.label(tr("Открывать музыку в начале фокуса"));
                    ui.add(
                        TextEdit::singleline(&mut self.cfg.focus_music)
                            .hint_text(tr("Ссылка YouTube или Spotify"))
                            .desired_width(f32::INFINITY),
                    );
                    if !self.cfg.focus_music.trim().is_empty()
                        && veladock::timer::music_url(&self.cfg.focus_music).is_none()
                    {
                        ui.colored_label(RED, tr("Укажите HTTPS-ссылку на YouTube или Spotify."));
                    }
                } else {
                    for (i, lap) in self.watch.laps.iter().enumerate().rev() {
                        let start = if i == 0 { 0 } else { self.watch.laps[i - 1] };
                        ui.label(veladock::local_format!(
                            "Круг {}     {}     всего {}",
                            "Lap {}     {}     total {}",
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
                        .hint_text(tr("Новая заметка")),
                );
                if ui.button(tr("Сохранить")).clicked() && !self.cfg.notes.trim().is_empty()
                {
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
                ui.strong(veladock::local_format!(
                    "За неделю    {}    •    Дней подряд    {streak}",
                    "This week    {}    •    Streak in days    {streak}",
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
                for (i, label) in [
                    tr("Пн"),
                    tr("Вт"),
                    tr("Ср"),
                    tr("Чт"),
                    tr("Пт"),
                    tr("Сб"),
                    tr("Вс"),
                ]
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
                    ProgressBar::new(done as f32 / self.cfg.todos.len().max(1) as f32).text(
                        veladock::local_format!(
                            "{done} из {}",
                            "{done} of {}",
                            self.cfg.todos.len()
                        ),
                    ),
                );
                ui.horizontal(|u| {
                    let response =
                        u.add(TextEdit::singleline(&mut self.edit).hint_text(tr("Новая задача")));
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
                                .unwrap_or(tr("Напомнить").into());
                            u.menu_button(label, |u| {
                                for (caption, n) in [
                                    (tr("Через 5 минут"), 5),
                                    (tr("Через 15 минут"), 15),
                                    (tr("Через час"), 60),
                                    (tr("Через сутки"), 1440),
                                ] {
                                    if u.button(caption).clicked() {
                                        task.due = Some(now + chrono::Duration::minutes(n));
                                        u.close();
                                    }
                                }
                                if u.button(tr("Отменить")).clicked() {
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
                if done > 0 && ui.button(tr("Убрать выполненные")).clicked() {
                    self.cfg.todos.retain(|t| !t.done)
                }
            }
            "Day Timeline" | "Screen Time" => self.activity(ui, id),
            _ => {}
        }
    }
}
