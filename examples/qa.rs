//! Interactive smoke test for a disposable Windows VM. Only terminates its own child processes.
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
    if std::env::args().nth(1).as_deref() != Some("--vm-test") {
        eprintln!("Run qa.exe --vm-test in a disposable Windows VM with Explorer running.");
        std::process::exit(2);
    }
    let mut report = String::new();
    let result = vm::run(&mut report);
    if let Err(ref e) = result {
        report.push_str(&format!("\nFAIL  {e}"));
    }
    println!("{report}");
    let title = if result.is_ok() {
        w!("VelaDock - PASS")
    } else {
        w!("VelaDock - FAIL")
    };
    unsafe {
        MessageBoxW(None, &HSTRING::from(report), title, MB_OK | MB_TOPMOST);
    }
    if result.is_err() {
        std::process::exit(1)
    }
}

#[cfg(windows)]
mod vm {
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
            for crash in [false, true] {
                let mut settings = Settings {
                    mode: if crash { 2 } else { 1 },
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
                let mut app = launch()?;
                let pid = app.0.id();
                wait("dock startup", || window(pid).is_some_and(visible))?;
                let h = window(pid).ok_or("Window disappeared")?;
                wait("taskbar mode", || {
                    state() == (initial.0 | ABS_AUTOHIDE, !crash)
                })?;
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
                if crash {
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
                report.push_str(if crash {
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
