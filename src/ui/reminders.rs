use super::*;
use chrono::DateTime;
use veladock::timer::BREAKS;
fn chime(file: &str) {
    use windows::{
        Win32::{
            Media::Audio::*, System::Diagnostics::Debug::MessageBeep,
            UI::WindowsAndMessaging::MB_OK,
        },
        core::HSTRING,
    };
    if shell::local_path(file)
        && file.to_ascii_lowercase().ends_with(".wav")
        && unsafe {
            PlaySoundW(
                &HSTRING::from(file),
                None,
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            )
        }
        .as_bool()
    {
        return;
    }
    unsafe {
        let _ = MessageBeep(MB_OK);
    }
}

impl Dock {
    pub(super) fn check_reminders(&mut self, now: DateTime<Local>) {
        self.reminders.tick(self.now, self.cfg.reminders, |text| {
            if !self.messages.iter().any(|(s, _)| s == text) {
                self.messages.push_back((text.into(), 2));
            }
        });
        for todo in &mut self.cfg.todos {
            if !todo.done && todo.due.is_some_and(|t| t <= now.naive_local()) {
                todo.due = None;
                self.messages.push_back((short(&todo.title, 40), 2));
            }
        }
        if self.cfg.event_lead > 0 && self.next_event != now.timestamp() / 60 {
            self.next_event = now.timestamp() / 60;
            let time = now + chrono::Duration::minutes(self.cfg.event_lead.into());
            let date = time.format("%F").to_string();
            let stamp = time.format("%H:%M ").to_string();
            for events in [
                Some(&self.cfg.events),
                self.feeds.values.get("Calendar").map(|c| &c.events),
            ]
            .into_iter()
            .flatten()
            {
                if let Some(items) = events.get(&date) {
                    for event in items.lines().filter(|s| s.starts_with(&stamp)) {
                        self.messages.push_back((short(event, 40), 2));
                    }
                }
            }
        }
        if self.alarm.is_empty()
            && !self.messages.is_empty()
            && !shell::fullscreen(self.bounds)
            && let Some((text, index)) = self.messages.pop_front()
        {
            self.alert(&text);
            if self.cfg.default_alert && !self.cfg.silent(now.hour() as u8) {
                chime(&self.cfg.sounds[index]);
            }
        }
    }
    pub(super) fn sound_settings(&mut self, ui: &mut Ui) {
        ui.switch(&mut self.cfg.default_alert, tr("Звуковые сигналы"));
        ui.weak(tr(
            "Выберите локальный WAV или оставьте поле пустым для системного звука.",
        ));
        for (label, path) in [tr("Таймер"), tr("Помодоро"), tr("Напоминания")]
            .into_iter()
            .zip(&mut self.cfg.sounds)
        {
            ui.horizontal(|u| {
                u.label(label);
                u.add(TextEdit::singleline(path).desired_width(210.));
                files::browse(u, self.hwnd, path, &mut self.err, false);
                if u.button("▶").on_hover_text(tr("Прослушать")).clicked() {
                    chime(path);
                }
                if u.button("×").clicked() {
                    path.clear();
                }
            });
            if !path.is_empty()
                && (!shell::local_path(path) || !path.to_lowercase().ends_with(".wav"))
            {
                ui.colored_label(RED, tr("Нужен локальный файл WAV."));
            }
        }
        ui.horizontal(|u| {
            u.label(tr("События календаря за"));
            u.add(
                DragValue::new(&mut self.cfg.event_lead)
                    .range(0..=120)
                    .suffix(tr(" мин")),
            );
            u.weak(tr("0 — без сигнала"));
        });
        ui.horizontal(|u| {
            let mut enabled = self.cfg.quiet_hours.is_some();
            if u.switch(&mut enabled, tr("Без звука ночью")).changed() {
                self.cfg.quiet_hours = enabled.then_some([22, 7]);
            }
            if let Some([from, to]) = &mut self.cfg.quiet_hours {
                u.label(tr("с"));
                u.add(DragValue::new(from).range(0..=23).suffix(tr(" ч")));
                u.label(tr("до"));
                u.add(DragValue::new(to).range(0..=23).suffix(tr(" ч")));
            }
        });
    }
    pub(super) fn timer_settings(&mut self, ui: &mut Ui) {
        let mut h = self.cfg.timer / 3600;
        let mut m = self.cfg.timer % 3600 / 60;
        let mut sec = self.cfg.timer % 60;
        ui.horizontal(|u| {
            let mut changed = false;
            for (value, label, max) in [
                (&mut h, tr(" ч"), 24),
                (&mut m, tr(" мин"), 59),
                (&mut sec, tr(" с"), 59),
            ] {
                changed |= u
                    .add(DragValue::new(value).range(0..=max).suffix(label))
                    .changed();
            }
            if changed {
                self.cfg.timer = (h * 3600 + m * 60 + sec).clamp(1, 86400);
                self.timer.reset();
            }
            if u.button(tr("Запомнить")).clicked() {
                self.cfg.save_preset();
            }
        });
        let mut remove = None;
        ui.horizontal_wrapped(|u| {
            for (i, t) in self.cfg.timer_presets.iter().enumerate() {
                if u.button(duration(*t)).clicked() {
                    self.cfg.timer = *t;
                    self.timer.reset();
                }
                if u.small_button("×").clicked() {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            self.cfg.timer_presets.remove(i);
        }
        ui.separator();
        ui.label(tr("Напоминания"));
        for (label, t) in BREAKS.into_iter().zip(&mut self.cfg.reminders) {
            ui.horizontal(|u| {
                let mut enabled = *t > 0;
                if u.switch(&mut enabled, tr(label)).changed() {
                    *t = if enabled { 45 } else { 0 };
                }
                if enabled {
                    u.label(tr("каждые"));
                    u.add(DragValue::new(t).range(1..=360).suffix(tr(" мин")));
                }
            });
        }
    }
}
