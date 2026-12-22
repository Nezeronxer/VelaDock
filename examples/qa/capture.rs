use super::*;
use windows::Win32::Graphics::Gdi::*;

pub(super) fn sample(rect: RECT, mut score: impl FnMut(u32) -> u32) -> io::Result<u32> {
    let mut total = 0;
    unsafe {
        let src = GetDC(None);
        let mem = CreateCompatibleDC(Some(src));
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let bmp = CreateCompatibleBitmap(src, w, h);
        let old = SelectObject(mem, bmp.into());
        let result = BitBlt(
            mem,
            0,
            0,
            w,
            h,
            Some(src),
            rect.left,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        );
        for y in (6..h - 6).step_by(2) {
            for x in (6..w - 6).step_by(2) {
                let pixel = GetPixel(mem, x, y).0;
                if pixel != u32::MAX {
                    total += score(pixel);
                }
            }
        }
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, src);
        result?;
    }
    Ok(total)
}

pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close VelaDock first".into());
    }
    let folder = env::temp_dir().join(format!("vela-capture-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let host = unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let dpi = windows::Win32::UI::HiDpi::GetDpiForSystem();
        report.push_str(&format!("{w} x {h}   {dpi} DPI\n"));
        SetCursorPos(40, 100)?;
        let black_rect = WINDOW_STYLE(4);
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WS_POPUP | WS_VISIBLE | black_rect,
            20,
            h - 210,
            w - 40,
            210,
            None,
            None,
            None,
            None,
        )?;
        let _ = UpdateWindow(host);
        host
    };
    for binary in ["vela.exe", "vela32.exe"] {
        let mut measurements = vec![];
        for recording in [false, true] {
            let mut cfg = Settings {
                layout: vec!["Clock".into(), "Timer".into(), "Stopwatch".into()],
                theme: 0,
                mode: 2,
                track: false,
                ..Default::default()
            };
            cfg.style.recordings = recording;
            cfg.style.float = true;
            cfg.save(&folder.join("VelaDock/settings.json"))?;
            let mut app = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &folder)
                    .spawn()?,
            );
            let pid = app.0.id();
            wait("visible glass", || window(pid).is_some_and(visible))?;
            let h = window(pid).ok_or("Window gone")?;
            sleep(Duration::from_millis(1150));
            let mut rect = RECT::default();
            unsafe {
                GetWindowRect(h, &mut rect)?;
            }
            let value = sample(rect, |pixel| {
                u32::from(
                    (pixel & 255) > 140
                        && ((pixel >> 8) & 255) > 140
                        && ((pixel >> 16) & 255) > 140,
                )
            })?;
            measurements.push(value);
            unsafe {
                PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            wait("exit", || app.0.try_wait().ok().flatten().is_some())?;
            if !app.0.wait()?.success() {
                return Err("Dock failed".into());
            }
        }
        report.push_str(&format!(
            "{binary}   bright pixels  glass {}  recording {}\n",
            measurements[0], measurements[1]
        ));
        if measurements[0] > 8 || measurements[1] < 40 {
            return Err("Check glass capture on black background".into());
        }
    }
    unsafe {
        DestroyWindow(host)?;
    }
    fs::remove_dir_all(folder)?;
    report.push_str("GDI screen capture visibility   OK\n");
    Ok(())
}
