use super::*;
use veladock::quick::*;

#[derive(Default)]
pub(super) struct Switches {
    pub(super) live: radio::Summary,
    pending: Option<Receiver<radio::Summary>>,
    next: u64,
    pub(super) row: veladock::motion::Row,
}

impl Dock {
    pub(super) fn buttons(&self) -> Vec<usize> {
        let s = &self.switches.live;
        visible(
            &self.cfg.switches,
            s.wifi,
            !s.ethernet.is_empty(),
            !s.usb.is_empty(),
        )
    }

    pub(super) fn switch_tick(&mut self, now: u64) -> bool {
        use std::sync::mpsc::TryRecvError;
        let mut changed = false;
        if let Some(job) = &self.updating {
            let result = match job.try_recv() {
                Err(TryRecvError::Empty) => return false,
                Err(_) => Err("Нет ответа от Windows".into()),
                Ok(result) => result,
            };
            self.updating = None;
            self.switches.next = 0;
            match result {
                Ok(s) => {
                    self.radios = s;
                    if self.page == "Quick Toggles" {
                        self.err.clear();
                    }
                }
                Err(e) => {
                    self.radios = Default::default();
                    if self.page == "Quick Toggles" {
                        self.err = e;
                    } else {
                        self.alert(&short(&e, 27));
                    }
                }
            }
            changed = true;
        }
        if let Some(rx) = &self.switches.pending {
            match rx.try_recv() {
                Ok(s) => {
                    self.switches.live = s;
                    self.switches.pending = None;
                    changed = true;
                }
                Err(TryRecvError::Empty) => return changed,
                Err(_) => self.switches.pending = None,
            }
        }
        if self.layout_has("Quick Toggles") && now >= self.switches.next {
            self.switches.next = now + if self.saver { 12 } else { 4 };
            self.switches.pending = Some(radio::inspect());
        }
        changed
    }
    pub(super) fn switch_click(&mut self, portion: f32) {
        let (tab, details) = hit(&self.buttons(), portion).unwrap_or((WIFI, true));
        if self.updating.is_some() {
            return;
        }
        if !details {
            let action = match tab {
                WIFI | BLUETOOTH => match self.switches.live.wireless[tab].as_slice() {
                    [(r, on)] => Some(radio::Action::Change(r.clone(), !*on)),
                    _ => None,
                },
                HOTSPOT => self
                    .switches
                    .live
                    .hotspot
                    .map(|on| radio::Action::Hotspot(!on)),
                FLIGHT => return self.control(Control::Flight),
                SAVER => return self.control(Control::Saver),
                QUIET => return self.control(Control::Quiet),
                _ => None,
            };
            if let Some(action) = action {
                self.dismiss();
                self.radio_tab = tab;
                self.updating = Some(radio::start(tab, action));
                return;
            }
        }
        if tab != self.radio_tab && self.page == "Quick Toggles" {
            self.page.clear();
        }
        self.radio_tab = tab;
        self.go("Quick Toggles");
    }
    pub(super) fn switch_settings(&mut self, u: &mut Ui) {
        u.horizontal_wrapped(|u| {
            for (enabled, label) in self.cfg.switches.iter_mut().zip(LABELS) {
                u.checkbox(enabled, label);
            }
        });
        u.weak("Wi-Fi, Ethernet и извлечение показаны при наличии устройства. Значок переключает, стрелка открывает список.");
    }
    pub(super) fn quick(&mut self, ui: &mut Ui) {
        use radio::Action;
        if self.updating.is_some() {
            ui.spinner();
            return;
        }
        let mut action = None;
        ui.horizontal_wrapped(|u| {
            for (i, label) in LABELS.iter().enumerate() {
                if u.selectable_value(&mut self.radio_tab, i, *label).changed() {
                    self.radios = Default::default();
                    self.switches.next = 0;
                    action = Some(Action::Read);
                }
            }
        });
        let show = match self.radio_tab {
            EJECT => {
                if self.switches.live.usb.is_empty() {
                    ui.weak("Съёмных дисков нет");
                }
                for disk in self.switches.live.usb.clone() {
                    if ui.button(format!("Извлечь {}", disk.root)).clicked() {
                        match disk.eject(self.hwnd) {
                            Ok(()) => {
                                self.dismiss();
                                self.switches.next = 0;
                                self.alert("Дождитесь ответа Windows");
                            }
                            Err(e) => self.err = format!("Накопитель не извлечён. {e}"),
                        }
                        return;
                    }
                }
                false
            }
            ETHERNET => {
                if self.switches.live.ethernet.is_empty() {
                    ui.weak("Нет проводного соединения");
                }
                for (name, online) in &self.switches.live.ethernet {
                    ui.label(format!(
                        "{}  •  {}",
                        name,
                        if *online {
                            "Есть интернет"
                        } else {
                            "Локальная сеть"
                        }
                    ));
                }
                false
            }
            FLIGHT | QUIET | SAVER => {
                if self.radio_tab == SAVER {
                    ui.weak(if self.saver {
                        "Экономия активна"
                    } else {
                        "Обычный режим"
                    });
                }
                if ui
                    .button(format!("Переключить • {}", LABELS[self.radio_tab]))
                    .clicked()
                {
                    self.control(match self.radio_tab {
                        FLIGHT => Control::Flight,
                        QUIET => Control::Quiet,
                        _ => Control::Saver,
                    });
                    return;
                }
                ui.weak("Если кнопка недоступна, откроется страница Windows.");
                false
            }
            _ => true,
        };
        if show {
            for (radio, title, on) in &self.radios.controls {
                let mut active = *on;
                if ui.checkbox(&mut active, title).changed() {
                    action = Some(Action::Change(radio.clone(), active));
                }
            }
            for (name, on, level) in &self.radios.devices {
                ui.horizontal(|u| {
                    u.colored_label(
                        if *on {
                            GREEN
                        } else {
                            u.visuals().weak_text_color()
                        },
                        "●",
                    );
                    u.label(name);
                    if let Some(n) = level {
                        u.strong(format!("{n}%"));
                    }
                    u.weak(if *on {
                        "Подключено"
                    } else {
                        "Сопряжено"
                    });
                });
            }
            if let Some(mut on) = self.radios.hotspot
                && ui.checkbox(&mut on, "Мобильная точка доступа").changed()
            {
                action = Some(Action::Hotspot(on));
            }
            if self.radio_tab == 0 && !self.radios.profiles.is_empty() {
                ui.label("Сохранённые сети поблизости");
                for profile in &self.radios.profiles {
                    ui.horizontal(|u| {
                        u.label(format!("{}   {} %", profile.name, profile.quality));
                        if u.button(if profile.connected {
                            "Отключиться"
                        } else {
                            "Подключиться"
                        })
                        .clicked()
                        {
                            action = Some(Action::Join(profile.clone()));
                        }
                    });
                }
            }
            if self.radios.controls.is_empty() && self.radios.hotspot.is_none() {
                ui.weak("Windows не предоставила доступный адаптер.");
            }
            if self.radio_tab == WIFI {
                ui.weak(if self.switches.live.internet {
                    "Есть доступ в интернет"
                } else {
                    "Доступ в интернет по Wi-Fi не подтверждён"
                });
                if ui.button("Все доступные сети…").clicked() {
                    shell::open("ms-availablenetworks:");
                }
            }
        }
        ui.horizontal(|u| {
            if u.button("Обновить").clicked() {
                self.switches.next = 0;
                action = Some(Action::Read);
            }
            if u.button("Открыть настройки Windows").clicked() {
                shell::open(radio::SETTINGS[self.radio_tab]);
            }
        });
        ui.collapsing("Кнопки на панели", |u| {
            self.switch_settings(u)
        });
        if let Some(a) = action {
            self.updating = Some(radio::start(self.radio_tab, a));
        }
    }
}
