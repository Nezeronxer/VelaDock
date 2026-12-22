use super::*;
use veladock::quick::*;

#[derive(Default)]
pub(super) struct Switches {
    pub(super) live: radio::Summary,
    pending: Option<Receiver<radio::Summary>>,
    pub(super) awake: bool,
    by_command: bool,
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
        if self.switches.awake
            && !self.switches.by_command
            && (!self.cfg.switches[AWAKE]
                || !self.cfg.layout.iter().any(|id| id == "Quick Toggles"))
            && shell::keep_awake(false).is_ok()
        {
            self.switches.awake = false;
            changed = true;
        }
        if let Some(job) = &self.updating {
            let result = match job.try_recv() {
                Err(TryRecvError::Empty) => return false,
                Err(_) => Err(tr("Нет ответа от Windows").into()),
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
            self.switches.pending = Some(radio::inspect(self.cfg.switches));
        }
        changed
    }
    pub(super) fn switch_click(&mut self, portion: f32) {
        let (tab, details) = hit(&self.buttons(), portion).unwrap_or((WIFI, true));
        self.switch_action(tab, details);
    }
    pub(super) fn awake(&mut self, enable: bool, by_command: bool) {
        if shell::keep_awake(enable).is_ok() {
            self.switches.awake = enable;
            self.switches.by_command = enable && by_command;
            if by_command {
                self.alert(if enable {
                    tr("Режим сна приостановлен")
                } else {
                    tr("Обычный режим сна")
                });
            }
        } else {
            self.alert(tr("Режим сна не изменён"));
        }
    }
    fn switch_action(&mut self, tab: usize, details: bool) {
        if self.updating.is_some() {
            return;
        }
        if !details {
            let action = match tab {
                WIFI | BLUETOOTH => match self.switches.live.wireless[tab].as_slice() {
                    [(r, on)] => Some(radio::Action::Change(Some(r.clone()), !*on)),
                    _ => None,
                },
                HOTSPOT => self
                    .switches
                    .live
                    .hotspot
                    .map(|on| radio::Action::Hotspot(!on)),
                FLIGHT => return self.control(Control::Flight(None)),
                SAVER => return self.control(Control::Saver(None)),
                QUIET => return self.control(Control::Quiet(None)),
                DESKTOP => Some(radio::Action::Desktop(None)),
                DISPLAY => return self.go("display_mode"),
                MIC => {
                    match metrics::mute(true) {
                        Ok(()) => self.m.mic_muted = self.m.mic_muted.map(|m| !m),
                        Err(_) => return self.go("Microphone"),
                    }
                    return;
                }
                AWAKE => return self.awake(!self.switches.awake, false),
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
                if u.switch(enabled, tr(label)).changed() {
                    self.switches.next = 0;
                }
            }
        });
        u.weak(tr("Wi-Fi, Ethernet и извлечение показаны при наличии устройства. Значок переключает, стрелка открывает список."));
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
                if u.selectable_value(&mut self.radio_tab, i, tr(label))
                    .changed()
                {
                    self.radios = Default::default();
                    self.switches.next = 0;
                    action = Some(Action::Read);
                }
            }
        });
        let show = match self.radio_tab {
            EJECT => {
                if self.switches.live.usb.is_empty() {
                    ui.weak(tr("Съёмных дисков нет"));
                }
                for disk in self.switches.live.usb.clone() {
                    if ui
                        .button(veladock::local_format!("Извлечь {}", "Eject {}", disk.root))
                        .clicked()
                    {
                        match disk.eject(self.hwnd) {
                            Ok(()) => {
                                self.dismiss();
                                self.switches.next = 0;
                                self.alert(tr("Дождитесь ответа Windows"));
                            }
                            Err(e) => {
                                self.err = veladock::local_format!(
                                    "Накопитель не извлечён. {e}",
                                    "Could not eject drive. {e}"
                                )
                            }
                        }
                        return;
                    }
                }
                false
            }
            ETHERNET => {
                if self.switches.live.ethernet.is_empty() {
                    ui.weak(tr("Нет проводного соединения"));
                }
                for (name, online) in &self.switches.live.ethernet {
                    ui.label(format!(
                        "{}  •  {}",
                        name,
                        if *online {
                            tr("Есть интернет")
                        } else {
                            tr("Локальная сеть")
                        }
                    ));
                }
                false
            }
            CAMERA => {
                ui.weak(tr("Разрешение для приложений этой учётной записи. Камера остаётся подключённой. Windows Hello и некоторые программы могут работать независимо."));
                if let Some(allowed) = self.switches.live.camera {
                    if ui
                        .button(if allowed {
                            tr("Запретить приложениям доступ к камере")
                        } else {
                            tr("Разрешить приложениям доступ к камере")
                        })
                        .clicked()
                    {
                        self.switches.next = 0;
                        self.control(Control::Camera(!allowed));
                        return;
                    }
                } else {
                    ui.label(tr("Проверьте разрешение в параметрах Windows."));
                }
                false
            }
            MIC | DESKTOP | AWAKE | DISPLAY => {
                let label = match self.radio_tab {
                    MIC if self.m.mic_muted == Some(true) => tr("Включить микрофон"),
                    MIC => tr("Отключить микрофон"),
                    DESKTOP if self.switches.live.icons == Some(false) => {
                        tr("Показать значки рабочего стола")
                    }
                    DESKTOP => tr("Скрыть значки рабочего стола"),
                    AWAKE if self.switches.awake => tr("Вернуть обычный режим сна"),
                    AWAKE => tr("Оставить компьютер и экран включёнными"),
                    _ => tr("Выбрать режим экрана…"),
                };
                if ui
                    .add_enabled(
                        self.radio_tab != AWAKE || self.cfg.switches[AWAKE],
                        Button::new(label),
                    )
                    .clicked()
                {
                    self.switch_action(self.radio_tab, false);
                    return;
                }
                if self.radio_tab == AWAKE {
                    ui.weak(tr("Режим работает, пока кнопка есть на панели и VelaDock запущен. Ручное выключение и блокировка остаются доступны."));
                }
                false
            }
            FLIGHT | QUIET | SAVER => {
                if self.radio_tab == SAVER {
                    ui.weak(if self.saver {
                        tr("Экономия активна")
                    } else {
                        tr("Обычный режим")
                    });
                }
                if ui
                    .button(veladock::local_format!(
                        "Переключить • {}",
                        "Toggle • {}",
                        tr(LABELS[self.radio_tab])
                    ))
                    .clicked()
                {
                    self.switch_action(self.radio_tab, false);
                    return;
                }
                ui.weak(tr("Если кнопка недоступна, откроется страница Windows."));
                false
            }
            _ => true,
        };
        if show {
            for (radio, title, on) in &self.radios.controls {
                let mut active = *on;
                if ui.switch(&mut active, title).changed() {
                    action = Some(Action::Change(Some(radio.clone()), active));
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
                        tr("Подключено")
                    } else {
                        tr("Сопряжено")
                    });
                });
            }
            if let Some(mut on) = self.radios.hotspot
                && ui.switch(&mut on, tr("Мобильная точка доступа")).changed()
            {
                action = Some(Action::Hotspot(on));
            }
            if self.radio_tab == 0 && !self.radios.profiles.is_empty() {
                ui.label(tr("Сохранённые сети поблизости"));
                for profile in &self.radios.profiles {
                    ui.horizontal(|u| {
                        u.label(format!("{}   {} %", profile.name, profile.quality));
                        if u.button(if profile.connected {
                            tr("Отключиться")
                        } else {
                            tr("Подключиться")
                        })
                        .clicked()
                        {
                            action = Some(Action::Join(profile.clone()));
                        }
                    });
                }
            }
            if self.radios.controls.is_empty() && self.radios.hotspot.is_none() {
                ui.weak(tr("Windows не предоставила доступный адаптер."));
            }
            if self.radio_tab == WIFI {
                ui.weak(if self.switches.live.internet {
                    tr("Есть доступ в интернет")
                } else {
                    tr("Доступ в интернет по Wi-Fi не подтверждён")
                });
                if ui.button(tr("Управление известными сетями…")).clicked()
                {
                    shell::open("ms-settings:network-wifisettings");
                }
                if ui.button(tr("Все доступные сети…")).clicked() {
                    shell::open("ms-availablenetworks:");
                }
            }
        }
        ui.horizontal(|u| {
            if u.button(tr("Обновить")).clicked() {
                self.switches.next = 0;
                action = Some(Action::Read);
            }
            if u.button(tr("Открыть настройки Windows")).clicked() {
                shell::open(radio::SETTINGS[self.radio_tab]);
            }
        });
        ui.collapsing(tr("Кнопки на панели"), |u| {
            self.switch_settings(u)
        });
        if let Some(a) = action {
            self.updating = Some(radio::start(self.radio_tab, a));
        }
    }
}
