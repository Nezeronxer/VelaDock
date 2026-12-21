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
        self.programs = files::installed();
    }
    pub(super) fn execute(&mut self, action: Action) {
        self.err.clear();
        self.dismiss();
        match action {
            Action::Volume(n) => {
                if let Err(e) = metrics::volume(f32::from(n) / 100.) {
                    self.alert(&e.to_string());
                }
            }
            Action::Resize(grow) => {
                self.cfg.style.height = 0;
                self.cfg.size = if grow {
                    (self.cfg.size + 1).min(2)
                } else {
                    self.cfg.size.saturating_sub(1)
                }
            }
            Action::Top(top) if !self.cfg.style.locked => self.cfg.top = top,
            Action::Top(_) => self.alert("Панель закреплена"),
            Action::Page(page) => self.go(page),
            Action::Theme(theme) => {
                self.cfg.style.clear = 0;
                self.cfg.theme = theme;
            }
            Action::Focus => {
                if !self.pomo.running() {
                    self.toggle("Pomodoro");
                }
                self.go("Pomodoro");
            }
            Action::Clipboard => shell::shortcut(&[VK_LWIN, VK_V]),
            Action::Media => shell::shortcut(&[VK_MEDIA_PLAY_PAUSE]),
            Action::Settings(uri) => {
                shell::open(uri);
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
            self.err = "Сначала завершите запись диктофона.".into();
            return;
        }
        self.smart.listening = Some(voice::Listening::start(hold));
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
                self.click_app((id - voice::APPS) as usize, false)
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
                    if let Some(a) = search::parse(&q) {
                        self.execute(a);
                    } else {
                        self.err = format!("Неизвестная команда «{q}».");
                    }
                }
                Ok(Err(e)) => {
                    self.err = e;
                    self.smart.listening = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.err = "Нет ответа от службы речи Windows.".into();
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
                u.strong("Слушаю…");
            }
            if u.button(if active {
                "Отменить"
            } else {
                "Сказать команду"
            })
            .clicked()
            {
                self.talk(false);
            }
            if u.link("Параметры речи").clicked() {
                shell::open("ms-settings:speech");
            }
        });
        ui.switch(&mut self.cfg.talk_key, "Слушать при удержании Alt+Space");
        ui.weak("Используется установленный язык речи Windows. Назовите команду или громкость с шагом 5.");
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
                .hint_text("Что найти, посчитать или сделать?")
                .char_limit(2000),
        );
        if std::mem::take(&mut self.smart.focus) {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let q = self.smart.query.trim().to_string();
        let needle = q.to_lowercase();
        let mut action = search::parse(&q);
        let mut target = None;
        if let Some(n) = search::calculate(&q) {
            ui.horizontal(|u| {
                u.heading(format!("= {n}"));
                if u.button("Копировать").clicked() {
                    u.ctx().copy_text(n.to_string());
                }
            });
        } else if let Some(a) = action.take() {
            if enter || ui.button(format!("Выполнить   {q}")).clicked() {
                self.execute(a);
                return;
            }
        } else if shell::local_path(&q) && Path::new(&q).is_dir() {
            if enter || ui.button(format!("Открыть   {q}")).clicked() {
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
            if u.button("Буфер обмена").clicked() {
                action = Some(Action::Clipboard);
            }
            if u.button("Параметры Windows").clicked() {
                action = Some(Action::Settings("ms-settings:"));
            }
            if !q.is_empty() {
                if u.button("Файлы").clicked() {
                    let term: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
                    target = Some(format!("search-ms:query={term}"));
                }
                if u.button("В интернете").clicked() {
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
                    self.err = "Запрос прерван".into();
                }
            }
        }
        if !self.smart.answer.is_empty() {
            ui.label(&self.smart.answer);
        }
        ui.collapsing("Спросить ИИ", |u| {
            u.weak(
                "Кнопка отправит текст запроса в OpenRouter и выбранной им модели openrouter/free.",
            );
            if u.add_enabled(
                !q.is_empty() && self.smart.pending.is_none(),
                Button::new("Отправить запрос"),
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
                        .hint_text("Ключ OpenRouter"),
                );
                let save = u
                    .add_enabled(!self.token.trim().is_empty(), Button::new("Сохранить"))
                    .clicked();
                let clear = u.button("Удалить ключ").clicked();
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
                self.err = "Не удалось открыть выбранный объект.".into();
            }
        }
    }
}
