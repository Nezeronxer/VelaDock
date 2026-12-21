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

pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let mut enabled = windows::core::BOOL::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::addr_of_mut!(enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )?;
    }
    let animate = enabled.as_bool();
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
        cfg.style.previews = false;
        cfg.apps.windows_pins = false;
        cfg.apps.zoom = 90;
        cfg.pins = [
            r"C:\Windows\System32\notepad.exe",
            r"C:\Windows\System32\charmap.exe",
        ]
        .map(String::from)
        .to_vec();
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
    fs::remove_dir_all(folder)?;
    Ok(())
}
