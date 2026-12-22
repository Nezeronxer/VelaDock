use std::{
    cell::Cell,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use veladock::i18n::tr;
use veladock::{layout::Profile, search};
use windows::{
    Media::SpeechRecognition::*,
    Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::WinRT::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::HSTRING,
};
use windows_collections::IIterable;
use windows_future::AsyncStatus;

pub const TALK: i32 = 0x5601;
pub const TODO: i32 = 0x5602;
pub const APPS: i32 = 0x5610;
pub const LAST_APP: i32 = APPS + 10;
thread_local! {
    static PRESSED:Cell<i32> = const {Cell::new(0)};
    static WIN_SLOT:Cell<i32> = const {Cell::new(0)};
    static RELEASED:Cell<bool>=const {Cell::new(false)};
}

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

const APP_KEYS: &[u8; 11] = b"T1234567890";
thread_local! { static HELD: Cell<u16> = const {Cell::new(0)}; }

// Explorer reserves these combinations. This filter runs only in the opt-in Win mode.
unsafe extern "system" fn app_shortcut(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let vk = (*(data.0 as *const KBDLLHOOKSTRUCT)).vkCode;
            if (vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0))
                && matches!(msg.0 as u32, WM_KEYUP | WM_SYSKEYUP)
                && WIN_SLOT.get() != 0
            {
                RELEASED.set(true);
            }
            if let Some(slot) = APP_KEYS.iter().position(|&k| u32::from(k) == vk) {
                let bit = 1u16 << slot;
                let held = HELD.get();
                let down = |key: VIRTUAL_KEY| GetAsyncKeyState(key.0.into()) < 0;
                if held & bit != 0 {
                    if matches!(msg.0 as u32, WM_KEYUP | WM_SYSKEYUP) {
                        HELD.set(held & !bit);
                    }
                    return LRESULT(1);
                }
                if msg.0 as u32 == WM_KEYDOWN
                    && (down(VK_LWIN) || down(VK_RWIN))
                    && ![VK_SHIFT, VK_CONTROL, VK_MENU].into_iter().any(down)
                {
                    HELD.set(held | bit);
                    // Stop Explorer from treating release as a bare Win press.
                    WIN_SLOT.set(APPS + slot as i32);
                    crate::shell::shortcut(&[VK_CONTROL]);
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, msg, data)
    }
}

#[derive(Default)]
pub struct Keys {
    registered: [bool; 2],
    mode: usize,
    apps: [bool; 11],
    win: Option<HHOOK>,
    pending: Option<(i32, Instant)>,
}
impl Keys {
    fn register_apps(&mut self, mode: usize) {
        if self.mode == mode {
            return;
        }
        if let Some(h) = self.win.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(h);
                if let Some((id, _)) = self.pending.take() {
                    let _ = UnregisterHotKey(None, id);
                }
                WIN_SLOT.set(0);
                RELEASED.set(false);
            }
            HELD.set(0);
        }
        self.mode = mode;
        for (i, key) in APP_KEYS.iter().enumerate() {
            let id = APPS + i as i32;
            unsafe {
                if self.apps[i] {
                    let _ = UnregisterHotKey(None, id);
                }
                self.apps[i] = mode == 2
                    && RegisterHotKey(
                        None,
                        id,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        u32::from(*key),
                    )
                    .is_ok();
            }
        }
        if mode == 1 {
            unsafe {
                if RegisterHotKey(None, APPS, MOD_NOREPEAT, VK_F24.0.into()).is_ok() {
                    let _ = UnregisterHotKey(None, APPS);
                    self.win = SetWindowsHookExW(WH_KEYBOARD_LL, Some(app_shortcut), None, 0).ok();
                }
            }
        }
    }
    pub fn unavailable(&self) -> String {
        "T1234567890"
            .chars()
            .enumerate()
            .filter(|(i, _)| self.mode != 0 && self.win.is_none() && !self.apps[*i])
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
                        *err = veladock::local_format!(
                            "Не удалось назначить {caption}. Сочетание уже занято или недоступно.",
                            "Could not assign {caption}. Shortcut busy or unavailable."
                        );
                    }
                } else {
                    let _ = UnregisterHotKey(None, id);
                }
            }
            self.registered[i] = *enabled;
        }
        self.register_apps(settings.apps.keys);
        let key = PRESSED.replace(0);
        if let Some((action, at)) = self.pending
            && (key == action || at.elapsed() >= Duration::from_secs(1))
        {
            unsafe {
                let _ = UnregisterHotKey(None, action);
            }
            self.pending = None;
        }
        if self.pending.is_none() && key == 0 && RELEASED.replace(false) && WIN_SLOT.get() != 0 {
            let action = WIN_SLOT.replace(0);
            if crate::shell::pid(crate::shell::foreground()) == std::process::id() {
                return action;
            }
            // Request foreground activation via WM_HOTKEY only for this command.
            if unsafe { RegisterHotKey(None, action, MOD_NOREPEAT, VK_F24.0.into()) }.is_ok() {
                self.pending = Some((action, Instant::now()));
                crate::shell::shortcut(&[VK_F24]);
            } else {
                self.register_apps(0);
                settings.apps.keys = 0;
                *err = tr("Горячие клавиши Win отключены. F24 занята.").into();
            }
        }
        key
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
    pub fn start(hold: bool, programs: Vec<String>, profiles: Vec<Profile>) -> Self {
        let (send, result) = mpsc::channel();
        let (finish, rx) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let heard = match RoInitialize(RO_INIT_MULTITHREADED) {
                Ok(()) => {
                    let heard = recognize(rx, &programs, &profiles).map_err(|e| e.to_string());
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

fn recognize(
    stop: Receiver<()>,
    programs: &[String],
    profiles: &[Profile],
) -> Result<String, Box<dyn std::error::Error>> {
    let recognizer = SpeechRecognizer::new()?;
    let lang = recognizer.CurrentLanguage()?.LanguageTag()?.to_string();
    let russian = lang.starts_with("ru");
    if !russian && !lang.starts_with("en") {
        return Err(veladock::local_format!(
            "Выберите русский или английский пакет речи Windows. Сейчас {lang}.",
            "Select a Russian or English Windows speech pack. Current language is {lang}."
        )
        .into());
    }
    let words: Vec<_> = search::grammar(russian, programs, profiles)
        .into_iter()
        .map(HSTRING::from)
        .collect();
    let commands = IIterable::<HSTRING>::from(words);
    let grammar = SpeechRecognitionListConstraint::Create(&commands)?;
    recognizer.Constraints()?.Append(&grammar)?;
    if recognizer.CompileConstraintsAsync()?.join()?.Status()?
        != SpeechRecognitionResultStatus::Success
    {
        return Err(tr("Не удалось загрузить словарь команд Windows.").into());
    }
    if !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Err(tr("Удерживайте Alt+Space во время команды.").into());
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
                return Err(tr("Прослушивание остановлено.").into());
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
        return Err(tr("Команда не распознана. Повторите ещё раз.").into());
    }
    Ok(result.Text()?.to_string())
}
