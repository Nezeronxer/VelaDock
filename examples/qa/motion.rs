use super::*;
use windows::Win32::Graphics::Gdi::GetWindowRgnBox;

fn rect(h: HWND) -> windows::core::Result<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r)? }
    Ok(r)
}

fn widths(h: HWND) -> Option<i32> {
    let mut r = RECT::default();
    let ok = unsafe { GetWindowRgnBox(h, &mut r) };
    (ok.0 > 1).then_some(r.right - r.left)
}

fn trace(mut read: impl FnMut() -> Option<i32>, ms: u64) -> Vec<(u128, i32)> {
    let start = Instant::now();
    let mut samples = vec![];
    while start.elapsed().as_millis() < ms as u128 {
        if let Some(v) = read()
            && samples.last().is_none_or(|(_, last)| *last != v)
        {
            samples.push((start.elapsed().as_millis(), v));
        }
        sleep(Duration::from_millis(5));
    }
    samples
}

fn animations() -> windows::core::Result<bool> {
    let mut enabled = windows::core::BOOL::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::addr_of_mut!(enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }
    Ok(enabled.as_bool())
}

fn set_animations(on: bool) -> windows::core::Result<()> {
    unsafe {
        SystemParametersInfoW(
            SPI_SETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::without_provenance_mut(usize::from(on))),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
}

/// Opt-in on a disposable VM. No SPIF_UPDATEINIFILE, and restore even on failure.
pub fn reduced(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = set_animations(self.0);
        }
    }
    let initial = animations()?;
    let guard = Restore(initial);
    set_animations(false)?;
    if animations()? {
        return Err("Animation setting unchanged".into());
    }
    let result = check(report);
    drop(guard);
    if animations()? != initial {
        return Err("Animation setting not restored".into());
    }
    report.push_str("  Windows animation setting restored   OK\n");
    result
}

pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let animate = animations()?;
    report.push_str(if animate {
        "Windows motion on\n"
    } else {
        "Windows motion off\n"
    });
    let sample = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("STATIC"),
            w!("VelaDock preview test"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            50,
            150,
            415,
            220,
            None,
            None,
            None,
            None,
        )?
    };
    let folder = env::temp_dir().join(format!("vela-motion-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    for (binary, top) in [("vela.exe", false), ("vela32.exe", true)] {
        let mut cfg = Settings {
            layout: vec!["Apps".into(), "Clock".into(), "Timer".into()],
            top,
            autohide: true,
            track: false,
            mode: 2,
            theme: 3,
            ..Default::default()
        };
        cfg.style.previews = true;
        cfg.apps.windows_pins = false;
        cfg.apps.zoom = 90;
        cfg.pins = vec![
            r"C:\Windows\System32\notepad.exe".into(),
            env::current_exe()?.to_string_lossy().into_owned(),
        ];
        cfg.save(&folder.join("VelaDock/settings.json"))?;
        let edge = if top { 0 } else { sh - 1 };
        unsafe {
            SetCursorPos(sw / 2, edge)?;
        }
        let mut app = TestApp(
            Command::new(env::current_exe()?.with_file_name(binary))
                .env("LOCALAPPDATA", &folder)
                .spawn()?,
        );
        let pid = app.0.id();
        wait("visible at edge", || window(pid).is_some_and(visible))?;
        let h = window(pid).ok_or("Missing window")?;
        sleep(Duration::from_millis(1300));
        let base = rect(h)?;
        let width = widths(h).ok_or("Missing hit region")?;
        let middle = (base.top + base.bottom) / 2;
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h) } as i32;
        unsafe {
            SetCursorPos(base.left + 87 * dpi / 96, middle)?;
        }
        let grow = trace(|| widths(h), 660);
        let max = grow.iter().map(|s| s.1).max().unwrap_or_default();
        if max <= width + 8 || (animate && grow.len() < 3) || (!animate && grow.len() > 2) {
            return Err(format!("Magnification: {width}, {grow:?}").into());
        }
        unsafe {
            SetCursorPos(base.right - 20 * dpi / 96, middle)?;
        }
        let shrink = trace(|| widths(h), 660);
        if widths(h) != Some(width)
            || (animate && shrink.len() < 3)
            || (!animate && shrink.len() > 2)
        {
            return Err(format!("Return: {width}, {shrink:?}").into());
        }
        report.push_str(&format!(
            "{binary}   lens {width} > {max} > {width}   {} / {} widths   OK\n",
            grow.len(),
            shrink.len()
        ));
        unsafe {
            SetCursorPos(base.left + 137 * dpi / 96, middle)?;
        }
        let preview = || rect(h).is_ok_and(|r| r.bottom - r.top > 150 * dpi / 96);
        wait("preview after zoom", preview)?;
        sleep(Duration::from_millis(850));
        if !preview() {
            return Err("Preview closed under stationary pointer".into());
        }
        unsafe {
            SetCursorPos(base.right - 20 * dpi / 96, middle)?;
        }
        wait("preview dismissed", || {
            !preview() && widths(h) == Some(width)
        })?;
        report.push_str("  live window preview opened / stayed / closed   OK\n");
        unsafe {
            SetCursorPos(sw / 2, sh / 2)?;
        }
        let y = || visible(h).then(|| rect(h).ok().map(|r| r.top)).flatten();
        let hide = trace(y, 640);
        if visible(h) || (animate && hide.len() < 3) || (!animate && hide.len() > 1) {
            return Err(format!("Hide: {hide:?}").into());
        }
        unsafe {
            SetCursorPos(sw / 2, edge)?;
        }
        let reveal = trace(y, 640);
        if !visible(h)
            || rect(h)?.top != base.top
            || (animate && reveal.len() < 3)
            || (!animate && reveal.len() > 1)
        {
            return Err(format!("Show: {reveal:?}").into());
        }
        report.push_str(&format!(
            "  {}   hide / reveal   {} / {} positions   OK\n",
            if top { "top" } else { "bottom" },
            hide.len(),
            reveal.len()
        ));
        unsafe {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("exit", || app.0.try_wait().ok().flatten().is_some())?;
        if !app.0.wait()?.success() {
            return Err("Dock failed".into());
        }
    }
    unsafe {
        DestroyWindow(sample)?;
    }
    fs::remove_dir_all(folder)?;
    Ok(())
}
