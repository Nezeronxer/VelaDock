use super::*;
use windows::Win32::UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*};

fn type_search(h: HWND, text: &str) -> io::Result<()> {
    let mut input = Vec::new();
    let mut add = |key, scan, flags| {
        input.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: scan,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        })
    };
    for c in text.encode_utf16() {
        add(VIRTUAL_KEY(0), c, KEYEVENTF_UNICODE);
        add(VIRTUAL_KEY(0), c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }
    add(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0));
    add(VK_RETURN, 0, KEYEVENTF_KEYUP);
    unsafe {
        if GetForegroundWindow() != h {
            return Err(io::Error::other("Test window lost focus"));
        }
        if SendInput(&input, size_of::<INPUT>() as i32) != input.len() as u32 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn chord(keys: &[VIRTUAL_KEY]) -> io::Result<()> {
    for down in [true, false] {
        for (idx, key) in keys.iter().enumerate() {
            let code = if down {
                *key
            } else {
                keys[keys.len() - 1 - idx]
            };
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: code,
                        dwFlags: if down {
                            KEYBD_EVENT_FLAGS(0)
                        } else {
                            KEYEVENTF_KEYUP
                        },
                        ..Default::default()
                    },
                },
            };
            if unsafe { SendInput(&[input], size_of::<INPUT>() as i32) } != 1 {
                return Err(io::Error::last_os_error());
            }
            sleep(Duration::from_millis(48));
        }
    }
    Ok(())
}
pub(super) fn panel(h: HWND, id: &str, height: i32) -> io::Result<bool> {
    // Direct actions have separate scenarios. Never switch devices or start a
    // recording as a side effect of walking through the gallery.
    let context = matches!(
        id,
        "Apps"
            | "Talk"
            | "Recorder"
            | "Tray"
            | "Now Playing Mini"
            | "Microphone"
            | "Notifications"
            | "Show Desktop"
            | "Keyboard"
            | "Language"
            | "Quick Toggles"
            | "CPU"
            | "RAM"
            | "System Stats"
            | "Top CPU"
            | "Top RAM"
            | "Do Not Disturb"
            | "Theme Toggle"
            | "Screenshot Capture"
            | "Recent Screenshots"
            | "Currency"
    );
    let dpi = unsafe { GetDpiForWindow(h) } as i32;
    let closed = bounds(h)?;
    let x = match id {
        "Audio Output" => height * 3 / 2,
        "Search" | "Commands" => 16,
        _ => 30,
    };
    click_button(h, x, height / 3, context)?;
    wait("interactive card", || unsafe {
        GetForegroundWindow() == h
            && bounds(h).is_ok_and(|r| r.bottom - r.top >= (height + 114) * dpi / 96)
    })?;
    unsafe {
        SetCursorPos(220, 295)?;
    }
    if unsafe { GetForegroundWindow() } != h {
        return Err(io::Error::other("Card lost focus"));
    }
    chord(&[VK_ESCAPE])?;
    wait("dismissed card", || {
        bounds(h).is_ok_and(|r| r.bottom - r.top == closed.bottom - closed.top)
    })?;
    Ok(context)
}

pub fn session(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let root = env::temp_dir().join(format!("vela-session-{}", std::process::id()));
    fs::create_dir(&root)?;
    let mut cfg = Settings {
        layout: vec!["Search".into()],
        mode: 0,
        track: false,
        ..Default::default()
    };
    cfg.style.names = false;
    for binary in ["vela.exe", "vela32.exe"] {
        cfg.save(&root.join("VelaDock/settings.json"))?;
        let mut app = TestApp(
            Command::new(env::current_exe()?.with_file_name(binary))
                .env("LOCALAPPDATA", &root)
                .spawn()?,
        );
        let pid = app.0.id();
        wait("session dock", || window(pid).is_some_and(visible))?;
        let dock = window(pid).ok_or("Missing dock")?;
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || unsafe {
            let Ok(document) = CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("EDIT"),
                w!("VelaDock QA document"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                130,
                180,
                350,
                260,
                None,
                None,
                None,
                None,
            ) else {
                return;
            };
            if tx.send(document.0.addr()).is_err() {
                return;
            }
            let mut message = MSG::default();
            while IsWindow(Some(document)).as_bool() && GetMessageW(&mut message, None, 0, 0).0 > 0
            {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        });
        let document = HWND(rx.recv_timeout(Duration::from_secs(5))? as _);
        let enter = |phrase: &str| -> io::Result<()> {
            if !unsafe { IsWindowEnabled(dock).as_bool() } {
                return Err(io::Error::other("Unexpected modal dialog"));
            }
            // Re-enter at the same point to catch lost clicks after CursorLeft.
            click(dock, 80, 30).map_err(|e| io::Error::other(format!("{phrase}: {e}")))?;
            let sent = Instant::now();
            wait("dock input ready", || unsafe {
                GetForegroundWindow() == dock && sent.elapsed() >= Duration::from_millis(270)
            })?;
            type_search(dock, phrase)
        };
        let focus = || -> io::Result<()> {
            // Terminal can cover the second sample when the first process exits.
            let raise = |order| unsafe {
                SetWindowPos(
                    document,
                    Some(order),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                )
            };
            raise(HWND_TOPMOST)?;
            click(document, 76, 60).map_err(|e| io::Error::other(format!("Sample focus: {e}")))?;
            raise(HWND_NOTOPMOST)?;
            let start = Instant::now();
            wait("sample focus", || unsafe {
                GetForegroundWindow() == document && start.elapsed() >= Duration::from_millis(500)
            })?;
            Ok(())
        };
        sleep(Duration::from_millis(920));
        focus()?;
        enter("разверни окно")?;
        wait("maximize", || unsafe { IsZoomed(document).as_bool() })?;
        focus()?;
        enter("restore window")?;
        wait("restore", || unsafe {
            !IsZoomed(document).as_bool() && !IsIconic(document).as_bool()
        })?;
        focus()?;
        enter("сверни окно")?;
        wait("minimize", || unsafe { IsIconic(document).as_bool() })?;
        report.push_str(&format!("{binary}  maximize, restore, minimize OK\n"));
        unsafe {
            let _ = ShowWindow(document, SW_RESTORE);
        }
        focus()?;
        for phrase in [
            "close window",
            "заблокируй компьютер",
            "sleep computer",
            "перезагрузи компьютер",
            "shut down computer",
            "выйди из windows",
        ] {
            enter(phrase)?;
            let mut dialog = HWND::default();
            wait(phrase, || unsafe {
                dialog = GetForegroundWindow();
                let mut actual = 0;
                GetWindowThreadProcessId(dialog, Some(&mut actual));
                actual == pid
                    && GetWindow(dialog, GW_OWNER) == Ok(dock)
                    && GetDlgItem(Some(dialog), IDYES.0).is_ok()
                    && GetDlgItem(Some(dialog), IDNO.0).is_ok()
            })?;
            // Only dismiss via the negative button belonging to this test process.
            unsafe {
                let no = GetDlgItem(Some(dialog), IDNO.0)?;
                PostMessageW(Some(no), BM_CLICK, WPARAM(0), LPARAM(0))?;
            }
            wait("declined", || unsafe {
                !IsWindow(Some(dialog)).as_bool() && IsWindowEnabled(dock).as_bool()
            })?;
            if !visible(document) || app.0.try_wait()?.is_some() {
                return Err(format!("Unexpected action: {phrase}").into());
            }
            sleep(Duration::from_millis(250));
        }
        report.push_str("  Cancel close, lock, sleep, restart, power, sign out OK\n");
        unsafe {
            PostMessageW(Some(document), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            PostMessageW(Some(dock), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("sample exit", || worker.is_finished())?;
        worker.join().map_err(|_| "sample failed")?;
        wait("session exit", || app.0.try_wait().ok().flatten().is_some())?;
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

pub fn keys(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let root = env::temp_dir().join(format!("vela-keys-{}", std::process::id()));
    fs::create_dir(&root)?;
    let pin = root.join("app");
    fs::create_dir(&pin)?;
    for binary in ["vela.exe", "vela32.exe"] {
        for mode in [1, 2] {
            let mut cfg = Settings {
                layout: vec!["Apps".into()],
                pins: vec![pin.to_string_lossy().into_owned()],
                mode: 2,
                track: false,
                ..Default::default()
            };
            cfg.apps.windows_pins = false;
            cfg.apps.keys = mode;
            cfg.save(&root.join("VelaDock/settings.json"))?;
            let mut app = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &root)
                    .spawn()?,
            );
            let pid = app.0.id();
            wait("hotkeys", || window(pid).is_some_and(visible))?;
            let h = window(pid).ok_or("No window")?;
            sleep(Duration::from_millis(1000));
            let dpi = unsafe { GetDpiForWindow(h) } as i32;
            let height = || {
                bounds(h)
                    .map(|r| (r.bottom - r.top) * 96 / dpi)
                    .unwrap_or_default()
            };
            let press = |vk| {
                if mode == 1 {
                    chord(&[VK_LWIN, vk])
                } else {
                    chord(&[VK_CONTROL, VK_MENU, vk])
                }
            };
            let f24_free = || unsafe {
                RegisterHotKey(None, 3403, MOD_NOREPEAT, VK_F24.0.into())?;
                UnregisterHotKey(None, 3403)
            };
            if mode == 1 {
                f24_free()?;
            }
            let mut peak = 0;
            let mut foreground = String::new();
            let foreground_before = unsafe { GetForegroundWindow() };
            press(VK_T)?;
            wait("window switcher", || {
                let current = height();
                if current > peak {
                    let mut caption = [0u16; 80];
                    let len = unsafe { GetClassNameW(GetForegroundWindow(), &mut caption) };
                    foreground = String::from_utf16_lossy(&caption[..len as usize]);
                }
                peak = peak.max(current);
                current > 360 && unsafe { GetForegroundWindow() == h }
            })
            .map_err(|e| {
                format!(
                    "{binary} mode {mode}: {e}, height {}, peak {peak} at {foreground}, focused {}",
                    height(),
                    unsafe { GetForegroundWindow() == h }
                )
            })?;
            sleep(Duration::from_millis(360));
            if unsafe { GetForegroundWindow() != h } {
                return Err("Switcher lost focus".into());
            }
            chord(&[VK_ESCAPE])?;
            wait("switcher closed", || height() == 60)?;
            sleep(Duration::from_millis(200));
            if unsafe { GetForegroundWindow() != foreground_before } {
                return Err(format!("{binary} mode {mode}: Esc did not return focus").into());
            }
            press(VK_1)?;
            let mut peak = 0;
            wait("first pinned folder", || {
                let current = height();
                peak = peak.max(current);
                (212..=216).contains(&current)
            })
            .map_err(|e| {
                format!(
                    "{binary} mode {mode}: {e}, peak {peak}, focused {}",
                    unsafe { GetForegroundWindow() == h }
                )
            })?;
            sleep(Duration::from_millis(500));
            if !(212..=216).contains(&height()) || unsafe { GetForegroundWindow() != h } {
                return Err(format!("{binary} mode {mode}: folder obscured").into());
            }
            if mode == 1 {
                f24_free()?;
                chord(&[VK_LWIN])?;
                wait("bare Win", || {
                    let fg = unsafe { GetForegroundWindow() };
                    !fg.is_invalid() && fg != h
                })?;
                sleep(Duration::from_millis(550));
                let mut class = [0u16; 80];
                let len = unsafe { GetClassNameW(GetForegroundWindow(), &mut class) };
                let class = String::from_utf16_lossy(&class[..len as usize]);
                if !matches!(
                    class.as_str(),
                    "Windows.UI.Core.CoreWindow"
                        | "Windows.UI.Composition.DesktopWindowContentBridge"
                        | "XamlExplorerHostIslandWindow"
                ) {
                    return Err(format!("{binary} bare Win: {class}").into());
                }
                chord(&[VK_ESCAPE])?;
                sleep(Duration::from_millis(520));
            }
            report.push_str(&format!(
                "{binary}  {} OK\n",
                if mode == 1 {
                    "Win+T, Esc focus, pin, Start, F24 free"
                } else {
                    "Ctrl+Alt+T, Esc focus, pin"
                }
            ));
            unsafe {
                PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            wait("hotkeys exit", || app.0.try_wait().ok().flatten().is_some())?;
            if mode == 2 {
                unsafe {
                    RegisterHotKey(None, 3402, MOD_CONTROL | MOD_ALT, u32::from(VK_T.0))?;
                    UnregisterHotKey(None, 3402)?;
                }
            }
        }
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

pub fn commands(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let root = env::temp_dir().join(format!("vela-commands-{}", std::process::id()));
    fs::create_dir(&root)?;
    let path = root.join("VelaDock/settings.json");
    for binary in ["vela.exe", "vela32.exe"] {
        let cfg = Settings {
            english: binary == "vela32.exe",
            layout: vec!["Search".into(), "Smart Search".into()],
            mode: 0,
            track: false,
            ..Default::default()
        };
        cfg.save(&path)?;
        let launch = || -> io::Result<(TestApp, HWND)> {
            let app = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &root)
                    .spawn()?,
            );
            let pid = app.0.id();
            wait("search", || window(pid).is_some_and(visible))?;
            sleep(Duration::from_millis(850));
            Ok((
                app,
                window(pid).ok_or_else(|| io::Error::other("Missing dock"))?,
            ))
        };
        let (mut app, h) = launch()?;
        let send = |x, phrase: &str, check: fn(&Settings) -> bool| -> io::Result<()> {
            click_bar(h, x, 30)?;
            type_search(h, phrase)?;
            wait(phrase, || Settings::load(&path).is_ok_and(|s| check(&s)))?;
            sleep(Duration::from_millis(350));
            Ok(())
        };
        send(82, "включи чистый стиль", |s| {
            s.style.clean
        })?;
        send(82, "disable names on hover", |s| !s.style.names)?;
        send(82, "выключи счётчики приложений", |s| !s.style.badges)?;
        send(82, "turn off profile switcher", |s| !s.style.switcher)?;
        let normal = bounds(h)?;
        send(82, "padding 50", |s| s.style.padding == 50)?;
        wait("padding applied", || {
            bounds(h).is_ok_and(|r| r.right - r.left + 20 < normal.right - normal.left)
        })?;
        send(82, "внутренний отступ 25", |s| {
            s.style.padding == 25
        })?;
        report.push_str("   Hover, badges, profile button and padding OK\n");
        send(82, "corner radius 32", |s| s.style.radius == 32)?;
        send(82, "dock to the top", |s| s.top)?;
        wait("top", || {
            bounds(h).is_ok_and(|r| (0..=100).contains(&r.top))
        })?;
        report.push_str(&format!("{binary}  inline EN/RU, shape and top OK\n"));
        send(244, "таймер на 20 минут", |s| s.timer == 1200)?;
        wait("timer panel", || {
            bounds(h).is_ok_and(|r| r.bottom - r.top >= 460)
        })?;
        report.push_str("   Smart Search opened timer at 20 min OK\n");
        unsafe {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("exit", || app.0.try_wait().ok().flatten().is_some())?;
        let saved = Settings::load(&path)?;
        if !saved.style.clean
            || !saved.top
            || saved.style.names
            || saved.style.badges
            || saved.style.switcher
            || saved.style.radius != 32
            || saved.timer != 1200
            || saved.english != cfg.english
            || saved.layout != cfg.layout
        {
            return Err("Changes did not persist".into());
        }
        let (mut app, h) = launch()?;
        let base = bounds(h)?;
        if !(0..=100).contains(&base.top) {
            return Err("Position after restart".into());
        }
        click(h, 82, 30)?;
        type_search(h, "добавь виджет Таймер")?;
        wait("widget via command", || {
            Settings::load(&path).is_ok_and(|s| {
                s.layout == ["Timer", "Search", "Smart Search"]
                    && s.timer == 1200
                    && s.style.clean
                    && s.style.radius == 32
            }) && bounds(h).is_ok_and(|r| r.right - r.left > base.right - base.left + 140)
        })?;
        unsafe {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("restart exit", || app.0.try_wait().ok().flatten().is_some())?;
        report.push_str("   Relaunch position and add widget OK\n");
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let root = env::temp_dir().join(format!("vela-gallery-{}", std::process::id()));
    fs::create_dir(&root)?;
    let path = root.join("VelaDock/settings.json");
    for (binary, top, query) in [("vela.exe", false, "таймер"), ("vela32.exe", true, "timer")]
    {
        unsafe {
            SetCursorPos(220, 295)?;
        }
        let cfg = Settings {
            english: binary == "vela32.exe",
            layout: ["Notes", "CPU", "RAM", "Stopwatch"]
                .map(str::to_owned)
                .into(),
            mode: 2,
            top,
            track: false,
            ..Default::default()
        };
        cfg.save(&path)?;
        let mut app = TestApp(
            Command::new(env::current_exe()?.with_file_name(binary))
                .env("LOCALAPPDATA", &root)
                .spawn()?,
        );
        let pid = app.0.id();
        wait("dock", || window(pid).is_some_and(visible))?;
        let h = window(pid).ok_or("Missing dock")?;
        sleep(Duration::from_millis(830));
        let dpi = unsafe { GetDpiForWindow(h) } as i32;
        let logical = |n| (n * 96 + dpi / 2) / dpi;
        let base = bounds(h)?;
        let size = || {
            bounds(h)
                .map(|r| (logical(r.right - r.left), logical(r.bottom - r.top)))
                .unwrap_or_default()
        };
        let (width, height) = size();
        if width < 490 || height != 60 {
            return Err(format!("Unexpected initial size {width}x{height}").into());
        }
        let bar = |x| -> io::Result<()> {
            let r = bounds(h)?;
            click(
                h,
                logical(base.left - r.left) + x,
                logical(base.top - r.top) + 30,
            )
        };
        let choose = |y| -> io::Result<()> {
            wait("compact menu", || (298..303).contains(&size().1))?;
            click(h, size().0 - 110, if top { 68 + y } else { y })
        };
        let pt = POINT {
            x: base.right - 22 * dpi / 96,
            y: (base.top + base.bottom) / 2,
        };
        unsafe {
            SetCursorPos(pt.x, pt.y)?;
        }
        wait("menu name on hover", || (93..=95).contains(&size().1))?;
        sleep(Duration::from_millis(230));
        if !(93..=95).contains(&size().1) {
            return Err("Hint disappeared".into());
        }
        // Reproduce a late move in the old client coordinates, without moving the real mouse.
        let old = (pt.x - base.left) | ((pt.y - base.top) << 16);
        unsafe {
            PostMessageW(Some(h), WM_MOUSEMOVE, WPARAM(0), LPARAM(old as isize))?;
        }
        sleep(Duration::from_millis(150));
        if !(93..=95).contains(&size().1) {
            return Err("Late mouse move dismissed the hint".into());
        }
        click_positioned(h, pt, false)?;
        choose(101)?;
        report.push_str("Hover label, late move, stationary click OK\n");
        wait("collapse", || size() == (60, 60))?;
        click(h, 30, 30)?;
        wait("restore", || size() == (width, height))?;
        report.push_str(&format!("{binary}  {dpi} dpi  collapse and restore OK\n"));
        bar(55)?;
        let notes_height = logical(unsafe { GetSystemMetrics(SM_CYSCREEN) } - 120).min(568);
        wait("notes", || (size().1 - notes_height).abs() <= 1)?;
        bar(338)?;
        wait("one click to stopwatch", || (415..422).contains(&size().1))?;
        bar(338)?;
        wait("toggle stopwatch card", || size().1 == height)?;
        report.push_str("Single-click panel change OK\n");
        bar(width - 22)?;
        choose(25)?;
        wait("gallery", || size().0 > width + 160 && size().1 > 460)?;
        click(h, 78, if top { 98 } else { 30 })?;
        type_search(h, query)?;
        wait("search and pin", || {
            Settings::load(&path).is_ok_and(|s| s.layout.first().is_some_and(|id| id == "Timer"))
        })?;
        sleep(Duration::from_millis(530));
        let (w, hgt) = size();
        click(
            h,
            (w - width - 175) / 2 + 169,
            if top { 11 } else { hgt - 49 },
        )?;
        wait("remove and persist", || {
            Settings::load(&path).is_ok_and(|s| s.layout == cfg.layout)
        })?;
        unsafe {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("gallery exit", || app.0.try_wait().ok().flatten().is_some())?;
        if Settings::load(&path)?.layout != cfg.layout {
            return Err("Layout changed on exit".into());
        }
        report.push_str(&format!("Search {query}, Enter, remove, saved layout OK\n"));
    }
    fs::remove_dir_all(root)?;
    Ok(())
}
