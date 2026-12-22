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

// A real taskbar flash should reach the idle dock, even when the stock taskbar is hidden.
fn flash(
    sample: HWND,
    at: POINT,
    animate: bool,
    report: &mut String,
) -> Result<(), Box<dyn std::error::Error>> {
    use windows::Win32::Graphics::Gdi::*;
    let other = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("EDIT"),
            w!("Foreground test"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            520,
            190,
            340,
            210,
            None,
            None,
            None,
            None,
        )?
    };
    let mut pos = POINT::default();
    unsafe {
        GetCursorPos(&mut pos)?;
    }
    let edge = if pos.y < 120 {
        0
    } else {
        unsafe { GetSystemMetrics(SM_CYSCREEN) - 1 }
    };
    click(other, 80, 60).map_err(|e| format!("Foreground fixture: {e}"))?;
    wait("focus separate window", || unsafe {
        GetForegroundWindow() == other
    })?;
    unsafe {
        SetCursorPos(pos.x, edge)?;
    }
    sleep(Duration::from_millis(550));
    unsafe {
        SetCursorPos(pos.x, pos.y)?;
    }
    let amber = || unsafe {
        let dc = GetDC(None);
        let px = GetPixel(dc, at.x, at.y).0;
        let _ = ReleaseDC(None, dc);
        (px & 255) as i32 - ((px >> 16) & 255) as i32
    };
    let before = amber();
    unsafe {
        let _ = FlashWindowEx(&FLASHWINFO {
            cbSize: size_of::<FLASHWINFO>() as u32,
            hwnd: sample,
            dwFlags: FLASHW_TRAY,
            uCount: 3,
            dwTimeout: 450,
        });
    }
    let samples = trace(|| Some(amber()), if animate { 3250 } else { 1000 });
    unsafe {
        DestroyWindow(other)?;
    }
    click(sample, 70, 60).map_err(|e| format!("Preview fixture: {e}"))?;
    wait("focus clicked source", || unsafe {
        GetForegroundWindow() == sample
    })?;
    unsafe {
        SetCursorPos(pos.x, edge)?;
    }
    sleep(Duration::from_millis(490));
    unsafe {
        SetCursorPos(pos.x, pos.y)?;
    }
    if unsafe { GetForegroundWindow() } != sample {
        return Err("Reveal changed focus".into());
    }
    let mut peaks = 0;
    let mut high = false;
    for (_, v) in &samples {
        if *v > before + 86 && !high {
            peaks += 1;
            high = true;
        }
        if *v < before + 71 {
            high = false;
        }
    }
    let end = samples.last().map_or(0, |x| x.1);
    if end <= before + 35 || peaks != if animate { 3 } else { 0 } {
        let max = samples.iter().map(|s| s.1).max().unwrap_or_default();
        return Err(format!(
            "Flash: {peaks} peaks, {before} -> {max} -> {end}, {} steps",
            samples.len()
        )
        .into());
    }
    wait("attention cleared", || (amber() - before).abs() < 10)?;
    report.push_str(&format!(
        "  flash / focus   {peaks} pulses, {} changes    OK\n",
        samples.len()
    ));
    Ok(())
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
    let mut power = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
    unsafe {
        windows::Win32::System::Power::GetSystemPowerStatus(&mut power)?;
    }
    // The VM's ACPI fixture reports 43 Wh remaining of 50 Wh.
    let water = power.BatteryLifePercent == 86 && matches!(power.BatteryFlag, 1 | 9);
    report.push_str(if animate {
        "Windows motion on\n"
    } else {
        "Windows motion off\n"
    });
    let sample = unsafe {
        CreateWindowExW(
            // Keep both click targets above Windows Terminal in the combined test.
            WS_EX_APPWINDOW | WS_EX_TOPMOST,
            w!("EDIT"),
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
        if water {
            cfg.layout.push("Battery".into());
        }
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
            SetCursorPos(base.right - 2 * dpi / 96, middle)?;
        }
        // The menu hint has its own hit region. Measure the strip from its neutral padding.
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
        if water {
            let x = base.right - 70 * dpi / 96;
            let area = RECT {
                left: x - 16 * dpi / 96 - 6,
                right: x + 16 * dpi / 96 + 6,
                top: middle - 24 * dpi / 96 - 6,
                bottom: middle - 12 * dpi / 96 + 6,
            };
            let mut found = false;
            let samples = trace(
                || {
                    let score = capture::sample(area, |pixel| {
                        let blue = ((pixel >> 16) & 255).saturating_sub(pixel & 255);
                        found |= blue > 90;
                        blue
                    })
                    .ok()?;
                    Some(score as i32)
                },
                1450,
            );
            if !found || (animate && samples.len() < 3) || (!animate && samples.len() != 1) {
                return Err(format!(
                    "Battery detected={found} at {x},{middle}, {} changes",
                    samples.len().saturating_sub(1)
                )
                .into());
            }
            report.push_str(&format!(
                "  Battery {}   {} water changes   OK\n",
                if power.BatteryFlag == 9 {
                    "charging"
                } else {
                    "draining"
                },
                samples.len().saturating_sub(1)
            ));
        }
        let hover = Instant::now();
        unsafe {
            SetCursorPos(base.left + 137 * dpi / 96, middle)?;
        }
        let preview = || rect(h).is_ok_and(|r| r.bottom - r.top > 150 * dpi / 96);
        wait("preview during zoom", preview)?;
        let opened = hover.elapsed().as_millis();
        // Include the guest's render latency and the wait loop's 75 ms polling interval.
        if !(125..420).contains(&opened) {
            return Err(format!("Unexpected preview delay ({opened} ms)").into());
        }
        sleep(Duration::from_millis(850));
        if !preview() {
            return Err("Preview closed under stationary pointer".into());
        }
        // Cross the gap and hold the pointer over the live DWM thumbnail past its close delay.
        unsafe {
            let offset = if top { 140 } else { -140 };
            SetCursorPos(base.left + 137 * dpi / 96, middle + offset * dpi / 96)?;
        }
        sleep(Duration::from_millis(620));
        if !preview() {
            return Err("Preview closed while inspecting the thumbnail".into());
        }
        let leave = Instant::now();
        unsafe {
            SetCursorPos(base.right - 2 * dpi / 96, middle)?;
        }
        wait("preview dismissed", || !preview())?;
        let closed = leave.elapsed().as_millis();
        if !(360..700).contains(&closed) {
            return Err(format!("Unexpected preview dismissal ({closed} ms)").into());
        }
        wait("zoom returned", || widths(h) == Some(width))?;
        report.push_str(&format!(
            "  preview {opened} ms / icon + card / out {closed} ms  OK\n"
        ));
        flash(
            sample,
            POINT {
                x: base.left + 137 * dpi / 96,
                y: middle - 18 * dpi / 96,
            },
            animate,
            report,
        )?;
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
