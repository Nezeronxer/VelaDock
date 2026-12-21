use super::*;
use windows::Win32::Graphics::Gdi::*;

fn monitor(h: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }
}
fn info(screen: HMONITOR) -> windows::core::Result<MONITORINFO> {
    let mut i = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetMonitorInfoW(screen, &mut i).ok()?;
    }
    Ok(i)
}
fn rect(h: HWND) -> windows::core::Result<RECT> {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(h, &mut r)?;
    }
    Ok(r)
}

pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { GetSystemMetrics(SM_CMONITORS) != 2 || FindWindowW(None, w!("VelaDock")).is_ok() } {
        return Err("Requires two extended displays and a closed dock".into());
    }
    let taskbars = unsafe {
        [
            FindWindowW(w!("Shell_TrayWnd"), None)?,
            FindWindowW(w!("Shell_SecondaryTrayWnd"), None)?,
        ]
    };
    let monitors = taskbars.map(monitor);
    if monitors[0] == monitors[1] {
        return Err("Not extended".into());
    }
    let previous = taskbars.map(visible);
    let areas = [info(monitors[0])?.rcWork, info(monitors[1])?.rcWork];
    let folder = env::temp_dir().join(format!("vela-displays-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let file = folder.join("VelaDock/settings.json");
    let initial = state();
    for binary in ["vela.exe", "vela32.exe"] {
        for mode in [1, 2] {
            let mut cfg = Settings {
                layout: ["Todos", "Timer", "Clock"].map(String::from).to_vec(),
                todos: ["Primary", "Secondary"]
                    .into_iter()
                    .map(veladock::timer::Todo::new)
                    .collect(),
                mode: 2,
                track: false,
                ..Default::default()
            };
            cfg.style.display = mode;
            cfg.save(&file)?;
            unsafe { SetCursorPos(350, 425)? }
            let mut child = TestApp(
                Command::new(env::current_exe()?.with_file_name(binary))
                    .env("LOCALAPPDATA", &folder)
                    .spawn()?,
            );
            let pid = child.0.id();
            wait("initial display", || window(pid).is_some_and(visible))?;
            let root = window(pid).ok_or("No root")?;
            sleep(Duration::from_millis(950));
            if mode == 1 {
                let second = unsafe { FindWindowW(None, w!("VelaDock • 2"))? };
                let mut owner = 0;
                unsafe {
                    GetWindowThreadProcessId(second, Some(&mut owner));
                }
                if owner != pid || !visible(second) || monitor(root) == monitor(second) {
                    return Err("Missing second dock".into());
                }
                wait("two work areas", || {
                    [root, second].into_iter().all(|h| {
                        let Ok(i) = info(monitor(h)) else {
                            return false;
                        };
                        rect(h).is_ok_and(|r| {
                            r.top >= i.rcWork.bottom
                                && r.bottom <= i.rcMonitor.bottom
                                && i.rcMonitor.bottom - i.rcWork.bottom >= 60
                        })
                    })
                })?;
                wait("two hidden taskbars", || !taskbars.into_iter().any(visible))?;
                for (idx, view) in [second, root].into_iter().enumerate() {
                    click(view, 31, 29)?;
                    wait("shared tasks", || {
                        Settings::load(&file)
                            .is_ok_and(|s| s.todos.iter().filter(|t| t.done).count() == idx + 1)
                    })?;
                }
                click(second, 191, 28)?;
                wait("popup only at second dock", || {
                    rect(second).is_ok_and(|r| r.bottom - r.top > 300)
                        && rect(root).is_ok_and(|r| r.bottom - r.top < 160)
                })?;
                report.push_str(&format!(
                    "{binary}   two docks, shared tasks, popup, work areas   OK\n"
                ));
            } else {
                let here = monitor(root);
                let index = usize::from(monitors[0] == here);
                let dest = monitors[index];
                let screen = info(dest)?.rcMonitor;
                wait("keep other taskbar", || {
                    visible(taskbars[index]) && !visible(taskbars[1 - index])
                })?;
                unsafe {
                    SetCursorPos((screen.left + screen.right) / 2, screen.bottom - 1)?;
                }
                wait("follow pointer", || {
                    monitor(root) == dest
                        && visible(taskbars[1 - index])
                        && !visible(taskbars[index])
                })?;
                report.push_str(&format!("{binary}   follow pointer, other taskbar   OK\n"));
            }
            unsafe { PostMessageW(Some(root), WM_CLOSE, WPARAM(0), LPARAM(0))? }
            wait("exit", || child.0.try_wait().ok().flatten().is_some())?;
            if !child.0.wait()?.success() || file.with_file_name("failure.log").exists() {
                return Err("Display test crashed".into());
            }
            wait("restore desktop", || {
                state() == initial
                    && taskbars.map(visible) == previous
                    && monitors
                        .into_iter()
                        .enumerate()
                        .all(|(i, m)| info(m).is_ok_and(|v| v.rcWork == areas[i]))
            })?;
        }
    }
    fs::remove_dir_all(folder)?;
    Ok(())
}
