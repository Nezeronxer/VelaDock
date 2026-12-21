use crate::shell;
use std::{
    ptr,
    sync::mpsc::{self, Receiver},
    time::Instant,
};
use sysinfo::{Components, Networks, ProcessRefreshKind, ProcessesToUpdate, System};
use windows::{
    Media::Control::*,
    Win32::{
        Devices::Display::*,
        Foundation::HWND,
        Graphics::Gdi::*,
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
    core::Result,
};
pub fn endpoint(mic: bool) -> Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices
            .GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eMultimedia)?
            .Activate(CLSCTX_ALL, None)
    }
}
pub fn mute(mic: bool) -> Result<()> {
    unsafe {
        let d = endpoint(mic)?;
        d.SetMute(!d.GetMute()?.as_bool(), ptr::null())
    }
}
pub fn volume(v: f32) -> Result<()> {
    unsafe {
        let d = endpoint(false)?;
        d.SetMasterVolumeLevelScalar(v.clamp(0., 1.), ptr::null())?;
        d.SetMute(false, ptr::null())
    }
}
pub fn brightness(h: HWND, value: Option<f32>) -> Option<f32> {
    unsafe {
        let m = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).ok()?;
        if !(1..=16).contains(&n) {
            return None;
        }
        let mut monitors = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(m, &mut monitors).ok()?;
        let mut result = None;
        for mon in &monitors {
            let (mut min, mut now, mut max) = (0, 0, 0);
            if GetMonitorBrightness(mon.hPhysicalMonitor, &mut min, &mut now, &mut max) != 0
                && max > min
            {
                if let Some(v) = value {
                    now = min + (v.clamp(0., 1.) * (max - min) as f32).round() as u32;
                    if SetMonitorBrightness(mon.hPhysicalMonitor, now) == 0 {
                        continue;
                    }
                }
                result = Some(now.saturating_sub(min) as f32 / (max - min) as f32);
            }
        }
        let _ = DestroyPhysicalMonitors(&monitors);
        result
    }
}
#[derive(Default, Clone)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub progress: f32,
    pub playing: bool,
}
fn song(m: &GlobalSystemMediaTransportControlsSessionManager) -> Result<Song> {
    let s = m.GetCurrentSession()?;
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let progress = s
        .GetTimelineProperties()
        .and_then(|t| Ok(t.Position()?.Duration as f32 / t.EndTime()?.Duration.max(1) as f32))
        .unwrap_or(0.)
        .clamp(0., 1.);
    Ok(Song {
        title: props.Title()?.to_string(),
        artist: props.Artist()?.to_string(),
        progress,
        playing: s.GetPlaybackInfo()?.PlaybackStatus()?
            == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing,
    })
}
#[derive(Default, Clone)]
pub struct Metrics {
    pub cpu: f32,
    pub ram: f32,
    pub temperature: Option<f32>,
    pub down: f32,
    pub up: f32,
    pub top_cpu: Vec<(String, f32)>,
    pub top_ram: Vec<(String, f32)>,
    pub volume: Option<f32>,
    pub muted: bool,
    pub mic_muted: Option<bool>,
    pub song: Song,
    pub power: Option<(u8, bool)>,
    pub history: Vec<f32>,
    pub incoming: Vec<f32>,
}
pub fn sample() -> Receiver<Metrics> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut net = Networks::new_with_refreshed_list();
        let mut sensors = Components::new_with_refreshed_list();
        let mut system = System::new();
        let media = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|op| op.join())
            .ok();
        let mut t = Instant::now();
        let mut m = Metrics::default();
        loop {
            system.refresh_cpu_usage();
            system.refresh_memory();
            system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            m.cpu = system.global_cpu_usage();
            m.ram = system.used_memory() as f32 * 100. / system.total_memory().max(1) as f32;
            let mut apps = std::collections::BTreeMap::<String, (f32, f32)>::new();
            for p in system.processes().values() {
                if p.pid().as_u32() == 0 {
                    continue;
                }
                let a = apps
                    .entry(p.name().to_string_lossy().into_owned())
                    .or_default();
                a.0 += p.cpu_usage() / system.cpus().len().max(1) as f32;
                a.1 += p.memory() as f32 / 1048576.;
            }
            m.top_cpu = apps.iter().map(|(k, v)| (k.clone(), v.0)).collect();
            m.top_ram = apps.into_iter().map(|(k, v)| (k, v.1)).collect();
            for v in [&mut m.top_cpu, &mut m.top_ram] {
                v.sort_by(|a, b| b.1.total_cmp(&a.1));
                v.truncate(3);
            }
            sensors.refresh(true);
            m.temperature = sensors
                .iter()
                .filter(|s| {
                    let l = s.label().to_lowercase();
                    l.contains("cpu") || l.contains("package") || l.contains("core")
                })
                .filter_map(|s| s.temperature())
                .max_by(f32::total_cmp);
            net.refresh(true);
            let dt = t.elapsed().as_secs_f32().max(0.1);
            t = Instant::now();
            m.down = net.iter().map(|(_, d)| d.received()).sum::<u64>() as f32 / dt;
            m.up = net.iter().map(|(_, d)| d.transmitted()).sum::<u64>() as f32 / dt;
            for (v, n) in [(&mut m.history, m.cpu), (&mut m.incoming, m.down)] {
                v.push(n);
                if v.len() > 60 {
                    v.remove(0);
                }
            }
            let d = endpoint(false).ok();
            unsafe {
                m.volume = d.as_ref().and_then(|d| d.GetMasterVolumeLevelScalar().ok());
                m.muted = d
                    .and_then(|d| d.GetMute().ok())
                    .is_some_and(|b| b.as_bool());
                m.mic_muted = endpoint(true)
                    .and_then(|d| d.GetMute())
                    .ok()
                    .map(|b| b.as_bool());
            }
            m.power = shell::battery();
            m.song = media
                .as_ref()
                .and_then(|x| song(x).ok())
                .unwrap_or_default();
            if tx.send(m.clone()).is_err() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
    rx
}
pub fn speed(v: f32) -> String {
    if v < 1024. {
        format!("{v:.0} B/s")
    } else if v < 1048576. {
        format!("{:.0} KB/s", v / 1024.)
    } else {
        format!("{:.1} MB/s", v / 1048576.)
    }
}
