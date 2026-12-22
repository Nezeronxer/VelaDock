use super::*;
use windows::Win32::UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*};

fn bounds(h: HWND) -> io::Result<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r)? }
    Ok(r)
}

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

pub fn commands(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let root = env::temp_dir().join(format!("vela-commands-{}", std::process::id()));
    fs::create_dir(&root)?;
    let path = root.join("VelaDock/settings.json");
    for binary in ["vela.exe", "vela32.exe"] {
        let cfg = Settings {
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
            click(h, x, 30)?;
            type_search(h, phrase)?;
            wait(phrase, || Settings::load(&path).is_ok_and(|s| check(&s)))?;
            sleep(Duration::from_millis(350));
            Ok(())
        };
        send(82, "включи чистый стиль", |s| {
            s.style.clean
        })?;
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
            || saved.style.radius != 32
            || saved.timer != 1200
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
        let cfg = Settings {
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
        let menu = |y| -> io::Result<()> {
            bar(width - 22)?;
            wait("compact menu", || (250..260).contains(&size().1))?;
            click(h, size().0 - 110, if top { 68 + y } else { y })
        };
        menu(83)?;
        wait("collapse", || size() == (60, 60))?;
        click(h, 30, 30)?;
        wait("restore", || size() == (width, height))?;
        report.push_str(&format!("{binary}  {dpi} dpi  collapse and restore OK\n"));
        bar(55)?;
        wait("notes", || size().1 > 480)?;
        bar(338)?;
        wait("one click to stopwatch", || (415..422).contains(&size().1))?;
        bar(338)?;
        wait("toggle stopwatch card", || size().1 == height)?;
        report.push_str("Single-click panel change OK\n");
        menu(20)?;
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
