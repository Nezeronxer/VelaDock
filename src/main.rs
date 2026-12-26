#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod controls;
#[cfg(windows)]
mod cpu;
#[cfg(windows)]
mod display;
#[cfg(windows)]
mod graphics;
#[cfg(windows)]
mod metrics;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod notifications;
#[cfg(windows)]
mod radio;
#[cfg(windows)]
mod recorder;
#[cfg(windows)]
mod screen;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod voice;

#[cfg(not(windows))]
fn main() {
    eprintln!("VelaDock requires Windows 10 or 11.");
}

#[cfg(windows)]
fn main() {
    use windows::{
        Win32::{
            Foundation::*,
            System::{Com::*, LibraryLoader::*, Threading::*},
        },
        core::w,
    };
    // Delayed system imports must not resolve relative to a shortcut's working directory.
    if unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS)
    }
    .is_err()
    {
        std::process::exit(1);
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().map(String::as_str) == Some("--claude-status") {
        use std::io::{self, Write};
        match veladock::usage::claude_status(io::stdin().lock(), &shell::home()) {
            Ok(line) => {
                let _ = writeln!(io::stdout().lock(), "{line}");
            }
            Err(_) => std::process::exit(1),
        }
        return;
    }
    let guard = args.first().is_some_and(|s| s == "--guard");
    // The watchdog inherits this setting, including when it restarts.
    let eco = std::env::var_os("VELADOCK_LOW_MEMORY").is_some_and(|v| v == "1");
    let kib = match (eco, guard) {
        (true, true) => 220,
        (true, false) => 720,
        (false, true) => 512,
        (false, false) => 12 * 1024,
    };
    // A restrictive Windows job must not prevent taskbar recovery.
    if let Err(e) = shell::budget(kib * 1024) {
        eprintln!("Working set: {e}");
    }
    if guard {
        shell::watchdog(&args[1..]);
        return;
    }
    unsafe {
        let Ok(_lock) = CreateMutexW(None, false, w!("Local\\VelaDock.Desktop")) else {
            return;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let _ = std::fs::create_dir_all(shell::home());
    std::panic::set_hook(Box::new(|p| {
        let _ = std::fs::write(shell::home().join("failure.log"), p.to_string());
    }));
    if let Err(e) = app::run() {
        shell::show_error(&e.to_string());
    }
}
