use crate::cpu::{cpu_load, cpu_times};
use crate::shell;
use std::{
    ptr,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver},
    },
    time::Instant,
};
use sysinfo::{Networks, ProcessRefreshKind, ProcessesToUpdate, System};
use windows::{
    Media::Control::*,
    Win32::{
        Media::Audio::{Endpoints::*, *},
        System::Com::*,
    },
    core::Result,
};
fn device(mic: bool) -> Result<IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eMultimedia)
    }
}
pub fn endpoint(mic: bool) -> Result<IAudioEndpointVolume> {
    unsafe { device(mic)?.Activate(CLSCTX_ALL, None) }
}
pub fn mute(mic: bool) -> Result<()> {
    unsafe {
        let d = endpoint(mic)?;
        d.SetMute(!d.GetMute()?.as_bool(), ptr::null())
    }
}
pub fn set_mute(mic: bool, mute: bool) -> Result<()> {
    unsafe { endpoint(mic)?.SetMute(mute, ptr::null()) }
}
pub fn step_volume(n: i8) -> Result<()> {
    let current = unsafe { endpoint(false)?.GetMasterVolumeLevelScalar()? };
    volume(current + f32::from(n) / 100.)
}
pub fn volume(v: f32) -> Result<()> {
    unsafe {
        let d = endpoint(false)?;
        d.SetMasterVolumeLevelScalar(v.clamp(0., 1.), ptr::null())?;
        d.SetMute(false, ptr::null())
    }
}
#[derive(Default, Clone)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub progress: f32,
    pub source: String,
    pub started: Option<Instant>,
    pub playing: bool,
    pub duration: u64,
    pub cover: Option<Arc<egui::ColorImage>>,
}
fn cover(
    props: &GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Arc<egui::ColorImage>> {
    use windows::Storage::Streams::DataReader;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let size = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mut loader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(32 << 20);
    loader.limits(limits);
    let img = loader.decode().ok()?.thumbnail(160, 160).to_rgba8();
    Some(Arc::new(egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as _, img.height() as _],
        &img,
    )))
}
fn song(m: &GlobalSystemMediaTransportControlsSessionManager, prev: &Song) -> Result<Song> {
    let s = m.GetCurrentSession()?;
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()?
        == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let (progress, duration) = s
        .GetTimelineProperties()
        .and_then(|t| {
            let start = t.StartTime()?.Duration;
            let duration = t.EndTime()?.Duration.saturating_sub(start).max(1);
            let mut pos = t.Position()?.Duration.saturating_sub(start);
            if playing && let Ok(last) = t.LastUpdatedTime() {
                let now = chrono::Utc::now()
                    .timestamp_millis()
                    .saturating_add(11644473600000)
                    .saturating_mul(10000);
                pos = pos.saturating_add(now.saturating_sub(last.UniversalTime).clamp(0, duration));
            }
            Ok((
                (pos as f32 / duration as f32).clamp(0., 1.),
                duration as u64 / 10_000_000,
            ))
        })
        .unwrap_or_default();
    let image = if title == prev.title && artist == prev.artist {
        prev.cover.clone()
    } else {
        cover(&props)
    };
    let started = if !playing {
        None
    } else if prev.title == title && prev.artist == artist && prev.playing {
        prev.started
    } else {
        Some(Instant::now())
    };
    Ok(Song {
        source: s.SourceAppUserModelId().unwrap_or_default().to_string(),
        started,
        title,
        artist,
        progress,
        playing,
        duration,
        cover: image,
    })
}
pub fn seek(pos: f32) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let change = || -> Result<bool> {
            let s = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?
                .join()?
                .GetCurrentSession()?;
            let t = s.GetTimelineProperties()?;
            let a = t.StartTime()?.Duration;
            let span = t.EndTime()?.Duration.saturating_sub(a);
            if span <= 0 {
                return Ok(false);
            }
            s.TryChangePlaybackPositionAsync(
                a.saturating_add((span as f64 * pos.clamp(0., 1.) as f64) as i64),
            )?
            .join()
        };
        let _ = change();
    });
}
#[derive(Default, Clone)]
pub struct Metrics {
    pub cpu: f32,
    pub ram: f32,
    pub sensors: crate::display::Sensors,
    pub heat: Vec<(Instant, f32)>,
    pub sampled: Option<Instant>,
    pub down: f32,
    pub up: f32,
    pub top_cpu: Vec<(String, f32)>,
    pub top_ram: Vec<(String, f32)>,
    pub output: String,
    pub volume: Option<f32>,
    pub muted: bool,
    pub mic_muted: Option<bool>,
    pub song: Song,
    pub power: Option<shell::Battery>,
    pub incoming: Vec<f32>,
    pub outgoing: Vec<f32>,
}
const TOP: u8 = 1;
const SENSORS: u8 = 2;
const MEDIA: u8 = 4;
const NET: u8 = 8;
const AUDIO: u8 = 16;
const STATS: u8 = 32;
pub fn demand(cfg: &veladock::Settings, gallery: bool) -> u8 {
    let mut mask = if gallery {
        TOP | SENSORS | NET | AUDIO | STATS
    } else {
        0
    };
    for id in &cfg.layout {
        mask |= match id.as_str() {
            "Top CPU" | "Top RAM" => TOP,
            "Temperature" => SENSORS | STATS,
            "CPU" | "RAM" | "System Stats" => STATS,
            "Network" => NET,
            "Quick Toggles" if cfg.switches[veladock::quick::MIC] => AUDIO,
            "Audio Output" | "Microphone" | "Recorder" | "Talk" => AUDIO,
            s if s.starts_with("Now Playing") => MEDIA,
            _ => 0,
        }
    }
    mask
}
pub fn sample(enabled: Arc<AtomicU8>) -> Receiver<Metrics> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut net = Networks::new();
        let mut sensor_time = None::<Instant>;
        let mut sensor = None::<Receiver<crate::display::Sensors>>;
        let mut detailed = None;
        let multiple_groups =
            unsafe { windows::Win32::System::Threading::GetActiveProcessorGroupCount() } > 1;
        let mut previous = None;
        let mut media = None;
        let mut t = Instant::now();
        let mut m = Metrics::default();
        loop {
            let mask = enabled.load(Ordering::Relaxed);
            if mask & STATS != 0 {
                use windows::Win32::System::SystemInformation::{
                    GlobalMemoryStatusEx, MEMORYSTATUSEX,
                };
                let mut info = MEMORYSTATUSEX {
                    dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                    ..Default::default()
                };
                if unsafe { GlobalMemoryStatusEx(&mut info) }.is_ok() {
                    m.ram = info.dwMemoryLoad as f32;
                }
                if !multiple_groups
                    && let Some(times) = cpu_times()
                    && let Some(before) = previous.replace(times)
                    && let Some(percent) = cpu_load(times, before)
                {
                    m.cpu = percent;
                }
            } else {
                previous = None;
            }
            if mask & TOP != 0 || (multiple_groups && mask & STATS != 0) {
                let system = detailed.get_or_insert_with(System::new);
                system.refresh_cpu_usage();
                if multiple_groups {
                    m.cpu = system.global_cpu_usage();
                }
            } else {
                detailed = None;
            }
            if let Some(system) = detailed.as_mut().filter(|_| mask & TOP != 0) {
                system.refresh_processes_specifics(
                    ProcessesToUpdate::All,
                    true,
                    ProcessRefreshKind::nothing().with_cpu().with_memory(),
                );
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
                    v.shrink_to_fit();
                }
            } else if !m.top_cpu.is_empty() {
                m.top_cpu.clear();
                m.top_ram.clear();
            }
            if let Some(rx) = &sensor
                && let Ok(value) = rx.try_recv()
            {
                if let Some((t, _)) = value.primary {
                    m.heat.push((Instant::now(), t));
                }
                m.heat.retain(|(at, _)| at.elapsed().as_secs() < 600);
                m.sensors = value;
                sensor = None;
            }
            if mask & SENSORS != 0
                && sensor.is_none()
                && sensor_time.is_none_or(|t| t.elapsed().as_secs() >= 12)
            {
                let (send, rx) = mpsc::channel();
                sensor = Some(rx);
                std::thread::spawn(move || unsafe {
                    if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                        let _ = send.send(crate::display::temperature());
                        CoUninitialize();
                    } else {
                        let _ = send.send(Default::default());
                    }
                });
                sensor_time = Some(Instant::now());
            }
            if mask & NET != 0 {
                net.refresh(true);
                let dt = t.elapsed().as_secs_f32().max(0.1);
                t = Instant::now();
                m.down = net.values().map(|d| d.received()).sum::<u64>() as f32 / dt;
                m.up = net.values().map(|d| d.transmitted()).sum::<u64>() as f32 / dt;
            }
            for (v, n) in [(&mut m.incoming, m.down), (&mut m.outgoing, m.up)] {
                v.push(n);
                if v.len() > 60 {
                    v.remove(0);
                }
            }
            if mask & AUDIO != 0 {
                let speaker = device(false).ok();
                m.output = speaker
                    .as_ref()
                    .and_then(crate::audio::name)
                    .unwrap_or_default();
                unsafe {
                    let d: Option<IAudioEndpointVolume> =
                        speaker.and_then(|s| s.Activate(CLSCTX_ALL, None).ok());
                    m.volume = d.as_ref().and_then(|d| d.GetMasterVolumeLevelScalar().ok());
                    m.muted = d
                        .and_then(|d| d.GetMute().ok())
                        .is_some_and(|b| b.as_bool());
                    m.mic_muted = endpoint(true)
                        .and_then(|d| d.GetMute())
                        .ok()
                        .map(|b| b.as_bool());
                }
            }
            m.power = shell::battery();
            if mask & MEDIA != 0 {
                if media.is_none() {
                    media = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                        .and_then(|op| op.join())
                        .ok()
                }
                m.song = media
                    .as_ref()
                    .and_then(|x| song(x, &m.song).ok())
                    .unwrap_or_default();
            } else {
                media = None;
                m.song = Song::default();
            }
            m.sampled = Some(Instant::now());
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
