use crate::{cpu, shell};
use std::{collections::HashMap, mem::size_of, sync::mpsc};
use veladock::{launcher, usage};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW, SystemInformation::*, Threading::*},
        UI::{
            HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Result, w},
};

#[path = "paint.rs"]
mod paint;

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct Prefs {
    top: bool,
    keep: bool,
    hide_stats: bool,
    limits: Option<bool>,
    media: bool,
    no_preview: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Start,
    App(usize),
    Limits,
    Stats,
    Clock,
    Media,
    Menu,
}

struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

struct Dock {
    hwnd: HWND,
    prefs: Prefs,
    bar: shell::Taskbar,
    area: shell::WorkArea,
    apps: Vec<shell::App>,
    pins: Vec<(String, String)>,
    items: Vec<launcher::Item>,
    icons: HashMap<String, Option<Icon>>,
    offset: usize,
    slots: Vec<(Action, i32, i32)>,
    hover: Option<Action>,
    cpu: Option<f32>,
    times: Option<(u64, u64)>,
    ram: u32,
    usage: Option<veladock::feeds::Card>,
    source: bool,
    polls: mpsc::Receiver<Option<veladock::feeds::Card>>,
    canvas: paint::Canvas,
    scale: f32,
    width: i32,
    preview: Option<paint::Preview>,
}

fn poll_limits() -> mpsc::Receiver<Option<veladock::feeds::Card>> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        loop {
            let data = shell::codex_sessions().and_then(|dir| usage::codex_folder(&dir).ok());
            if tx.send(data).is_err() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
    });
    rx
}

fn taskbar_gap(bounds: [i32; 4], top: bool) -> i32 {
    let mut r = RECT::default();
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None)
            && IsWindowVisible(h).as_bool()
            && GetWindowRect(h, &mut r).is_ok()
            && r.right - r.left > r.bottom - r.top
        {
            if top && r.top <= bounds[1] {
                return (r.bottom - bounds[1]).max(0);
            }
            if !top && r.bottom >= bounds[3] {
                return (bounds[3] - r.top).max(0);
            }
        }
    }
    0
}

// Keep at least one launcher reachable even at high display scaling.
fn fit(screen: i32, prefs: &Prefs, detected: bool) -> (bool, bool, bool, usize) {
    let mut room = screen - (44 + 8 + 98 + 8 + 40) - 16;
    let mut reserve = |enabled: bool, width: i32| {
        if enabled && room >= 42 + width {
            room -= width;
            true
        } else {
            false
        }
    };
    let limits = reserve(prefs.limits.unwrap_or(detected), 164);
    let media = reserve(prefs.media, 132);
    let stats = reserve(!prefs.hide_stats, 132);
    (limits, media, stats, (room / 42).max(1) as usize)
}

#[test]
fn narrow_screens_keep_launchers() {
    let prefs = Prefs {
        media: true,
        ..Default::default()
    };
    for screen in 270..=1920 {
        let (limits, media, stats, n) = fit(screen, &prefs, true);
        let width = 198
            + 164 * i32::from(limits)
            + 132 * (i32::from(stats) + i32::from(media))
            + 42 * n as i32;
        assert!(width <= screen && n > 0);
    }
    assert_eq!(fit(800, &prefs, true), (true, true, true, 3));
    assert!(!fit(800, &Prefs::default(), false).0);
}

impl Dock {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }

    fn refresh(&mut self) -> Result<()> {
        let bounds = unsafe {
            [
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
            ]
        };
        self.bar
            .limit_to((unsafe { GetSystemMetrics(SM_CMONITORS) } > 1).then_some(bounds));
        // A stock autohide bar may reopen on top of the dock when the pointer touches the edge.
        self.bar.apply(if self.prefs.keep { 0 } else { 2 })?;
        self.bar.refresh();
        if shell::fullscreen(bounds) {
            self.preview = None;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            return Ok(());
        }
        if let Ok(data) = self.polls.try_recv() {
            self.usage = data;
            self.source |= self.usage.is_some();
            if self.preview.is_some() && self.hover == Some(Action::Limits) {
                self.preview = paint::Preview::show(self, Action::Limits).ok();
            }
        }
        if !self.prefs.hide_stats {
            if let Some(times) = cpu::cpu_times()
                && let Some(last) = self.times.replace(times)
            {
                self.cpu = cpu::cpu_load(times, last);
            }
            let mut m = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as _,
                ..Default::default()
            };
            if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
                self.ram = m.dwMemoryLoad;
            }
        }
        self.apps = shell::windows();
        self.items = launcher::group(
            self.pins.iter().map(|(p, t)| (p.as_str(), t.as_str())),
            self.apps.iter().map(|a| a.path.as_str()),
        );
        self.icons
            .retain(|name, _| self.items.iter().any(|i| i.path == *name));
        self.scale = unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32 / 96.;
        let screen = (bounds[2] as f32 / self.scale) as i32;
        let (limits, media, stats, capacity) = fit(screen, &self.prefs, self.source);
        let count = self.items.len().min(capacity);
        self.offset = self.offset.min(self.items.len() - count);
        let mut slots = Vec::new();
        let mut x = 0;
        let mut add = |a, w, gap| {
            slots.push((a, self.px(x), self.px(x + w)));
            x += w + gap;
        };
        if media {
            add(Action::Media, 124, 8);
        }
        if limits {
            add(Action::Limits, 156, 8);
        }
        add(Action::Start, 44, if count == 0 { 8 } else { 0 });
        for i in self.offset..self.offset + count {
            add(
                Action::App(i),
                42,
                if i + 1 == self.offset + count { 8 } else { 0 },
            );
        }
        if stats {
            add(Action::Stats, 124, 8);
        }
        add(Action::Clock, 98, 8);
        add(Action::Menu, 40, 0);
        let width = self.px(x);
        let h = self.px(42);
        let margin = self.px(8);
        let edge = if self.prefs.top {
            h + 2 * margin
        } else {
            -h - 2 * margin
        };
        let gap = if self.prefs.keep {
            taskbar_gap(bounds, self.prefs.top)
        } else {
            0
        };
        let y = if self.prefs.top {
            margin + gap
        } else {
            bounds[3] - margin - h - gap
        };
        self.area.reserve(self.hwnd, bounds, edge);
        let resized = slots != self.slots || self.canvas.height != h;
        if resized {
            self.preview = None;
            self.canvas.resize(width, h)?;
            self.slots = slots;
            self.width = width;
            self.hover = None;
            self.shape()?;
        }
        let mut current = RECT::default();
        unsafe {
            if resized
                || !IsWindowVisible(self.hwnd).as_bool()
                || GetWindowRect(self.hwnd, &mut current).is_err()
                || current.left != (bounds[2] - width) / 2
                || current.top != y
            {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    (bounds[2] - width) / 2,
                    y,
                    width,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
            }
        }
        self.draw();
        Ok(())
    }

    fn hit(&self, x: i32) -> Option<Action> {
        self.slots
            .iter()
            .find(|(_, l, r)| x >= *l && x < *r)
            .map(|a| a.0)
    }

    fn click(&mut self, action: Action, x: i32) {
        match action {
            Action::Start => shell::shortcut(&[VK_LWIN]),
            Action::App(i) => {
                let item = &self.items[i];
                let front = shell::foreground();
                if item.windows.is_empty() {
                    if !shell::open(&item.path) {
                        shell::show_error("Не удалось открыть приложение");
                    }
                } else {
                    let pos = item
                        .windows
                        .iter()
                        .position(|&n| self.apps[n].handle == front)
                        .map_or(0, |p| (p + 1) % item.windows.len());
                    let app = &self.apps[item.windows[pos]];
                    if shell::exe(app.handle) == app.path {
                        shell::activate(app.handle, front);
                    }
                }
            }
            Action::Media => {
                shell::shortcut(&[if x < self.px(42) {
                    VK_MEDIA_PREV_TRACK
                } else if x < self.px(82) {
                    VK_MEDIA_PLAY_PAUSE
                } else {
                    VK_MEDIA_NEXT_TRACK
                }]);
            }
            Action::Stats => {
                shell::shortcut(&[VK_CONTROL, VK_SHIFT, VK_ESCAPE]);
            }
            Action::Clock => shell::shortcut(&[VK_LWIN, VK_N]),
            Action::Limits => {
                self.preview = paint::Preview::show(self, Action::Limits).ok();
            }
            Action::Menu => self.menu(),
        }
    }

    fn menu(&mut self) {
        self.bar.detect_conflict();
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let pos = shell::cursor();
            let mut r = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut r);
            for (id, label, on) in [
                (1, "Сверху", self.prefs.top),
                (
                    2,
                    if self.bar.conflict {
                        "Оставить другие панели"
                    } else {
                        "Оставить панель Windows"
                    },
                    self.prefs.keep,
                ),
                (3, "Процессор и память", !self.prefs.hide_stats),
                (
                    4,
                    "Лимиты ChatGPT",
                    self.prefs.limits.unwrap_or(self.source),
                ),
                (7, "Управление музыкой", self.prefs.media),
                (8, "Превью окон", !self.prefs.no_preview),
            ] {
                let _ = AppendMenuW(
                    menu,
                    if on { MF_CHECKED } else { MF_STRING },
                    id,
                    &HSTRING::from(label),
                );
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, 5, w!("Параметры Windows"));
            let _ = AppendMenuW(menu, MF_STRING, 6, w!("Выход из VelaDock"));
            let _ = SetForegroundWindow(self.hwnd);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD
                    | TPM_RIGHTBUTTON
                    | TPM_CENTERALIGN
                    | if self.prefs.top {
                        TPM_TOPALIGN
                    } else {
                        TPM_BOTTOMALIGN
                    },
                pos.x,
                if self.prefs.top {
                    r.bottom + self.px(7)
                } else {
                    r.top - self.px(7)
                },
                None,
                self.hwnd,
                None,
            )
            .0;
            let _ = DestroyMenu(menu);
            match id {
                1 => self.prefs.top ^= true,
                2 => {
                    self.prefs.keep ^= true;
                    self.area = Default::default();
                }
                3 => self.prefs.hide_stats ^= true,
                4 => self.prefs.limits = Some(!self.prefs.limits.unwrap_or(self.source)),
                7 => self.prefs.media ^= true,
                8 => self.prefs.no_preview ^= true,
                5 => {
                    shell::open("ms-settings:");
                    return;
                }
                6 => {
                    PostQuitMessage(0);
                    return;
                }
                _ => return,
            }
            if let Err(e) = std::fs::write(
                shell::home().join("compact.json"),
                serde_json::to_vec(&self.prefs).unwrap(),
            ) {
                shell::show_error(&e.to_string());
            }
        }
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CLOSE => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let src = HDC(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as _);
                if !src.is_invalid() {
                    let r = ps.rcPaint;
                    let _ = BitBlt(
                        dc,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        Some(src),
                        r.left,
                        r.top,
                        SRCCOPY,
                    );
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let lock = CreateMutexW(None, false, w!("Local\\VelaDock.Desktop"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(lock);
            shell::show_error("VelaDock уже запущен. Сначала закройте его через меню панели.");
            return Ok(());
        }
        let mut bar = shell::Taskbar::new();
        crate::start_guard(&mut bar)?;
        crate::budget(7_800_000)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        std::fs::create_dir_all(shell::home())?;
        let instance = GetModuleHandleW(None)?;
        let name = w!("VelaDock.Compact");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window),
            hInstance: instance.into(),
            lpszClassName: name,
            hCursor: LoadCursorW(None, IDC_HAND)?,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            name,
            w!("VelaDock"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 245, LWA_ALPHA)?;
        let canvas = paint::Canvas::new()?;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, canvas.dc.0 as _);
        let prefs = std::fs::read(shell::home().join("compact.json"))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        let pins = shell::pinned()
            .into_iter()
            .filter(|p| shell::local_path(p))
            .map(|p| {
                let target = shell::link_target(&p).unwrap_or_else(|| p.clone());
                (p, target)
            })
            .collect();
        let mut dock = Dock {
            hwnd,
            canvas,
            prefs,
            pins,
            bar,
            area: Default::default(),
            apps: vec![],
            items: vec![],
            icons: HashMap::new(),
            offset: 0,
            slots: vec![],
            hover: None,
            cpu: None,
            times: None,
            ram: 0,
            usage: None,
            source: shell::codex_sessions().is_some() || shell::chatgpt_installed(),
            polls: poll_limits(),
            scale: 1.,
            width: 0,
            preview: None,
        };
        dock.bar.watch_session(hwnd)?;
        dock.refresh()?;
        if SetTimer(Some(hwnd), 1, 1000, None) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let mut m = MSG::default();
        loop {
            let result = GetMessageW(&mut m, None, 0, 0).0;
            if result == 0 {
                break;
            }
            if result < 0 {
                return Err(windows::core::Error::from_thread());
            }
            if m.hwnd != hwnd {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
                continue;
            }
            let x = m.lParam.0 as i16 as i32;
            match m.message {
                WM_TIMER if m.wParam.0 == 1 => dock.refresh()?,
                WM_TIMER if m.wParam.0 == 2 => {
                    let _ = KillTimer(Some(hwnd), 2);
                    if !dock.prefs.no_preview
                        && let Some(Action::App(i)) = dock.hover
                    {
                        dock.preview = paint::Preview::show(&dock, Action::App(i)).ok();
                    }
                }
                windows::Win32::UI::Controls::WM_MOUSELEAVE => {
                    dock.preview = None;
                    dock.hover = None;
                    dock.draw();
                }
                WM_MOUSEMOVE => {
                    let next = dock.hit(x);
                    if next != dock.hover {
                        dock.preview = None;
                        dock.hover = next;
                        let mut watch = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            ..Default::default()
                        };
                        let _ = TrackMouseEvent(&mut watch);
                        let _ = KillTimer(Some(hwnd), 2);
                        if matches!(next, Some(Action::App(_))) {
                            SetTimer(Some(hwnd), 2, 350, None);
                        }
                        dock.draw();
                    }
                }
                WM_LBUTTONUP => {
                    if let Some(action) = dock.hit(x) {
                        let dismiss = action == Action::Limits
                            && dock.hover == Some(action)
                            && dock.preview.is_some();
                        dock.preview = None;
                        if !dismiss {
                            dock.click(action, x);
                        }
                        dock.refresh()?;
                    }
                }
                WM_RBUTTONUP => {
                    dock.preview = None;
                    dock.menu();
                    dock.refresh()?;
                }
                WM_MOUSEWHEEL => {
                    let delta = (m.wParam.0 >> 16) as i16;
                    dock.preview = None;
                    if dock.hit(x - (GetSystemMetrics(SM_CXSCREEN) - dock.width) / 2)
                        == Some(Action::Media)
                    {
                        shell::shortcut(&[if delta < 0 {
                            VK_VOLUME_DOWN
                        } else {
                            VK_VOLUME_UP
                        }]);
                        continue;
                    }
                    dock.offset = if delta < 0 {
                        dock.offset + 1
                    } else {
                        dock.offset.saturating_sub(1)
                    };
                    dock.refresh()?;
                }
                _ => {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(dock);
        DestroyWindow(hwnd)?;
        CoUninitialize();
        let _ = CloseHandle(lock);
        Ok(())
    }
}
