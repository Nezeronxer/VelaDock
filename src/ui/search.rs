use super::*;
use crate::voice;
use veladock::search::{self, Action};

#[derive(Default)]
pub(super) struct Search {
    pub query: String,
    answer: String,
    pending: Option<Receiver<Result<String, String>>>,
    focus: bool,
    pub listening: Option<voice::Listening>,
    pub keys: voice::Keys,
}

impl Dock {
    pub(super) fn start_search(&mut self) {
        self.smart.focus = true;
        self.shortcuts.scan();
    }
    fn command_switch(&mut self, key: search::Switch, on: bool) -> Result<(), String> {
        use search::Switch::*;
        use veladock::quick;
        match key {
            Zoom => {
                self.cfg.apps.zoom = if on {
                    if self.cfg.apps.zoom == 0 {
                        75
                    } else {
                        self.cfg.apps.zoom
                    }
                } else {
                    0
                }
            }
            AutoHide => self.cfg.autohide = on,
            DesktopBar => self.cfg.style.desktop = on,
            Locked => self.cfg.style.locked = on,
            Full => self.cfg.style.full_width = on,
            Previews => self.cfg.style.previews = on,
            Group => {
                self.cfg.apps.grouped = on;
                self.regroup();
            }
            Cards => self.cfg.apps.cards = on,
            Alerts => self.cfg.default_alert = on,
            Clock24 => self.cfg.use12 = !on,
            Names => self.cfg.style.names = on,
            Badges => self.cfg.style.badges = on,
            ProfileSwitcher => self.cfg.style.switcher = on,
            Recordings => self.cfg.style.recordings = on,
            Startup => shell::autorun(on).map_err(|e| e.to_string())?,
            Awake => self.awake(on, true),
            Night => {
                if on || self.night.is_some() {
                    self.set_display_mode(if on { 2 } else { 1 })?;
                }
            }
            StartButton => self.cfg.style.start = on,
            Clean => self.cfg.style.clean = on,
            Quiet => self.control(Control::Quiet(Some(on))),
            Flight => self.control(Control::Flight(Some(on))),
            Saver => self.control(Control::Saver(Some(on))),
            Wifi | Bluetooth | Hotspot | Icons => {
                if self.updating.is_some() {
                    return Err(tr("Дождитесь ответа Windows").into());
                }
                let (tab, action) = match key {
                    Wifi => (quick::WIFI, radio::Action::Change(None, on)),
                    Bluetooth => (quick::BLUETOOTH, radio::Action::Change(None, on)),
                    Hotspot => (quick::HOTSPOT, radio::Action::Hotspot(on)),
                    _ => (quick::DESKTOP, radio::Action::Desktop(Some(on))),
                };
                self.radio_tab = tab;
                self.updating = Some(radio::start(tab, action));
            }
        }
        Ok(())
    }

    fn command_brightness(&mut self, value: Option<u8>, step: i8) {
        self.go("Brightness");
        self.brightness.tick(self.hwnd, self.now);
        if let Some(n) = value {
            self.brightness.set(f32::from(n) / 100.);
        } else {
            self.brightness.adjust(step);
        }
    }

    pub(super) fn execute(&mut self, action: Action) {
        use search::Level;
        self.err.clear();
        self.dismiss();
        match action {
            Action::Volume(n) => {
                if let Err(e) = metrics::volume(f32::from(n) / 100.) {
                    self.alert(&e.to_string());
                }
            }
            Action::VolumeStep(n) => {
                if let Err(e) = metrics::step_volume(n) {
                    self.alert(&e.to_string());
                }
            }
            Action::Mute { mic, mute } => match metrics::set_mute(mic, mute) {
                Ok(()) if mic => self.m.mic_muted = Some(mute),
                Ok(()) => self.m.muted = mute,
                Err(e) => self.alert(&e.to_string()),
            },
            Action::Brightness(n) => self.command_brightness(Some(n), 0),
            Action::BrightnessStep(n) => self.command_brightness(None, n),
            Action::Resize(grow) => {
                self.cfg.style.height = 0;
                self.cfg.size = if grow {
                    (self.cfg.size + 1).min(2)
                } else {
                    self.cfg.size.saturating_sub(1)
                }
            }
            Action::Top(top) if !self.cfg.style.locked => self.cfg.top = top,
            Action::Top(_) => self.alert(tr("Панель закреплена")),
            Action::Page(page) => {
                if page == "Recycle Bin" {
                    self.bin = shell::trash();
                }
                self.go(page);
            }
            Action::Window(cmd) => {
                if let Err(e) = shell::window_command(self.hwnd, self.last, cmd) {
                    self.alert(&e.to_string());
                }
            }
            Action::Session(cmd) => {
                if !shell::confirm(self.hwnd, tr(cmd.prompt())) {
                    return;
                }
                self.save();
                if !self.err.is_empty() {
                    shell::show_error(&self.err);
                    return;
                }
                use search::SessionCommand::*;
                let exit = matches!(cmd, PowerOff | Restart | SignOut);
                if exit && let Err(e) = self.taskbar.apply(0) {
                    self.alert(&e.to_string());
                    return;
                }
                match shell::session(cmd) {
                    Ok(()) => self.quit = exit,
                    Err(e) => shell::show_error(&e.to_string()),
                }
            }
            Action::Theme(theme) => {
                self.cfg.style.clear = 0;
                self.cfg.theme = theme;
            }
            Action::Display(_) | Action::ChangeMode => {
                let mode = if let Action::Display(mode) = action {
                    mode
                } else {
                    usize::from(shell::light_theme())
                };
                if let Err(e) = self.set_display_mode(mode) {
                    self.alert(&e);
                }
            }
            Action::Toggle(k, on) => {
                if let Err(e) = self.command_switch(k, on) {
                    self.alert(&e);
                }
            }
            Action::Set(k, n) => match k {
                Level::Height => self.cfg.style.height = n,
                Level::Zoom => self.cfg.apps.zoom = n as u8,
                Level::Padding => self.cfg.style.padding = n as u8,
                Level::Spacing => self.cfg.style.spacing = n as u8,
                Level::Radius => self.cfg.style.radius = n as u8,
                Level::Lift => self.cfg.lift = n,
                Level::Opacity => self.cfg.opacity = n as u8,
            },
            Action::Widget(id, add) => {
                if self.cfg.style.locked {
                    self.alert(tr("Панель закреплена"));
                } else if add {
                    if !self.cfg.layout.iter().any(|v| v == id) {
                        self.cfg.insert(id, 0);
                        self.offset = 0.;
                    }
                } else {
                    self.cfg.layout.retain(|s| s != id);
                }
            }
            Action::Profile(i) => {
                self.cfg.switch(i);
                self.offset = 0.;
                self.confirm_remove = false;
            }
            Action::App(i) => {
                if self.programs.get(i).is_none_or(|p| !shell::open(p)) {
                    self.alert(tr("Не удалось открыть приложение"));
                }
            }
            Action::Taskbar(mode) => self.cfg.mode = mode,
            Action::IconSize(n) => self.cfg.apps.icon_size = n,
            Action::Speed(n) => self.cfg.apps.speed = n,
            Action::Indicator(n) => self.cfg.apps.indicator = n,
            Action::Accent(rgb) => self.cfg.style.accent = rgb,
            Action::Run(id, run) => {
                let timer = match id {
                    "Pomodoro" => &self.pomo,
                    "Timer" => &self.timer,
                    _ => &self.watch,
                };
                if timer.running() != run {
                    self.toggle(id);
                }
                self.go(id);
            }
            Action::Timer(seconds) => {
                self.timer.reset();
                self.cfg.timer = seconds;
                self.toggle("Timer");
                self.go("Timer");
            }
            Action::Clipboard => shell::shortcut(&[VK_LWIN, VK_V]),
            Action::Media => shell::shortcut(&[VK_MEDIA_PLAY_PAUSE]),
            Action::Track(next) => shell::shortcut(&[if next {
                VK_MEDIA_NEXT_TRACK
            } else {
                VK_MEDIA_PREV_TRACK
            }]),
            Action::Start => shell::shortcut(&[VK_LWIN]),
            Action::Desktop => shell::shortcut(&[VK_LWIN, VK_D]),
            Action::Notifications => shell::shortcut(&[
                VK_LWIN,
                if shell::windows_build() >= 22000 {
                    VK_N
                } else {
                    VK_A
                },
            ]),
            Action::Shot(i) => {
                use crate::screen::Capture;
                self.capture = [Capture::Screen, Capture::Window, Capture::Area]
                    .get(i)
                    .copied();
            }
            Action::Settings(uri) => {
                if !shell::open(uri) {
                    self.alert(tr("Не удалось открыть"));
                }
            }
        }
        self.save();
    }
    pub(super) fn talk(&mut self, hold: bool) {
        if self.smart.listening.is_some() {
            self.smart.listening = None;
            return;
        }
        self.dismiss();
        self.go("Talk");
        if self.recording.is_some() {
            self.err = tr("Сначала завершите запись диктофона.").into();
            return;
        }
        if self.programs.is_empty() {
            self.programs = files::installed();
        }
        self.smart.listening = Some(voice::Listening::start(
            hold,
            self.programs.clone(),
            self.cfg.profiles.clone(),
        ));
    }
    pub(super) fn listen(&mut self) {
        match self.smart.keys.update(&mut self.cfg, &mut self.err) {
            voice::APPS if self.picker.is_none() => {
                self.dismiss();
                self.launch.window = 0;
                self.launch.selected = 0;
                self.go("switch");
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.hwnd);
                }
            }
            id @ voice::APPS..=voice::LAST_APP if self.picker.is_none() => {
                self.click_app((id - voice::APPS) as usize, false);
                if matches!(self.page.as_str(), "stack" | "group" | "Apps") {
                    unsafe {
                        let _ =
                            windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.hwnd);
                    }
                }
            }
            voice::TALK if self.cfg.talk_key && self.picker.is_none() => self.talk(true),
            voice::TODO if self.cfg.todo_key && self.picker.is_none() => {
                self.go("Todos");
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.hwnd);
                }
            }
            _ => {}
        }
        if self.page != "Talk" {
            self.smart.listening = None;
        } else if let Some(session) = &mut self.smart.listening {
            session.check_release();
            match session.result.try_recv() {
                Ok(Ok(q)) => {
                    self.smart.listening = None;
                    if let Some(a) = search::parse(&q)
                        .or_else(|| search::named(&q, &self.programs, &self.cfg.profiles))
                    {
                        if !a.confirm_speech()
                            || shell::confirm(
                                self.hwnd,
                                &veladock::local_format!(
                                    "Распознано «{q}». Выполнить?",
                                    "Heard “{q}”. Run command?"
                                ),
                            )
                        {
                            self.execute(a);
                        }
                    } else {
                        self.err = veladock::local_format!(
                            "Неизвестная команда «{q}».",
                            "Unknown command “{q}”."
                        );
                    }
                }
                Ok(Err(e)) => {
                    self.err = e;
                    self.smart.listening = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.err = tr("Нет ответа от службы речи Windows.").into();
                    self.smart.listening = None;
                }
                _ => {}
            }
        }
    }
    pub(super) fn speech(&mut self, ui: &mut Ui) {
        let active = self.smart.listening.is_some();
        ui.horizontal(|u| {
            if active {
                u.spinner();
                u.strong(tr("Слушаю…"));
            }
            if u.button(if active {
                tr("Отменить")
            } else {
                tr("Сказать команду")
            })
            .clicked()
            {
                self.talk(false);
            }
            if u.link(tr("Параметры речи")).clicked() {
                shell::open("ms-settings:speech");
            }
        });
        ui.switch(
            &mut self.cfg.talk_key,
            tr("Слушать при удержании Alt+Space"),
        );
        ui.weak(tr("Команды на языке речи Windows. Например, «таймер на 5», «яркость 40», «включи автоскрытие», «добавь виджет Таймер» или «открой» и название приложения."));
        for (en, ru, action) in search::PHRASES {
            if ui.link(format!("{ru}   /   {en}")).clicked() {
                self.execute(*action);
            }
        }
    }
    pub(super) fn smart_search(&mut self, ui: &mut Ui) {
        let field = ui.add(
            TextEdit::singleline(&mut self.smart.query)
                .desired_width(f32::INFINITY)
                .hint_text(tr("Что найти, посчитать или сделать?"))
                .char_limit(2000),
        );
        if std::mem::take(&mut self.smart.focus) {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let q = self.smart.query.trim().to_string();
        let needle = q.to_lowercase();
        let mut action =
            search::parse(&q).or_else(|| search::named(&q, &self.programs, &self.cfg.profiles));
        let mut target = None;
        if let Some(n) = search::calculate(&q) {
            ui.horizontal(|u| {
                u.heading(format!("= {n}"));
                if u.button(tr("Копировать")).clicked() {
                    u.ctx().copy_text(n.to_string());
                }
            });
        } else if let Some(a) = action.take() {
            if enter
                || ui
                    .button(veladock::local_format!("Выполнить   {q}", "Run   {q}"))
                    .clicked()
            {
                self.execute(a);
                return;
            }
        } else if let Some(result) = search::lookup(&q) {
            match result {
                Ok(url) => {
                    if enter
                        || ui
                            .button(veladock::local_format!("Искать   {q}", "Search   {q}"))
                            .clicked()
                    {
                        target = Some(url)
                    }
                }
                Err(msg) => {
                    ui.weak(msg);
                }
            }
        } else if shell::local_path(&q) && Path::new(&q).is_dir() {
            if enter
                || ui
                    .button(veladock::local_format!("Открыть   {q}", "Open   {q}"))
                    .clicked()
            {
                target = Some(q.clone());
            }
        } else if !q.is_empty() {
            for (i, path) in self
                .programs
                .iter()
                .filter(|p| stem(p).to_lowercase().contains(&needle))
                .take(5)
                .enumerate()
            {
                if ui.button(format!("▸  {}", stem(path))).clicked() || i == 0 && enter {
                    target = Some(path.clone());
                }
            }
        }
        ui.horizontal_wrapped(|u| {
            if u.button(tr("Буфер обмена")).clicked() {
                action = Some(Action::Clipboard);
            }
            if u.button(tr("Параметры Windows")).clicked() {
                action = Some(Action::Settings("ms-settings:"));
            }
            if !q.is_empty() {
                if u.button(tr("Файлы")).clicked() {
                    let term: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
                    target = Some(format!("search-ms:query={term}"));
                }
                if u.button(tr("В интернете")).clicked() {
                    target = veladock::launcher::search_target(&q, false);
                }
            }
        });
        if let Some(rx) = &self.smart.pending {
            match rx.try_recv() {
                Ok(v) => {
                    self.smart.answer = v.unwrap_or_else(|e| e);
                    self.smart.pending = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                }
                _ => {
                    self.smart.pending = None;
                    self.err = tr("Запрос прерван").into();
                }
            }
        }
        if !self.smart.answer.is_empty() {
            ui.label(&self.smart.answer);
        }
        if q.is_empty() {
            ui.weak(tr(
                "Поиск по названию • «найди файл отчёт» или «включи на ютубе джаз».",
            ));
        }
        ui.collapsing(tr("Спросить ИИ"), |u| {
            u.weak(tr(
                "Кнопка отправит текст запроса в OpenRouter и выбранной им модели openrouter/free.",
            ));
            if u.add_enabled(
                !q.is_empty() && self.smart.pending.is_none(),
                Button::new(tr("Отправить запрос")),
            )
            .clicked()
            {
                self.smart.pending = Some(net::answer(q.clone()));
                self.smart.answer.clear();
            }
            u.horizontal_wrapped(|u| {
                u.add(
                    TextEdit::singleline(&mut self.token)
                        .password(true)
                        .hint_text(tr("Ключ OpenRouter")),
                );
                let save = u
                    .add_enabled(!self.token.trim().is_empty(), Button::new(tr("Сохранить")))
                    .clicked();
                let clear = u.button(tr("Удалить ключ")).clicked();
                if save || clear {
                    if clear {
                        self.token.clear();
                    }
                    if let Err(e) = net::save_key("Smart Search", self.token.trim()) {
                        self.err = e.to_string();
                    }
                    self.token.clear();
                }
            });
        });
        ui.separator();
        for (en, ru, a) in search::PHRASES
            .iter()
            .filter(|(en, ru, _)| ru.contains(&needle) || en.contains(&needle))
            .take(7)
        {
            if ui.link(format!("{ru}   /   {en}")).clicked() {
                action = Some(*a);
            }
        }
        if let Some(a) = action {
            self.execute(a);
        }
        if let Some(t) = target {
            if shell::open(&t) {
                self.dismiss();
            } else {
                self.err = tr("Не удалось открыть выбранный объект.").into();
            }
        }
    }
}
