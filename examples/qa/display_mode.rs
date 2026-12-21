//! Interactive test for a disposable x64 Windows desktop. Restores both Windows theme flags.
use super::*;
use windows::Win32::UI::{HiDpi::GetDpiForWindow, Magnification::*};

const KEYS: [&str; 2] = ["AppsUseLightTheme", "SystemUsesLightTheme"];
struct Restore(RegKey, [Option<u32>; 2]);
impl Drop for Restore {
    fn drop(&mut self) {
        for (name, value) in KEYS.into_iter().zip(self.1) {
            if let Some(v) = value {
                let _ = self.0.set_value(name, &v);
            } else {
                let _ = self.0.delete_value(name);
            }
        }
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("ImmersiveColorSet").as_ptr() as _),
                SMTO_ABORTIFHUNG,
                100,
                None,
            );
            let _ = MagUninitialize();
        }
    }
}
fn effect() -> Option<[f32; 25]> {
    let mut color = MAGCOLOREFFECT::default();
    unsafe { MagGetFullscreenColorEffect(&mut color) }
        .as_bool()
        .then_some(color.transform)
}
fn overlay() -> Option<HWND> {
    unsafe { FindWindowW(w!("VelaDock.Warm"), None) }
        .ok()
        .filter(|h| visible(*h))
}
pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() || overlay().is_some() {
        return Err("Close VelaDock first".into());
    }
    let key = RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        winreg::enums::KEY_READ | winreg::enums::KEY_SET_VALUE,
    )?;
    let initial = KEYS.map(|name| key.get_value::<u32, _>(name).ok());
    unsafe {
        MagInitialize().ok()?;
    }
    let restore = Restore(key, initial);
    let original = effect().ok_or("No display filter")?;
    if original
        .iter()
        .enumerate()
        .any(|(i, &v)| (v - f32::from(i % 6 == 0)).abs() > 0.0001)
    {
        return Err("Existing display correction".into());
    }
    let folder = env::temp_dir().join(format!("vela-color-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let cfg = Settings {
        mode: 2,
        track: false,
        layout: vec!["Brightness".into()],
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
        wait("brightness dock", || window(pid).is_some_and(visible))?;
        let h = window(pid).ok_or("missing dock")?;
        let height = || unsafe {
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_err() {
                return 0;
            }
            (r.bottom - r.top) * 96 / GetDpiForWindow(h).max(1) as i32
        };
        sleep(Duration::from_millis(920));
        click(h, 74, 15)?;
        wait("brightness card", || height() > 395)?;
        click(h, 69, 60)?;
        wait("display mode picker", || (277..288).contains(&height()))?;
        let check_mode = |x: i32, light: u32, warm: bool| -> io::Result<()> {
            click(h, x, 86)?;
            wait(if warm { "warm filter" } else { "normal colors" }, || {
                let ok = KEYS
                    .iter()
                    .all(|s| restore.0.get_value::<u32, _>(s).ok() == Some(light));
                let matrix = effect();
                let filter = if !warm {
                    matrix == Some(original) && overlay().is_none()
                } else if binary == "vela.exe" {
                    matrix.is_some_and(|m| m[6] < 0.95 && m[12] < m[6])
                } else {
                    overlay().is_some_and(|win| unsafe {
                        let mut owner = 0;
                        GetWindowThreadProcessId(win, Some(&mut owner));
                        let mut alpha = 0;
                        owner == pid
                            && GetLayeredWindowAttributes(win, None, Some(&mut alpha), None).is_ok()
                            && alpha > 0
                    })
                };
                ok && filter
            })
        };
        check_mode(62, 1, false)?;
        check_mode(274, 0, true)?;
        check_mode(169, 0, false)?;
        check_mode(274, 0, true)?;
        report.push_str(&format!("{binary}   day, night, dark, night   OK\n"));
        unsafe {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("night mode exit", || {
            app.0.try_wait().ok().flatten().is_some()
        })?;
        if !app.0.wait()?.success() {
            return Err("Unexpected exit".into());
        }
        wait("restore original color filter", || {
            effect() == Some(original) && overlay().is_none()
        })?;
        report.push_str("Click-through and filter removal   OK\n");
    }
    fs::remove_dir_all(folder)?;
    drop(restore);
    Ok(())
}
