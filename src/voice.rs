use std::{
    cell::Cell,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use veladock::search::PHRASES;
use windows::{
    Media::SpeechRecognition::*,
    Win32::{
        System::WinRT::*,
        UI::{
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::{MSG, WM_HOTKEY},
        },
    },
    core::HSTRING,
};
use windows_collections::IIterable;
use windows_future::AsyncStatus;

pub const TALK: i32 = 0x5601;
pub const TODO: i32 = 0x5602;
pub const APPS: i32 = 0x5610;
pub const LAST_APP: i32 = APPS + 10;
thread_local! { static PRESSED:Cell<i32> = const {Cell::new(0)}; }

// Observe just our own registered shortcuts in winit's existing Windows message loop.
pub fn hotkey(msg: &MSG) -> bool {
    let id = msg.wParam.0 as i32;
    if msg.message == WM_HOTKEY
        && msg.hwnd.is_invalid()
        && matches!(id, TALK | TODO | APPS..=LAST_APP)
    {
        PRESSED.set(id);
        true
    } else {
        false
    }
}

#[derive(Default)]
pub struct Keys {
    registered: [bool; 2],
    mode: usize,
    apps: [bool; 11],
}
impl Keys {
    fn register_apps(&mut self, mode: usize) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        for (i, key) in b"T1234567890".iter().enumerate() {
            let id = APPS + i as i32;
            unsafe {
                if self.apps[i] {
                    let _ = UnregisterHotKey(None, id);
                }
                let modifier = if mode == 1 {
                    MOD_WIN
                } else {
                    MOD_CONTROL | MOD_ALT
                };
                self.apps[i] = mode != 0
                    && RegisterHotKey(None, id, modifier | MOD_NOREPEAT, u32::from(*key)).is_ok();
            }
        }
    }
    pub fn unavailable(&self) -> String {
        "T1234567890"
            .chars()
            .enumerate()
            .filter(|(i, _)| self.mode != 0 && !self.apps[*i])
            .map(|(_, c)| c.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn update(&mut self, settings: &mut veladock::Settings, err: &mut String) -> i32 {
        for (i, (id, enabled, key, caption)) in [
            (TALK, &mut settings.talk_key, VK_SPACE, "Alt+Space"),
            (TODO, &mut settings.todo_key, VK_T, "Alt+T"),
        ]
        .into_iter()
        .enumerate()
        {
            if self.registered[i] == *enabled {
                continue;
            }
            unsafe {
                if *enabled {
                    if RegisterHotKey(None, id, MOD_ALT | MOD_NOREPEAT, key.0.into()).is_err() {
                        *enabled = false;
                        *err = format!(
                            "Не удалось назначить {caption}. Сочетание уже занято или недоступно."
                        );
                    }
                } else {
                    let _ = UnregisterHotKey(None, id);
                }
            }
            self.registered[i] = *enabled;
        }
        self.register_apps(settings.apps.keys);
        PRESSED.replace(0)
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        self.register_apps(0);
        for (i, id) in [TALK, TODO].into_iter().enumerate() {
            if self.registered[i] {
                unsafe {
                    let _ = UnregisterHotKey(None, id);
                }
            }
        }
    }
}

pub struct Listening {
    pub result: Receiver<Result<String, String>>,
    finish: Sender<()>,
    hold: bool,
}
impl Listening {
    pub fn start(hold: bool) -> Self {
        let (send, result) = mpsc::channel();
        let (finish, rx) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let heard = match RoInitialize(RO_INIT_MULTITHREADED) {
                Ok(()) => {
                    let heard = recognize(rx).map_err(|e| e.to_string());
                    RoUninitialize();
                    heard
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = send.send(heard);
        });
        Self {
            result,
            finish,
            hold,
        }
    }
    pub fn check_release(&mut self) {
        if self.hold
            && unsafe {
                GetAsyncKeyState(VK_SPACE.0.into()) >= 0 || GetAsyncKeyState(VK_MENU.0.into()) >= 0
            }
        {
            self.hold = false;
            let _ = self.finish.send(());
        }
    }
}

fn recognize(stop: Receiver<()>) -> Result<String, Box<dyn std::error::Error>> {
    let recognizer = SpeechRecognizer::new()?;
    let lang = recognizer.CurrentLanguage()?.LanguageTag()?.to_string();
    let russian = lang.starts_with("ru");
    if !russian && !lang.starts_with("en") {
        return Err(
            format!("Выберите русский или английский пакет речи Windows. Сейчас {lang}.").into(),
        );
    }
    let mut words: Vec<HSTRING> = PHRASES
        .iter()
        .map(|(en, ru, _)| HSTRING::from(if russian { *ru } else { *en }))
        .collect();
    for n in (0..=100).step_by(5) {
        words.push(HSTRING::from(format!(
            "{} {n}",
            if russian {
                "громкость"
            } else {
                "volume"
            }
        )));
    }
    let commands = IIterable::<HSTRING>::from(words);
    let grammar = SpeechRecognitionListConstraint::Create(&commands)?;
    recognizer.Constraints()?.Append(&grammar)?;
    if recognizer.CompileConstraintsAsync()?.join()?.Status()?
        != SpeechRecognitionResultStatus::Success
    {
        return Err("Не удалось загрузить словарь команд Windows.".into());
    }
    if !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Err("Удерживайте Alt+Space во время команды.".into());
    }
    let task = recognizer.RecognizeAsync()?;
    let t = Instant::now();
    while task.Status()? == AsyncStatus::Started {
        match stop.recv_timeout(Duration::from_millis(50)) {
            Err(mpsc::RecvTimeoutError::Timeout) if t.elapsed().as_secs() < 15 => {}
            Ok(()) => {
                let _ = recognizer.StopRecognitionAsync();
            }
            _ => {
                let _ = task.Cancel();
                return Err("Прослушивание остановлено.".into());
            }
        }
    }
    let result = task.join()?;
    let _ = recognizer.Close();
    if result.Status()? != SpeechRecognitionResultStatus::Success
        || !matches!(
            result.Confidence()?,
            SpeechRecognitionConfidence::High | SpeechRecognitionConfidence::Medium
        )
    {
        return Err("Команда не распознана. Повторите ещё раз.".into());
    }
    Ok(result.Text()?.to_string())
}
