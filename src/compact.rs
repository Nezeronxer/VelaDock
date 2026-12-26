#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod cpu;
#[cfg(windows)]
#[path = "compact/dock.rs"]
mod dock;
#[cfg(windows)]
#[allow(dead_code)]
mod shell;

#[cfg(not(windows))]
fn main() {
    eprintln!("VelaDock Compact requires Windows 10 or 11.");
}

#[cfg(windows)]
const GUARD_BUDGET: usize = 1_600_000;

#[cfg(windows)]
fn budget(bytes: usize) -> windows::core::Result<()> {
    use windows::Win32::System::{Memory::*, Threading::GetCurrentProcess};
    unsafe {
        SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            128 * 1024,
            bytes,
            QUOTA_LIMITS_HARDWS_MAX_ENABLE,
        )
    }
}

#[cfg(windows)]
fn start_guard(bar: &mut shell::Taskbar) -> std::io::Result<()> {
    use std::{
        os::windows::io::AsRawHandle,
        time::{Duration, Instant},
    };
    use windows::Win32::{Foundation::HANDLE, System::Memory::*};
    let guard = bar.ensure_guard()?;
    let started = Instant::now();
    loop {
        if guard.try_wait()?.is_some() || started.elapsed() > Duration::from_secs(5) {
            return Err(std::io::Error::other(
                "Не удалось запустить восстановление панели с ограничением памяти",
            ));
        }
        let (mut min, mut max, mut flags) = (0, 0, 0);
        unsafe {
            GetProcessWorkingSetSizeEx(
                HANDLE(guard.as_raw_handle()),
                &mut min,
                &mut max,
                &mut flags,
            )
        }
        .ok()?;
        if flags & QUOTA_LIMITS_HARDWS_MAX_ENABLE.0 != 0 && max <= GUARD_BUDGET {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(windows)]
fn main() {
    use windows::Win32::System::LibraryLoader::*;
    let args: Vec<_> = std::env::args().skip(1).collect();
    let guard = args.first().is_some_and(|s| s == "--guard");
    // Leave room for the second Windows loader until its own cap is active.
    if budget(if guard { GUARD_BUDGET } else { 2_800_000 }).is_err()
        || unsafe {
            SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS)
        }
        .is_err()
    {
        std::process::exit(1);
    }
    if guard {
        shell::watchdog(&args[1..]);
    } else if let Err(e) = dock::run() {
        shell::show_error(&e.to_string());
    }
}
