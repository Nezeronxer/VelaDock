//! Interactive smoke test for a disposable Windows VM. Only terminates its own child processes.
#[cfg(windows)]
#[path = "qa/media.rs"]
mod media;
#[cfg(not(windows))]
fn main() {
    eprintln!("Run this test in the Windows guest.");
}

#[cfg(windows)]
fn main() {
    use windows::{
        Win32::UI::WindowsAndMessaging::*,
        core::{HSTRING, w},
    };
    // GetWindowRect and the screen DC must both use physical pixels above 100% scaling.
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if std::env::args().nth(1).as_deref() == Some("--show") {
        let preset = std::env::args().nth(2).unwrap_or_default();
        if preset == "music" {
            match media::playing() {
                Ok((player, _list)) => {
                    if let Err(e) = vm::sample("audio") {
                        eprintln!("{e}");
                    }
                    let _ = player.Close();
                }
                Err(e) => unsafe {
                    MessageBoxW(
                        None,
                        &HSTRING::from(e.to_string()),
                        w!("Media error"),
                        MB_OK,
                    );
                },
            }
        } else {
            vm::sample(&preset).unwrap();
        }
        return;
    }
    let mut report = String::new();
    let result = match std::env::args().nth(1).as_deref() {
        Some("--first-run") => vm::first_run(&mut report),
        Some("--desktop") => vm::desktop(&mut report),
        Some("--claude-test") => vm::claude_test(&mut report),
        Some("--quick-test") => vm::quick_test(&mut report),
        Some("--gallery-test") => vm::gallery::check(&mut report),
        Some("--commands-test") => vm::gallery::commands(&mut report),
        Some("--keys-test") => vm::gallery::keys(&mut report),
        Some("--session-test") => vm::gallery::session(&mut report),
        Some("--msi") => vm::install(&mut report),
        Some("--talk-test") => vm::talk_test(&mut report),
        Some("--record-test") => vm::record_test(&mut report),
        Some("--audio-test") => vm::audio_test(&mut report),
        Some("--vm-test") => vm::run(&mut report),
        Some("--display-mode") => vm::display_mode::check(&mut report),
        Some("--displays") => vm::displays::check(&mut report),
        Some("--capture-test") => vm::capture::check(&mut report),
        Some("--motion") => vm::motion::check(&mut report),
        Some("--motion-reduced") => vm::motion::reduced(&mut report),
        Some("--mixer") => vm::mixer::check(&mut report),
        Some("--catalog") => vm::catalog(&mut report, false),
        Some("--panels") => vm::catalog(&mut report, true),
        _ => {
            eprintln!(
                "Use --desktop, --first-run, --vm-test, --claude-test, --quick-test, --gallery-test, --commands-test, --keys-test, --session-test, --capture-test, --audio-test, --record-test, --talk-test, --catalog, --panels, --msi, --display-mode, --displays, --motion, --motion-reduced, --mixer or --show PRESET on a disposable Windows VM."
            );
            std::process::exit(2);
        }
    };
    if let Err(ref e) = result {
        report.push_str(&format!("\nFAIL  {e}"));
    }
    println!("{report}");
    if std::env::args().nth(2).as_deref() == Some("--print") {
        std::process::exit(i32::from(result.is_err()));
    }
    let title = if result.is_ok() {
        w!("VelaDock - PASS")
    } else {
        w!("VelaDock - FAIL")
    };
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(report),
            title,
            MB_OK | MB_TOPMOST | MB_SETFOREGROUND,
        );
    }
    if result.is_err() {
        std::process::exit(1)
    }
}

#[cfg(windows)]
#[path = "qa"]
mod vm {
    pub mod capture;
    pub mod display_mode;
    pub mod displays;
    pub mod gallery;
    pub mod mixer;
    pub mod motion;
    use std::{
        env, fs, io,
        mem::size_of,
        process::{Child, Command},
        thread::sleep,
        time::{Duration, Instant},
    };
    use veladock::Settings;
    use windows::{
        Win32::{
            Foundation::*,
            UI::{Shell::*, WindowsAndMessaging::*},
        },
        core::w,
    };
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};

    // Each interactive check owns its COM apartment, test windows and input state.
    pub fn desktop(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        // On Windows 10 the redirected child may not acquire a media transport session.
        // Use the process owning the visible console and keep the session identity check.
        let mut audio = String::new();
        println!("Running audio-test");
        audio_test(&mut audio)?;
        print!("{audio}");
        report.push_str("audio-test   OK\n");
        let exe = env::current_exe()?;
        for mode in [
            "first-run",
            "claude-test",
            "quick-test",
            "gallery-test",
            "commands-test",
            "keys-test",
            "session-test",
            "display-mode",
            "capture-test",
            "motion",
            "motion-reduced",
        ] {
            unsafe {
                SetCursorPos(220, 295)?;
            }
            println!("Running {mode}");
            let start = Instant::now();
            let result = Command::new(&exe)
                .arg(format!("--{mode}"))
                .arg("--print")
                .output()?;
            let text = String::from_utf8_lossy(&result.stdout);
            print!("{text}");
            if !result.status.success() {
                return Err(
                    format!("{mode}  {text}{}", String::from_utf8_lossy(&result.stderr)).into(),
                );
            }
            report.push_str(&format!(
                "{mode}    {} s    OK\n",
                start.elapsed().as_secs()
            ));
        }
        Ok(())
    }

    struct TestApp(Child);
    impl Drop for TestApp {
        fn drop(&mut self) {
            if self.0.try_wait().ok().flatten().is_none() {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
    }
    fn wait(name: &str, mut check: impl FnMut() -> bool) -> io::Result<()> {
        let start = Instant::now();
        loop {
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if check() {
                return Ok(());
            }
            if start.elapsed().as_secs() >= 12 {
                return Err(io::Error::other(format!("Timeout: {name}")));
            }
            sleep(Duration::from_millis(75));
        }
    }
    pub fn first_run(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        let root = env::temp_dir().join(format!("vela-fresh-{}", std::process::id()));
        fs::create_dir(&root)?;
        for name in ["vela.exe", "vela32.exe"] {
            let dir = root.join(name);
            let file = dir.join("VelaDock/settings.json");
            fs::create_dir(&dir)?;
            let mut saved = Vec::new();
            for fresh in [true, false] {
                unsafe {
                    SetCursorPos(220, 295)?;
                }
                let mut app = TestApp(
                    Command::new(env::current_exe()?.with_file_name(name))
                        .env("LOCALAPPDATA", &dir)
                        .spawn()?,
                );
                wait("startup", || window(app.0.id()).is_some_and(visible))?;
                let h = window(app.0.id()).ok_or("No dock")?;
                sleep(Duration::from_millis(1050));
                let rect = bounds(h)?;
                let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h) } as i32;
                let dip = |px| (px * 96 + dpi / 2) / dpi;
                let height = dip(rect.bottom - rect.top);
                if fresh {
                    let width = rect.right - rect.left;
                    let screen = unsafe { GetSystemMetrics(SM_CXSCREEN) };
                    let x = if width >= screen { 28 } else { dip(width) - 67 };
                    click(h, x, height / 2)?;
                    wait("clock opens calendar", || {
                        bounds(h).is_ok_and(|r| dip(r.bottom - r.top) > 400)
                    })?;
                    report.push_str(&format!(
                        "{name}   {} x {height} DIP, calendar OK",
                        dip(width)
                    ));
                } else if (height - 74).abs() > 1 {
                    return Err(format!("Expected L on restart, got {height} DIP").into());
                }
                unsafe {
                    PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                }
                wait("exit", || app.0.try_wait().ok().flatten().is_some())?;
                if !file.is_file() {
                    return Err("Missing settings after exit".into());
                }
                let mut cfg = Settings::load(&file)?;
                if fresh {
                    cfg.size = 2;
                    cfg.layout.swap(0, 1);
                    saved.clone_from(&cfg.layout);
                    cfg.save(&file)?;
                } else if cfg.size != 2 || cfg.layout != saved {
                    return Err("Lost saved layout on restart".into());
                }
            }
            report.push_str(", custom L retained\n");
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
    fn send_counters(
        folder: &std::path::Path,
        binary: &str,
        percent: i32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::{
            io::{Read, Write},
            process::Stdio,
        };
        let now = chrono::Utc::now().timestamp();
        let line = serde_json::json!({
            "rate_limits": {
                "five_hour": {"used_percentage": percent, "resets_at": now+3700},
                "seven_day": {"used_percentage": 21, "resets_at": now+182000}
            },
            "session_id": "private",
            "context_window": {"total_input_tokens": 8412, "total_output_tokens": 180}
        });
        let mut proc = TestApp(
            Command::new(env::current_exe()?.with_file_name(binary))
                .arg("--claude-status")
                .env("LOCALAPPDATA", folder)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        proc.0
            .stdin
            .take()
            .unwrap()
            .write_all(line.to_string().as_bytes())?;
        wait("status line", || proc.0.try_wait().ok().flatten().is_some())?;
        let mut output = String::new();
        proc.0.stdout.take().unwrap().read_to_string(&mut output)?;
        let data =
            fs::read_to_string(folder.join("VelaDock").join(veladock::usage::CLAUDE_REPORT))?;
        let card = veladock::usage::parse("Claude Plan Usage", &serde_json::from_str(&data)?)?;
        if !proc.0.wait()?.success()
            || output.trim() != format!("Claude  5h {percent}%  7d 21%")
            || data.contains("private")
            || card.value != format!("{percent}% / 21%")
        {
            return Err(format!("Unexpected status line {output:?}").into());
        }
        Ok(())
    }
    pub fn claude_test(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        let dir = env::temp_dir().join(format!("vela-claude-{}", std::process::id()));
        fs::create_dir(&dir)?;
        for binary in ["vela.exe", "vela32.exe"] {
            send_counters(&dir, binary, 19)?;
            send_counters(&dir, binary, 20)?;
            report.push_str(&format!(
                "{binary}  stdin, stdout, replace, numeric limits OK\n"
            ));
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    fn state() -> (u32, bool) {
        let mut d = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as _,
            ..Default::default()
        };
        unsafe {
            (
                SHAppBarMessage(ABM_GETSTATE, &mut d) as _,
                FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(visible),
            )
        }
    }
    fn visible(h: HWND) -> bool {
        unsafe { IsWindowVisible(h).as_bool() }
    }
    fn window(pid: u32) -> Option<HWND> {
        unsafe {
            FindWindowW(None, w!("VelaDock")).ok().filter(|h| {
                let mut owner = 0;
                GetWindowThreadProcessId(*h, Some(&mut owner));
                owner == pid
            })
        }
    }
    fn work_area() -> windows::core::Result<RECT> {
        let mut rect = RECT::default();
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(std::ptr::from_mut(&mut rect).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )?;
        }
        Ok(rect)
    }
    pub fn sample(preset: &str) -> Result<(), Box<dyn std::error::Error>> {
        use chrono::{Local, Timelike};
        if preset == "power" {
            use windows::Win32::System::{Power::*, SystemInformation::*};
            let mut buf = [0u8; 4096];
            let count = unsafe { EnumSystemFirmwareTables(ACPI, Some(&mut buf)) } as usize;
            let tables = buf[..count.min(buf.len())]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| String::from_utf8_lossy(v))
                .collect::<Vec<_>>();
            println!("ACPI tables: {}", tables.join(" "));
            let mut state = SYSTEM_POWER_STATUS::default();
            unsafe {
                GetSystemPowerStatus(&mut state)?;
            }
            println!(
                "AC {}   battery flag={}   percent={}",
                state.ACLineStatus, state.BatteryFlag, state.BatteryLifePercent
            );
        }
        let names: &[&str] = match preset {
            "timers" => &[
                "Todos",
                "Timer",
                "Pomodoro",
                "Stopwatch",
                "Notes",
                "Calendar",
            ],
            "day" => &[
                "Day Timeline",
                "Screen Time",
                "Year Progress",
                "Month Progress",
                "Day Progress",
                "Clock",
            ],
            "multi" | "follow" | "single" => &[
                "Clock",
                "Apps",
                "CPU",
                "RAM",
                "Timer",
                "Screenshot Capture",
                "Audio Output",
            ],
            "glass" | "launch" | "zoomed" => {
                &["Clock", "Apps", "Recycle Bin", "CPU", "RAM", "Audio Output"]
            }
            "profiles" => &["Battery", "Audio Output", "CPU", "RAM", "Clock"],
            "switches" => &[
                "Clock",
                "Quick Toggles",
                "Keyboard",
                "Tray",
                "Battery",
                "CPU",
            ],
            "controls" | "small" | "large" => &[
                "Theme Toggle",
                "Language",
                "Microphone",
                "Audio Output",
                "Brightness",
                "Quick Toggles",
                "Show Desktop",
                "Keyboard",
                "Do Not Disturb",
                "Notifications",
                "Tray",
                "Recycle Bin",
                "CPU",
                "RAM",
            ],
            "organizer" => &[
                "Notes",
                "Calendar",
                "Screen Time",
                "Storage",
                "Top CPU",
                "Top RAM",
                "Pomodoro",
            ],
            "world" => &["World Clocks", "World Time", "Clock", "Flip Clock"],
            "classic" => &[
                "Analog Classic",
                "Analog Classic Dark",
                "World Clock",
                "System Stats",
                "Weather Forecast",
                "Today & Forecast",
            ],
            "clocks" => &[
                "Clock",
                "Segment Clock",
                "Flip Clock",
                "Analog Minimal",
                "World Clocks",
                "World Time",
                "Day Number",
                "Date",
            ],
            "providers" => &[
                "Gmail",
                "GitHub",
                "Search Console",
                "Calendar",
                "WhatsApp",
                "YouTube",
            ],
            "weather" => &[
                "Weather",
                "Hourly",
                "Today & Forecast",
                "Sunrise & Sunset",
                "Weather Details",
                "Weather Status",
            ],
            "quotes" => &[
                "Stock",
                "Stock Chart",
                "Stock Watchlist",
                "Metric",
                "Crypto",
            ],
            "forecast" => &[
                "Weather Forecast",
                "Today & Forecast",
                "UV & Air",
                "Weather",
                "Sunrise & Sunset",
            ],
            "connect" => &[
                "Currency",
                "Stock Chart",
                "Stock Watchlist",
                "Crypto",
                "GitHub Activity",
                "LeetCode Stats",
            ],
            "claude" => &["Claude Usage", "Claude Plan Usage"],
            "limits" => &[
                "AI Limits",
                "ChatGPT Usage",
                "Claude Plan Usage",
                "Gemini Usage",
                "Grok Usage",
            ],
            "sales" => &["Total Revenue", "Stripe Chart", "Shopify", "Gumroad Chart"],
            "polar" => &["Polar", "Polar Chart", "Polar Overview", "DeepSeek Balance"],
            "apps" => &[
                "Audio Output",
                "Apps",
                "Search",
                "Storage",
                "RAM",
                "CPU",
                "Screen Time",
                "Clock",
            ],
            "tools" => &[
                "Quick Toggles",
                "Brightness",
                "Tray",
                "Theme Toggle",
                "Do Not Disturb",
                "Language",
                "Notifications",
                "Network",
                "Top RAM",
                "Top CPU",
            ],
            "air" => &["Weather", "UV & Air", "Weather Details"],
            "sensors" => &[
                "Device Batteries",
                "Temperature",
                "Quick Toggles",
                "Network",
            ],
            "power" => &[
                "Battery",
                "Battery Ring",
                "Battery Core",
                "Battery Dots",
                "Battery Gauge",
                "Temperature",
                "CPU",
                "RAM",
                "Network",
            ],
            "new" => &[
                "Phone",
                "Recorder",
                "Smart Search",
                "Talk",
                "UV & Air",
                "Device Batteries",
            ],
            "smart" => &[
                "Smart Search",
                "Talk",
                "Search",
                "Commands",
                "Todos",
                "Audio Output",
            ],
            "record" => &["Recorder", "Microphone", "Audio Output"],
            "audio" => &[
                "Audio Output",
                "Microphone",
                "Now Playing",
                "Now Playing (compact)",
                "Now Playing Mini",
                "Now Playing Bar",
            ],
            "walls" => &[
                "Wallpaper Gallery",
                "Clock",
                "RAM",
                "CPU",
                "Audio Output",
                "Notes",
                "Timer",
            ],
            "disk" => &[
                "Search",
                "Commands",
                "Storage",
                "Recycle Bin",
                "Recently Opened",
            ],
            "files" => &[
                "Recently Opened",
                "Screenshot Capture",
                "Commands",
                "Search",
                "Wallpaper Gallery",
                "Storage",
                "Recycle Bin",
            ],
            "archive" => &[
                "Clock",
                "Downloads",
                "Screenshot Capture",
                "Recent Screenshots",
                "Recycle Bin",
            ],
            _ => return Err("Expected a preview preset".into()),
        };
        let folder = env::temp_dir().join(format!("vela-preset-{}", std::process::id()));
        fs::create_dir(&folder)?;
        let mut cfg = Settings {
            track: false,
            timer: 10,
            focus: 1,
            rest: 1,
            mode: 2,
            layout: names.iter().map(|n| String::from(*n)).collect(),
            todos: ["Купить чай", "Позвонить", "Зарядить ноутбук"]
                .into_iter()
                .map(veladock::timer::Todo::new)
                .collect(),
            notebook: vec!["Книги на выходные\nЛем, Стругацкие".into()],
            clock_count: if preset == "world" { 6 } else { 3 },
            cities: vec![
                "Asia/Tokyo".into(),
                "Europe/Moscow".into(),
                "Europe/London".into(),
                "America/New_York".into(),
                "Asia/Kolkata".into(),
                "Australia/Sydney".into(),
            ],
            ..Default::default()
        };
        let now = Local::now();
        cfg.set_done(2, true, now.date_naive());
        if preset == "disk" {
            for (i, path) in [
                r"C:\Windows\System32\notepad.exe",
                r"C:\Windows\explorer.exe",
                r"C:\Windows\System32\cmd.exe",
                r"C:\Windows\System32\mspaint.exe",
                r"C:\Windows\System32\Taskmgr.exe",
            ]
            .into_iter()
            .enumerate()
            {
                cfg.recent
                    .push((path.into(), now.timestamp() - i as i64 * 180));
            }
        }
        if preset == "glass" {
            cfg.theme = 0;
            cfg.opacity = 45;
            cfg.style.recordings = false;
        }
        if preset == "small" {
            cfg.size = 0;
            cfg.theme = 1;
        }
        if preset == "switches" {
            cfg.switches.fill(true);
        }
        if preset == "large" {
            cfg.size = 2;
        }
        if matches!(preset, "providers" | "organizer" | "clocks") {
            let recurring = folder.join("weekly.ics");
            let past = (now - chrono::Duration::weeks(8)).format("%Y%m%d");
            fs::write(
                &recurring,
                format!(
                    "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:qa\r\nDTSTART:{past}T113000\r\nRRULE:FREQ=WEEKLY;COUNT=14\r\nSUMMARY:Планёрка\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
                ),
            )?;
            cfg.ics = recurring.to_string_lossy().into_owned();
            cfg.use12 = preset == "organizer";
        }
        if preset == "organizer" {
            let meeting = now + chrono::Duration::minutes(26);
            veladock::agenda::add(
                &mut cfg.events,
                meeting.date_naive(),
                Some(meeting.time()),
                "Проверка сборки",
            );
            cfg.days
                .entry(now.date_naive().to_string())
                .or_default()
                .hours[10] = 1320;
        }
        if matches!(preset, "multi" | "follow" | "single") {
            cfg.style.display = match preset {
                "multi" => 1,
                "follow" => 2,
                _ => 0,
            };
            cfg.apps.windows_pins = false;
            cfg.pins.push(r"C:\Windows\System32\notepad.exe".into());
        }
        if matches!(preset, "launch" | "zoomed") {
            if preset == "zoomed" {
                cfg.theme = 1;
                cfg.apps.zoom = 200;
            }
            let data = folder.join("Sample");
            fs::create_dir(&data)?;
            fs::write(data.join("Disposable-Only.txt"), "VelaDock")?;
            fs::write(data.join("Keep-this.txt"), "Keep")?;
            cfg.apps.windows_pins = false;
            cfg.apps.keys = if preset == "launch" { 1 } else { 2 };
            cfg.pins = [
                r"C:\Windows\System32\notepad.exe",
                r"C:\Windows\System32\charmap.exe",
                if std::path::Path::new(r"C:\Windows\System32\mspaint.exe").is_file() {
                    r"C:\Windows\System32\mspaint.exe"
                } else {
                    r"C:\Windows\System32\Taskmgr.exe"
                },
            ]
            .map(String::from)
            .to_vec();
            cfg.pins.push(data.to_string_lossy().into_owned());
        }
        if preset == "profiles" {
            cfg.duplicate();
            cfg.profiles[1].name = "Работа".into();
            cfg.layout = ["Todos", "Notes", "Pomodoro", "Clock"]
                .map(String::from)
                .to_vec();
            cfg.duplicate();
            cfg.profiles[2].name = "Время".into();
            cfg.layout = ["Flip Clock", "World Clocks", "Timer"]
                .map(String::from)
                .to_vec();
            cfg.switch(0);
        }
        if preset == "timers" {
            for d in 1..=3 {
                cfg.days
                    .entry((now.date_naive() - chrono::Duration::days(d)).to_string())
                    .or_default()
                    .completed = 4 - d as u32;
            }
        }
        let then = now + chrono::Duration::minutes(30);
        veladock::agenda::add(
            &mut cfg.events,
            then.date_naive(),
            Some(then.time()),
            "Встреча",
        );
        let d = cfg.days.entry(now.date_naive().to_string()).or_default();
        for hour in 7..=now.hour() {
            for i in 0..(120 + hour * 9) {
                d.track(
                    hour as usize,
                    if i % 4 == 0 {
                        "Firefox.exe"
                    } else if hour % 3 == 0 {
                        "Notepad.exe"
                    } else {
                        "VLC.exe"
                    },
                    5,
                );
            }
        }
        d.rounds = 2;
        d.rounds_at = vec![600, 655];
        if preset == "claude" {
            send_counters(&folder, "vela.exe", 39)?;
        }
        if preset == "limits" {
            use serde_json::json;
            let t = now.timestamp();
            let claude = json!({"rate_limits":{"five_hour":{"used_percentage":41,"resets_at":t+8040},"seven_day":{"used_percentage":17,"resets_at":t+148000}},"model":{"display_name":"Sample"}});
            for (id, doc) in [
                (
                    "ChatGPT Usage",
                    json!({"primary":{"used_percent":34,"resets_at":t+9000},"secondary":{"used_percent":21,"resets_at":t+217000}}),
                ),
                ("Claude Usage", claude.clone()),
                ("Claude Plan Usage", claude),
                (
                    "Gemini Usage",
                    json!({"buckets":[{"modelId":"Pro","remainingFraction":0.05,"resetTime":t+7300},{"modelId":"Flash","remainingFraction":0.83,"resetTime":t+38900}]}),
                ),
                (
                    "Grok Usage",
                    json!({"remainingQueries":10,"maxQueries":50,"resetTime":t+4190}),
                ),
            ] {
                let path = folder.join(format!("{id}.json"));
                fs::write(&path, serde_json::to_vec(&doc)?)?;
                cfg.source
                    .insert(id.into(), path.to_string_lossy().into_owned());
            }
        } else if preset == "classic" {
            let path = folder.join("weather.json");
            let doc = serde_json::json!({
                "utc_offset_seconds":10800,
                "daily":{"time":["2026-01-01","2026-01-02","2026-01-03","2026-01-04","2026-01-05"],
                    "temperature_2m_max":[12,10,9,8,7],"temperature_2m_min":[1,3,2,0,-1],
                    "weather_code":[0,1,3,61,71]},
                "current":{"temperature_2m":9,"weather_code":1,"time":"2026-01-01T12:00","wind_speed_10m":1,"precipitation":5,"is_day":1},
                "hourly":{"time":["2026-01-01T12:00","2026-01-01T13:00","2026-01-01T14:00","2026-01-01T15:00","2026-01-01T16:00","2026-01-01T17:00"],
                    "temperature_2m":[9,8,9,10,12,9],"weather_code":[1,2,3,2,1,2],"is_day":[1,1,1,1,1,1]}
            });
            fs::write(&path, serde_json::to_vec(&doc)?)?;
            for id in ["Weather Forecast", "Today & Forecast"] {
                cfg.source
                    .insert(id.into(), path.to_string_lossy().into_owned());
            }
        } else if preset == "polar" {
            let orders: Vec<_> = (0..22)
                .map(|i| {
                    serde_json::json!({
                        "created_at":(chrono::Utc::now()-chrono::Duration::days(i)).to_rfc3339(),
                        "paid":true,"currency":"usd","net_amount":(i*587+319)%1700
                    })
                })
                .collect();
            let path = folder.join("polar.json");
            fs::write(
                &path,
                serde_json::to_vec(&serde_json::json!({"items":orders}))?,
            )?;
            cfg.source
                .insert("Polar".into(), path.to_string_lossy().into_owned());
            let mut history = veladock::revenue::Spending::default();
            let mut sample = |total| {
                history.observe(&serde_json::json!({"balance_infos":[{"currency":"USD","total_balance":total}]}), now.date_naive())
            };
            sample("12.50")?;
            let c = sample("12.34")?;
            let path = folder.join("balance.json");
            fs::write(
                &path,
                serde_json::to_vec(
                    &serde_json::json!({"title":"DeepSeek • пример","value":c.value,"rows":c.rows}),
                )?,
            )?;
            cfg.source.insert(
                "DeepSeek Balance".into(),
                path.to_string_lossy().into_owned(),
            );
        } else if preset == "sales" {
            use serde_json::json;
            let date = chrono::Utc::now().to_rfc3339();
            for (name, doc) in [
                (
                    "Stripe",
                    json!({"data":[{"currency":"usd","reporting_category":"charge","created":date,"net":1400},{"currency":"usd","reporting_category":"refund","created":date,"net":-275}]}),
                ),
                (
                    "Shopify",
                    json!({"orders":[{"created_at":date,"currency":"USD","financial_status":"paid","current_subtotal_price":"13.75"}]}),
                ),
                (
                    "Gumroad",
                    json!({"sales":[{"created_at":date,"currency":"JPY","price":1400,"gumroad_fee":150}]}),
                ),
            ] {
                let p = folder.join(format!("{name}.json"));
                fs::write(&p, serde_json::to_vec(&doc)?)?;
                cfg.source
                    .insert(name.into(), p.to_string_lossy().into_owned());
                cfg.stores.push(name.into());
            }
            cfg.revenue_goal = "100".into();
        } else if preset == "connect" {
            cfg.source
                .insert("GitHub Activity".into(), "torvalds".into());
            cfg.source
                .insert("LeetCode Stats".into(), "leetcode".into());
        }
        cfg.save(&folder.join("VelaDock").join("settings.json"))?;
        let status = Command::new(env::current_exe()?.with_file_name("vela.exe"))
            .env("LOCALAPPDATA", &folder)
            .status()?;
        if !status.success() || folder.join("VelaDock").join("failure.log").exists() {
            return Err(format!("Sample failed: {status}").into());
        }
        fs::remove_dir_all(folder)?;
        Ok(())
    }
    pub fn catalog(report: &mut String, panels: bool) -> Result<(), Box<dyn std::error::Error>> {
        use veladock::{GROUPS, THEMES};
        if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
            return Err("Close the running dock first.".into());
        }
        let folder = env::temp_dir().join(format!("vela-catalog-{}", std::process::id()));
        fs::create_dir(&folder)?;
        let path = folder.join("VelaDock").join("settings.json");
        let local = folder.join("sample.json");
        fs::write(
            &local,
            r#"{"title":"QA","value":"15%","points":[1,2,3,1,5,7],"rows":["Sample"]}"#,
        )?;
        let initial = state();
        let area = work_area()?;
        let all = GROUPS
            .iter()
            .flat_map(|(_, ids)| ids.iter().copied())
            .collect::<Vec<_>>();
        if all.len() != 126 {
            return Err("Check the catalogue count.".into());
        }
        let group = if panels { 1 } else { 3 };
        for binary in ["vela.exe", "vela32.exe"] {
            let mut count = 0;
            let mut menus = 0;
            for (i, items) in all.chunks(group).enumerate() {
                let mut cfg = Settings {
                    english: binary == "vela32.exe",
                    layout: items.iter().map(|s| String::from(*s)).collect(),
                    top: i % 2 == 0,
                    mode: 0,
                    theme: i % THEMES.len(),
                    size: i % 3,
                    track: false,
                    ..Default::default()
                };
                if panels {
                    cfg.style.names = false;
                    cfg.style.previews = false;
                    cfg.apps.zoom = 0;
                    cfg.apps.windows_pins = false;
                    if items[0] == "Apps" {
                        cfg.style.start = false;
                        cfg.pins.push(r"C:\Windows\System32\notepad.exe".into());
                    }
                }
                unsafe {
                    SetCursorPos(220, 295)?;
                }
                for id in items {
                    cfg.source
                        .insert((*id).into(), local.to_string_lossy().into_owned());
                }
                cfg.save(&path)?;
                let mut app = TestApp(
                    Command::new(env::current_exe()?.with_file_name(binary))
                        .env("LOCALAPPDATA", &folder)
                        .spawn()?,
                );
                let pid = app.0.id();
                wait("dock startup", || window(pid).is_some_and(visible))
                    .map_err(|e| format!("{binary} {items:?} {e}"))?;
                let h = window(pid).ok_or("No window")?;
                sleep(Duration::from_millis(if panels { 650 } else { 1250 }));
                let mut rect = RECT::default();
                unsafe {
                    GetWindowRect(h, &mut rect)?;
                    let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(h);
                    if dpi == 0
                        || !visible(h)
                        || (rect.top < GetSystemMetrics(SM_CYSCREEN) / 2) != cfg.top
                        || (rect.bottom - rect.top - [48, 60, 74][cfg.size] * dpi as i32 / 96).abs()
                            > 1
                        || SendMessageTimeoutW(
                            h,
                            WM_NULL,
                            WPARAM(0),
                            LPARAM(0),
                            SMTO_ABORTIFHUNG,
                            3000,
                            None,
                        )
                        .0 == 0
                    {
                        return Err(format!(
                            "{binary} {items:?} not responsive or unexpected dimensions {rect:?}"
                        )
                        .into());
                    }
                }
                if panels {
                    menus += usize::from(
                        gallery::panel(h, items[0], cfg.height() as i32)
                            .map_err(|e| format!("{binary} {items:?} {e}"))?,
                    );
                }
                unsafe {
                    PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                }
                wait("exit", || app.0.try_wait().ok().flatten().is_some())?;
                if !app.0.wait()?.success()
                    || path.with_file_name("failure.log").exists()
                    || cfg.layout != Settings::load(&path)?.layout
                {
                    return Err(format!("{binary} {items:?} failed").into());
                }
                count += items.len();
                println!("{binary}   {count}/{}   {items:?}", all.len());
            }
            wait("desktop restore", || {
                state() == initial && work_area().ok() == Some(area)
            })?;
            report.push_str(&format!(
                "{binary}   {}   {count} widgets / {} layouts / {} themes / 3 sizes   OK\n",
                if binary == "vela32.exe" { "EN" } else { "RU" },
                all.chunks(group).len(),
                THEMES.len()
            ));
            if panels {
                report.push_str(&format!(
                    "  {} cards / {menus} context menus opened and dismissed   OK\n",
                    count - menus
                ));
            }
        }
        fs::remove_dir_all(folder)?;
        Ok(())
    }
    fn bounds(h: HWND) -> io::Result<RECT> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r)? }
        Ok(r)
    }
    // Hover hints temporarily extend the dock's HWND to the entire monitor width.
    fn click_bar(h: HWND, x: i32, y: i32) -> io::Result<()> {
        unsafe {
            SetCursorPos(220, 295)?;
        }
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h) } as i32;
        wait("closed hint", || {
            bounds(h).is_ok_and(|r| (r.bottom - r.top - 60 * dpi / 96).abs() <= 1)
        })?;
        click(h, x, y)
    }
    fn click(h: HWND, x: i32, y: i32) -> io::Result<()> {
        click_button(h, x, y, false)
    }
    fn click_button(h: HWND, x: i32, y: i32, secondary: bool) -> io::Result<()> {
        let rect = bounds(h)?;
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h) } as i32;
        let pt = POINT {
            x: rect.left + x * dpi / 96,
            y: rect.top + y * dpi / 96,
        };
        unsafe {
            SetCursorPos(pt.x, pt.y)?;
        }
        sleep(Duration::from_millis(150));
        click_positioned(h, pt, secondary)
    }
    fn click_positioned(h: HWND, pt: POINT, secondary: bool) -> io::Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        unsafe {
            wait("test target unobscured", || {
                WindowFromPoint(pt) == h || !IsWindow(Some(h)).as_bool()
            })?;
            let mut current = POINT::default();
            GetCursorPos(&mut current)?;
            if current.x != pt.x || current.y != pt.y || WindowFromPoint(current) != h {
                return Err(io::Error::other("Test target moved or obscured"));
            }
            let buttons = if secondary {
                [MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP]
            } else {
                [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]
            };
            let events = buttons.map(|flags| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
            if SendInput(&events, size_of::<INPUT>() as i32) != 2 {
                return Err(io::Error::last_os_error());
            }
        }
        sleep(Duration::from_millis(220));
        Ok(())
    }
    pub fn quick_test(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        use veladock::quick::{AWAKE, DISPLAY};
        use windows::Win32::{System::Power::*, UI::HiDpi::GetDpiForWindow};
        let mask = (ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED).0;
        let awake = || -> windows::core::Result<u32> {
            let mut flags = 0u32;
            unsafe {
                CallNtPowerInformation(
                    SystemExecutionState,
                    None,
                    0,
                    Some((&raw mut flags).cast()),
                    size_of::<u32>() as u32,
                )
                .ok()?;
            }
            Ok(flags & mask)
        };
        if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
            return Err("Close VelaDock first".into());
        }
        wait("no other wake requests", || awake().ok() == Some(0))?;
        let dir = env::temp_dir().join(format!("vela-buttons-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let mut cfg = Settings {
            layout: vec!["Quick Toggles".into()],
            mode: 2,
            track: false,
            ..Default::default()
        };
        cfg.switches.fill(false);
        cfg.switches[AWAKE] = true;
        cfg.switches[DISPLAY] = true;
        cfg.save(&dir.join("VelaDock/settings.json"))?;
        for name in ["vela.exe", "vela32.exe"] {
            let mut app = TestApp(
                Command::new(env::current_exe()?.with_file_name(name))
                    .env("LOCALAPPDATA", &dir)
                    .spawn()?,
            );
            wait("button dock", || window(app.0.id()).is_some_and(visible))?;
            let h = window(app.0.id()).ok_or("Missing dock")?;
            sleep(Duration::from_millis(850));
            for expected in [mask, 0, mask] {
                click_bar(h, 22, 30)?;
                wait("execution state", || awake().ok() == Some(expected))?;
                sleep(Duration::from_millis(310));
            }
            click_bar(h, 57, 30)?;
            wait("display shortcut", || unsafe {
                let mut r = RECT::default();
                GetWindowRect(h, &mut r).is_ok()
                    && (277..=288)
                        .contains(&((r.bottom - r.top) * 96 / GetDpiForWindow(h).max(1) as i32))
            })?;
            unsafe {
                PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            wait("dock exit", || app.0.try_wait().ok().flatten().is_some())?;
            wait("wake lock released", || awake().ok() == Some(0))?;
            report.push_str(&format!(
                "{name}   PC + display on/off/on, picker, release at exit   OK\n"
            ));
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    // Requires an isolated virtual cable from the guest speaker to its microphone.
    pub fn talk_test(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        use windows::Win32::{Media::Speech::*, System::Com::*};
        if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
            return Err("Close VelaDock first".into());
        }
        let voice: ISpVoice = unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?
        };
        let dir = env::temp_dir().join(format!("vela-talk-{}", std::process::id()));
        fs::create_dir(&dir)?;
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        fn keys(down: bool) -> io::Result<()> {
            let codes = if down {
                [VK_MENU, VK_SPACE]
            } else {
                [VK_SPACE, VK_MENU]
            };
            let input = codes.map(|key| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        dwFlags: if down {
                            KEYBD_EVENT_FLAGS(0)
                        } else {
                            KEYEVENTF_KEYUP
                        },
                        ..Default::default()
                    },
                },
            });
            if unsafe { SendInput(&input, size_of::<INPUT>() as i32) } != 2 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
        let config = dir.join("VelaDock/settings.json");
        report.push_str("SAPI -> virtual cable -> Windows Speech Recognition\n");
        for (binary, hold) in [("vela.exe", false), ("vela32.exe", true)] {
            Settings {
                layout: vec!["Talk".into(), "Clock".into()],
                talk_key: hold,
                mode: 0,
                track: false,
                ..Default::default()
            }
            .save(&config)?;
            let mut app = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &dir)
                    .spawn()?,
            );
            let pid = app.0.id();
            wait("Talk window", || window(pid).is_some_and(visible))?;
            let h = window(pid).ok_or("No window")?;
            sleep(Duration::from_secs(1));
            let speak = |phrase| -> Result<(), Box<dyn std::error::Error>> {
                if hold {
                    keys(true)?;
                } else {
                    click_bar(h, 49, 30)?;
                }
                sleep(Duration::from_millis(2000));
                let said = unsafe { voice.Speak(phrase, 0, None) };
                if hold {
                    sleep(Duration::from_millis(450));
                    keys(false)?;
                }
                said?;
                Ok(())
            };
            speak(w!("dock to the top"))?;
            wait("spoken command", || {
                Settings::load(&config).is_ok_and(|cfg| cfg.top)
            })?;
            let saved = Instant::now();
            wait("dock at the top", || {
                let mut r = RECT::default();
                unsafe {
                    GetWindowRect(h, &mut r).is_ok()
                        && (0..=100).contains(&r.top)
                        && r.bottom - r.top <= 120
                        && visible(h)
                }
            })?;
            report.push_str(&format!(
                "{binary}   {}  dock at top after save +{} ms   OK\n",
                if hold { "Alt+Space" } else { "click" },
                saved.elapsed().as_millis()
            ));
            sleep(Duration::from_millis(750));
            speak(w!("large icons"))?;
            wait("spoken icon size", || {
                Settings::load(&config).is_ok_and(|cfg| cfg.top && cfg.apps.icon_size == 2)
            })?;
            report.push_str("  large icons saved   OK\n");
            unsafe {
                PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            wait("exit", || app.0.try_wait().ok().flatten().is_some())?;
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    // Run only with a virtual null input. Never point this test at a physical microphone.
    pub fn record_test(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
            return Err("Close VelaDock first".into());
        }
        let folder = env::temp_dir().join(format!("vela-record-{}", std::process::id()));
        fs::create_dir(&folder)?;
        let dir = veladock::known_folder(&FOLDERID_Documents)?.join("Sound Recordings");
        let cfg = Settings {
            layout: vec!["Recorder".into()],
            mode: 0,
            track: false,
            ..Default::default()
        };
        cfg.save(&folder.join("VelaDock/settings.json"))?;
        for binary in ["vela.exe", "vela32.exe"] {
            let mut app = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &folder)
                    .spawn()?,
            );
            let pid = app.0.id();
            wait("recorder", || window(pid).is_some_and(visible))?;
            let h = window(pid).ok_or("No window")?;
            let find = || {
                dir.read_dir()
                    .ok()?
                    .flatten()
                    .find(|f| {
                        let n = f.file_name();
                        let n = n.to_string_lossy();
                        n.starts_with("VelaDock-") && n.ends_with(&format!("-{pid}.wav"))
                    })
                    .map(|f| f.path())
            };
            if find().is_some() {
                return Err("Pre-existing test recording".into());
            }
            sleep(Duration::from_millis(650));
            click_bar(h, 34, 30)?;
            wait("WASAPI packets", || {
                find()
                    .and_then(|p| p.metadata().ok())
                    .is_some_and(|m| m.len() > 48044)
            })?;
            let path = find().ok_or("No created memo")?;
            if binary == "vela.exe" {
                click_bar(h, 34, 30)?;
            }
            unsafe {
                PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            wait("finalize recording", || {
                app.0.try_wait().ok().flatten().is_some()
            })?;
            let data = fs::read(&path)?;
            if data.len() < 48044
                || data.len() > 2_000_000
                || data[..44] != veladock::wave::header(24000, (data.len() - 44) as u32)
            {
                return Err("Invalid WAV file".into());
            }
            fs::remove_file(path)?;
            report.push_str(&format!(
                "{binary}   WASAPI -> {} bytes PCM16, {}   OK\n",
                data.len() - 44,
                if binary == "vela.exe" {
                    "stop"
                } else {
                    "close"
                }
            ));
        }
        fs::remove_dir_all(folder)?;
        Ok(())
    }
    pub fn audio_test(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        use windows::{
            Media::{
                Control::GlobalSystemMediaTransportControlsSessionManager as Sessions,
                Playback::MediaPlaybackState,
            },
            Win32::{
                Media::Audio::{Endpoints::*, *},
                System::Com::*,
            },
        };
        if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
            return Err("Close the running dock first.".into());
        }
        let (player, list) = super::media::playing()?;
        let session = player.PlaybackSession()?;
        let manager = Sessions::RequestAsync()?.join()?;
        let owns_session = || {
            manager
                .GetCurrentSession()
                .and_then(|s| s.TryGetMediaPropertiesAsync()?.join()?.Artist())
                .is_ok_and(|a| a == "VelaDock QA")
        };
        wait("QA media ownership", owns_session)?;
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        struct Restore {
            speakers: IAudioEndpointVolume,
            mic: IAudioEndpointVolume,
            volume: f32,
            muted: bool,
            input: bool,
            cursor: POINT,
        }
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    let _ = self
                        .speakers
                        .SetMasterVolumeLevelScalar(self.volume, std::ptr::null());
                    let _ = self.speakers.SetMute(self.muted, std::ptr::null());
                    let _ = self.mic.SetMute(self.input, std::ptr::null());
                    let _ = SetCursorPos(self.cursor.x, self.cursor.y);
                }
            }
        }
        let sound = unsafe {
            let speakers: IAudioEndpointVolume = devices
                .GetDefaultAudioEndpoint(eRender, eMultimedia)?
                .Activate(CLSCTX_ALL, None)?;
            let mic: IAudioEndpointVolume = devices
                .GetDefaultAudioEndpoint(eCapture, eMultimedia)?
                .Activate(CLSCTX_ALL, None)?;
            let mut cursor = POINT::default();
            GetCursorPos(&mut cursor)?;
            Restore {
                volume: speakers.GetMasterVolumeLevelScalar()?,
                muted: speakers.GetMute()?.as_bool(),
                input: mic.GetMute()?.as_bool(),
                speakers,
                mic,
                cursor,
            }
        };
        let folder = env::temp_dir().join(format!("vela-audio-{}", std::process::id()));
        fs::create_dir(&folder)?;
        let cfg = Settings {
            mode: 0,
            track: false,
            layout: [
                "Audio Output",
                "Microphone",
                "Now Playing Mini",
                "Now Playing Bar",
            ]
            .map(String::from)
            .to_vec(),
            ..Default::default()
        };
        cfg.save(&folder.join("VelaDock/settings.json"))?;
        report.push_str("Windows Core Audio + MediaPlayer (silent playlist)\n");
        for binary in ["vela.exe", "vela32.exe"] {
            let mut app = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &folder)
                    .spawn()?,
            );
            let pid = app.0.id();
            wait("dock", || window(pid).is_some_and(visible))?;
            let h = window(pid).ok_or("Launch failed")?;
            wait("playing", || {
                session.PlaybackState().ok() == Some(MediaPlaybackState::Playing)
            })?;
            sleep(Duration::from_secs(2));
            if !owns_session() {
                return Err("QA session no longer active".into());
            }
            let (x, target) = if unsafe { sound.speakers.GetMasterVolumeLevelScalar()? } > 0.5 {
                (52, 0.25)
            } else {
                (126, 0.75)
            };
            click_bar(h, x, 45)?;
            wait("volume", || unsafe {
                sound
                    .speakers
                    .GetMasterVolumeLevelScalar()
                    .is_ok_and(|v| (v - target).abs() < 0.03)
            })?;
            for (endpoint, x, label) in
                [(&sound.speakers, 261, "speaker"), (&sound.mic, 205, "mic")]
            {
                let initial = unsafe { endpoint.GetMute()?.as_bool() };
                for on in [!initial, initial] {
                    click_bar(h, x, 30)?;
                    wait(label, || unsafe {
                        endpoint.GetMute().is_ok_and(|v| v.as_bool() == on)
                    })?;
                }
            }
            report.push_str(&format!(
                "{binary}   volume, speaker and mic mute / restore   OK\n"
            ));
            for state in [MediaPlaybackState::Paused, MediaPlaybackState::Playing] {
                click_bar(h, 328, 30)?;
                wait("play/pause", || session.PlaybackState().ok() == Some(state))?;
            }
            let index = list.CurrentItemIndex()?;
            click_bar(h, 561, 30)?;
            wait("next track", || {
                list.CurrentItemIndex().ok() == Some((index + 1) % 3)
            })?;
            wait("new track playing", || {
                session.PlaybackState().ok() == Some(MediaPlaybackState::Playing)
            })?;
            sleep(Duration::from_secs(2));
            click_bar(h, 487, 41)?;
            wait("seek", || {
                session
                    .Position()
                    .is_ok_and(|v| (500_000_000..800_000_000).contains(&v.Duration))
            })?;
            report.push_str("   pause, play, next, seek via dock   OK\n");
            unsafe {
                PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
            }
            wait("close", || app.0.try_wait().ok().flatten().is_some())?;
            if !app.0.wait()?.success() {
                return Err("Unexpected player test exit".into());
            }
        }
        player.Close()?;
        fs::remove_dir_all(folder)?;
        Ok(())
    }
    fn resources(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
        use windows::{Win32::Storage::FileSystem::*, core::HSTRING};
        let name = HSTRING::from(path.as_os_str());
        unsafe {
            let mut icon = HICON::default();
            if ExtractIconExW(&name, 0, Some(&mut icon), None, 1) != 1 {
                return Err("Missing Explorer icon".into());
            }
            DestroyIcon(icon)?;
            let len = GetFileVersionInfoSizeW(&name, None);
            if len == 0 {
                return Err("Missing version resource".into());
            }
            let mut bytes = vec![0_u8; len as usize];
            GetFileVersionInfoW(&name, None, len, bytes.as_mut_ptr().cast())?;
            for (key, wanted) in [
                (w!(r"\StringFileInfo\040904b0\ProductName"), "VelaDock"),
                (
                    w!(r"\StringFileInfo\040904b0\FileVersion"),
                    env!("CARGO_PKG_VERSION"),
                ),
            ] {
                let mut data = std::ptr::null_mut();
                let mut n = 0;
                VerQueryValueW(bytes.as_ptr().cast(), key, &mut data, &mut n).ok()?;
                if data.is_null()
                    || n == 0
                    || String::from_utf16(std::slice::from_raw_parts(
                        data.cast::<u16>(),
                        n as usize - 1,
                    ))? != wanted
                {
                    return Err("Wrong product or file version".into());
                }
            }
        }
        Ok(())
    }
    pub fn install(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        use std::path::PathBuf;
        let installed =
            PathBuf::from(env::var("LOCALAPPDATA")?).join(r"Programs\VelaDock\VelaDock.exe");
        let link = PathBuf::from(env::var("APPDATA")?)
            .join(r"Microsoft\Windows\Start Menu\Programs\VelaDock.lnk");
        let key = r"Software\Nezeronxer\VelaDock";
        let root = RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        if installed.exists()
            || link.exists()
            || root.open_subkey(key).is_ok()
            || unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok()
        {
            return Err("Use a clean disposable guest without an existing installation.".into());
        }
        let folder = env::temp_dir().join(format!("vela-msi-{}", std::process::id()));
        fs::create_dir(&folder)?;
        let path = folder.join("VelaDock").join("settings.json");
        let cfg = Settings {
            notebook: vec!["MSI persistence".into()],
            mode: 0,
            track: false,
            ..Default::default()
        };
        cfg.save(&path)?;
        for file in ["vela.msi", "vela32.msi"] {
            let source = env::current_exe()?.with_file_name(file);
            let exec = |verb: &str| -> io::Result<()> {
                let log = folder.join(format!("{file}-{}.log", &verb[1..]));
                let result = Command::new("msiexec.exe")
                    .arg(verb)
                    .arg(&source)
                    .args(["/qn", "/norestart", "/L*v"])
                    .arg(log)
                    .status()?;
                if !result.success() {
                    return Err(io::Error::other(format!("{verb} {file} {result}")));
                }
                Ok(())
            };
            exec("/i")?;
            let check = || -> Result<(), Box<dyn std::error::Error>> {
                if fs::read(&installed)? != fs::read(source.with_extension("exe"))?
                    || !link.is_file()
                {
                    return Err("Executable or shortcut mismatch".into());
                }
                let version: String = root.open_subkey(key)?.get_value("Installed")?;
                if version != env!("CARGO_PKG_VERSION") {
                    return Err("MSI version mismatch".into());
                }
                resources(&installed)?;
                let mut app = TestApp(
                    Command::new(&installed)
                        .env("LOCALAPPDATA", &folder)
                        .spawn()?,
                );
                wait("installed dock", || window(app.0.id()).is_some_and(visible))?;
                let h = window(app.0.id()).ok_or("Missing window")?;
                sleep(Duration::from_secs(1));
                unsafe {
                    PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                }
                wait("MSI exit", || app.0.try_wait().ok().flatten().is_some())?;
                if !app.0.wait()?.success() {
                    return Err("Installed application failed".into());
                }
                Ok(())
            };
            let result = check();
            exec("/x")?;
            result?;
            if installed.exists()
                || link.exists()
                || root
                    .open_subkey(key)
                    .is_ok_and(|k| k.get_value::<String, _>("Installed").is_ok())
                || Settings::load(&path)?.notebook != cfg.notebook
            {
                return Err("Uninstall left files or lost settings".into());
            }
            report.push_str(&format!(
                "{file}   install, binary, link, icon, version, start, uninstall, profile   OK\n"
            ));
        }
        fs::remove_dir_all(folder)?;
        Ok(())
    }
    fn measure(app: &Child, launch_ms: u128) -> windows::core::Result<String> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::System::{ProcessStatus::*, Threading::GetProcessTimes};
        let handle = HANDLE(app.as_raw_handle());
        let ticks = || -> windows::core::Result<u64> {
            let (mut start, mut end, mut kernel, mut user) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            unsafe {
                GetProcessTimes(handle, &mut start, &mut end, &mut kernel, &mut user)?;
            }
            let time =
                |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) + u64::from(t.dwLowDateTime);
            Ok(time(user) + time(kernel))
        };
        sleep(Duration::from_secs(2));
        let started = Instant::now();
        let first = ticks()?;
        sleep(Duration::from_secs(5));
        let cpu = (ticks()? - first) as f64 / (100000. * started.elapsed().as_secs_f64());
        let mut m = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let len = m.cb;
        unsafe {
            GetProcessMemoryInfo(handle, &mut m, len)?;
        }
        let mem = m.WorkingSetSize as f64 / 1048576.;
        Ok(format!(
            "  {launch_ms} ms to visible / {mem:.1} MiB WS / {cpu:.2}% of one CPU\n"
        ))
    }
    // Only the dock we launched receives the messages. The guest remains logged in.
    fn session_message(h: HWND, message: u32, confirmed: bool) -> io::Result<()> {
        let mut reply = 0;
        let sent = unsafe {
            SendMessageTimeoutW(
                h,
                message,
                WPARAM(confirmed as usize),
                LPARAM(ENDSESSION_LOGOFF as isize),
                SMTO_ABORTIFHUNG,
                3000,
                Some(&mut reply),
            )
        };
        if sent.0 == 0 || (message == WM_QUERYENDSESSION && reply == 0) {
            return Err(io::Error::other("Dock did not accept the session message"));
        }
        Ok(())
    }

    pub fn run(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
        let version = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")?;
        let build: String = version.get_value("CurrentBuildNumber")?;
        let revision: u32 = version.get_value("UBR")?;
        let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let initial = state();
        let area = work_area()?;
        report.push_str(&format!("Windows {build}.{revision}    {sw} x {sh}\n"));
        if !initial.1 || unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
            return Err("Close VelaDock and show the Windows taskbar before testing.".into());
        }
        let folder = env::temp_dir().join(format!("vela-vm-{}", std::process::id()));
        fs::create_dir(&folder)?;
        let path = folder.join("VelaDock").join("settings.json");
        for binary in ["vela.exe", "vela32.exe"] {
            report.push_str(&format!("\n{binary}\n"));
            let program = env::current_exe()?.with_file_name(binary);
            let test = program.with_file_name(if binary == "vela.exe" {
                "unit.exe"
            } else {
                "unit32.exe"
            });
            let suite = Command::new(test)
                .env("LOCALAPPDATA", &folder)
                .arg("--test-threads=1")
                .output()?;
            let stdout = String::from_utf8_lossy(&suite.stdout);
            let summary = stdout
                .lines()
                .find(|s| s.starts_with("test result: "))
                .ok_or_else(|| {
                    format!(
                        "Unit test exit {} - {}",
                        suite.status,
                        stdout.lines().last().unwrap_or("no output")
                    )
                })?;
            report.push_str(&format!(
                "  {}\n",
                summary.split(';').take(2).collect::<Vec<_>>().join(",")
            ));
            if !suite.status.success() {
                let failures: Vec<_> = stdout.lines().filter(|s| s.ends_with("FAILED")).collect();
                return Err(format!("Unit tests {failures:?}").into());
            }
            let launch = || {
                Command::new(&program)
                    .env("LOCALAPPDATA", &folder)
                    .spawn()
                    .map(TestApp)
            };
            for (mode, ending) in [(1, false), (2, false), (1, true), (2, true)] {
                let crash = mode == 2 && !ending;
                let mut settings = Settings {
                    mode,
                    top: crash,
                    autohide: crash,
                    track: false,
                    notebook: vec!["VM • заметка".into()],
                    ..Default::default()
                };
                if crash {
                    settings.layout = vec!["Clock".into(), "Notes".into(), "Timer".into()];
                }
                settings.save(&path)?;
                unsafe {
                    SetCursorPos(sw / 2, if crash { 0 } else { sh / 2 })?;
                }
                let started = Instant::now();
                let mut app = launch()?;
                let pid = app.0.id();
                wait("dock startup", || window(pid).is_some_and(visible))?;
                let launch_ms = started.elapsed().as_millis();
                let h = window(pid).ok_or("Window disappeared")?;
                let active = (initial.0 | ABS_AUTOHIDE, mode != 2);
                wait("taskbar mode", || state() == active)?;
                let mut rect = RECT::default();
                unsafe {
                    GetWindowRect(h, &mut rect)?;
                }
                if rect.left < 0
                    || rect.right > sw
                    || rect.bottom > sh
                    || rect.top < 0
                    || (rect.top < sh / 2) != crash
                    || ((rect.left + rect.right) - sw).abs() > 2
                {
                    return Err(format!("Unexpected dock bounds {rect:?}").into());
                }
                if ending {
                    let marker = path.with_file_name(format!("guard-{pid}"));
                    // Explorer may briefly reshow an auto-hidden taskbar at the screen edge
                    // while handling the initial appbar request. Establish a stable baseline
                    // before sending the first session message.
                    let mut since = Instant::now();
                    wait("stable taskbar before logoff", || {
                        if state() != active {
                            since = Instant::now();
                            return false;
                        }
                        since.elapsed() >= Duration::from_millis(1100)
                    })?;
                    session_message(h, WM_QUERYENDSESSION, false)?;
                    session_message(h, WM_ENDSESSION, false)?;
                    for _ in 0..6 {
                        if state() != active || !marker.exists() || window(pid) != Some(h) {
                            return Err("Cancelled logoff changed the dock".into());
                        }
                        sleep(Duration::from_millis(50));
                    }
                    session_message(h, WM_QUERYENDSESSION, false)?;
                    session_message(h, WM_ENDSESSION, true)?;
                    // The OS may terminate both processes as soon as the handler returns.
                    let actual = state();
                    let active_marker = marker.exists();
                    if actual != initial || active_marker {
                        let msg = format!(
                            "Delayed recovery: initial={initial:?}, got {actual:?}, guard={active_marker}, hwnd={:?}",
                            window(pid)
                        );
                        sleep(Duration::from_millis(500));
                        return Err(format!(
                            "{msg} +500ms {:?} guard={} live={:?}",
                            state(),
                            marker.exists(),
                            window(pid)
                        )
                        .into());
                    }
                } else if crash {
                    unsafe {
                        SetCursorPos(sw / 2, sh / 2)?;
                    }
                    wait("autohide", || !visible(h))?;
                    unsafe {
                        SetCursorPos(sw / 2, 0)?;
                    }
                    wait("reveal", || visible(h))?;
                    report.push_str("  top / hidden taskbar / edge reveal    OK\n");
                    app.0.kill()?;
                } else {
                    let mut second = launch()?;
                    wait("single instance", || {
                        second
                            .0
                            .try_wait()
                            .is_ok_and(|s| s.is_some_and(|e| e.success()))
                    })?;
                    wait("work area reservation", || {
                        work_area().is_ok_and(|a| a.bottom <= rect.top + 2)
                    })?;
                    report.push_str("  bottom / single instance / work area    OK\n");
                    report.push_str(&measure(&app.0, launch_ms)?);
                    let cover = unsafe {
                        CreateWindowExW(
                            WS_EX_TOPMOST,
                            w!("STATIC"),
                            w!("VM fullscreen test"),
                            WS_POPUP | WS_VISIBLE,
                            0,
                            0,
                            sw,
                            sh,
                            None,
                            None,
                            None,
                            None,
                        )?
                    };
                    unsafe {
                        let _ = SetForegroundWindow(cover);
                    }
                    let hidden = wait(
                        "fullscreen",
                        || unsafe { GetForegroundWindow() == cover } && !visible(h),
                    );
                    unsafe {
                        DestroyWindow(cover)?;
                    }
                    hidden?;
                    wait("fullscreen return", || visible(h))?;
                    report.push_str("  fullscreen hide / return    OK\n");
                    unsafe {
                        PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
                    }
                }
                wait("process exit", || app.0.try_wait().ok().flatten().is_some())?;
                let status = app.0.wait()?;
                if status.success() == crash {
                    return Err(format!("Unexpected test app exit {status}").into());
                }
                wait("taskbar recovery", || {
                    state() == initial
                        && work_area().ok() == Some(area)
                        && !path.with_file_name(format!("guard-{pid}")).exists()
                })?;
                if path.with_file_name("failure.log").exists()
                    || Settings::load(&path)?.notebook != settings.notebook
                {
                    return Err("Profile or guard error".into());
                }
                report.push_str(if ending && mode == 1 {
                    "  logoff cancel / restore auto-hide    OK\n"
                } else if ending {
                    "  logoff cancel / restore hidden    OK\n"
                } else if crash {
                    "  crash recovery / profile    OK\n"
                } else {
                    "  normal exit / profile    OK\n"
                });
            }
        }
        // Windows can also put a D3D cache under the child's temporary LOCALAPPDATA.
        fs::remove_dir_all(folder)?;
        Ok(())
    }
}
