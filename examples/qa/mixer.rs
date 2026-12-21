use super::*;
use windows::Win32::{Media::Audio::*, System::Com::*};
use windows::core::Interface;

fn id(d: IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let p = d.GetId()?;
        let text = p.to_string();
        CoTaskMemFree(Some(p.as_ptr().cast()));
        Ok(text?)
    }
}

fn own_volume(endpoint: &IMMDevice) -> windows::core::Result<Option<ISimpleAudioVolume>> {
    unsafe {
        let manager: IAudioSessionManager2 = endpoint.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut own = None;
        for i in 0..sessions.GetCount()? {
            let control = sessions.GetSession(i)?;
            if control.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let session = control.cast::<IAudioSessionControl2>()?;
            if session.GetProcessId()? == std::process::id() {
                own = Some(control.cast()?);
            } else if session.IsSystemSoundsSession() != S_OK {
                return Ok(None);
            }
        }
        Ok(own)
    }
}

pub fn check(report: &mut String) -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { FindWindowW(None, w!("VelaDock")) }.is_ok() {
        return Err("Close the running dock first.".into());
    }
    let (player, _list) = crate::media::playing()?;
    let api: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let selected = |role| unsafe { id(api.GetDefaultAudioEndpoint(eRender, role)?) };
    let ids = unsafe {
        let all = api.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        if all.GetCount()? != 2 {
            return Err("This test requires two virtual audio outputs".into());
        }
        [id(all.Item(0)?)?, id(all.Item(1)?)?]
    };
    let start = selected(eMultimedia)?;
    let communications = selected(eCommunications)?;
    if selected(eConsole)? != start || !ids.contains(&start) {
        return Err("Unexpected initial endpoint roles".into());
    }
    let first = usize::from(ids[1] == start);
    let folder = env::temp_dir().join(format!("vela-mixer-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let cfg = Settings {
        mode: 2,
        track: false,
        layout: vec!["Audio Output".into()],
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
        wait("mixer startup", || window(pid).is_some_and(visible))?;
        let h = window(pid).ok_or("No dock")?;
        let default = unsafe { api.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
        wait("isolated silent session", || {
            own_volume(&default).is_ok_and(|s| s.is_some())
        })?;
        sleep(Duration::from_millis(1400));
        click(h, 102, 16)?;
        sleep(Duration::from_millis(500));
        let session = own_volume(&default)?.ok_or("Another process is playing audio")?;
        let level = unsafe { session.GetMasterVolume()? };
        let muted = unsafe { session.GetMute()?.as_bool() };
        click(h, if level > 0.5 { 216 } else { 296 }, 244)?;
        wait("session gain", || unsafe {
            session
                .GetMasterVolume()
                .is_ok_and(|v| (v - level).abs() > 0.15)
        })?;
        for want in [!muted, muted] {
            click(h, 427, 244)?;
            wait("session mute", || unsafe {
                session.GetMute().is_ok_and(|m| m.as_bool() == want)
            })?;
        }
        unsafe {
            session.SetMasterVolume(level, std::ptr::null())?;
        }
        report.push_str(&format!("{binary}   per-app gain and mute   OK\n"));
        for index in [1 - first, first] {
            click(h, 73, 154 + 26 * index as i32)?;
            wait("default endpoint", || {
                [eConsole, eMultimedia]
                    .into_iter()
                    .all(|role| selected(role).is_ok_and(|s| s == ids[index]))
            })?;
            if selected(eCommunications)? != communications {
                return Err("Call endpoint changed".into());
            }
            sleep(Duration::from_millis(900));
        }
        unsafe {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?;
        }
        wait("mixer exit", || app.0.try_wait().ok().flatten().is_some())?;
        if !app.0.wait()?.success() {
            return Err("Mixer crashed".into());
        }
        report.push_str(&format!(
            "{binary}   two outputs, call device unchanged, restore   OK\n"
        ));
    }
    player.Close()?;
    fs::remove_dir_all(folder)?;
    Ok(())
}
