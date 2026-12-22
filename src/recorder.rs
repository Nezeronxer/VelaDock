use std::{
    fs::{self, File},
    io::{Seek, Write},
    path::PathBuf,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use veladock::i18n::tr;
use windows::Win32::{Media::Audio::*, System::Com::*, UI::Shell::FOLDERID_Documents};

const RATE: u32 = 24000;
type Result<T> = std::result::Result<T, String>;

pub fn folder() -> Result<PathBuf> {
    veladock::known_folder(&FOLDERID_Documents)
        .map(|p| p.join("Sound Recordings"))
        .map_err(|e| e.to_string())
}

pub struct Recording {
    since: Instant,
    stop: mpsc::Sender<()>,
    worker: Option<JoinHandle<Result<PathBuf>>>,
}

impl Recording {
    pub fn start() -> Self {
        let (stop, rx) = mpsc::channel();
        let worker = thread::spawn(move || unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(|e| e.to_string())?;
            let result = record(rx).map_err(|e| e.to_string());
            CoUninitialize();
            result
        });
        Self {
            since: Instant::now(),
            stop,
            worker: Some(worker),
        }
    }
    pub fn elapsed(&self) -> u64 {
        self.since.elapsed().as_secs()
    }
    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(|h| h.is_finished())
    }
    pub fn stop(&mut self) -> Result<PathBuf> {
        let _ = self.stop.send(());
        self.worker
            .take()
            .ok_or(tr("Запись уже завершена"))?
            .join()
            .map_err(|_| tr("Не удалось закрыть запись"))?
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn record(stop: mpsc::Receiver<()>) -> std::result::Result<PathBuf, Box<dyn std::error::Error>> {
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let (client, stream) = unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = devices
            .GetDefaultAudioEndpoint(eCapture, eMultimedia)?
            .Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format,
            None,
        )?;
        let stream: IAudioCaptureClient = client.GetService()?;
        (client, stream)
    };
    let dir = folder()?;
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "VelaDock-{}-{}.wav",
        chrono::Local::now().format("%Y%m%d-%H%M%S-%3f"),
        std::process::id()
    ));
    let mut file = File::create_new(&path)?;
    let data = capture(&client, &stream, &stop, &mut file);
    let len = file.metadata()?.len().saturating_sub(44);
    if len == 0 {
        drop(file);
        let _ = fs::remove_file(&path);
        data?;
        return Err(tr("Нет данных от микрофона").into());
    }
    file.rewind()?;
    file.write_all(&veladock::wave::header(RATE, len as u32))?;
    file.sync_all()?;
    data?;
    Ok(path)
}

fn capture(
    client: &IAudioClient,
    stream: &IAudioCaptureClient,
    stop: &mpsc::Receiver<()>,
    file: &mut File,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    file.write_all(&veladock::wave::header(RATE, 0))?;
    let mut bytes = 0u32;
    unsafe {
        let frames_max = client.GetBufferSize()?;
        client.Start()?;
        loop {
            let stopping = !matches!(
                stop.recv_timeout(Duration::from_millis(25)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );
            if stopping {
                client.Stop()?;
            }
            while stream.GetNextPacketSize()? > 0 {
                let (mut p, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                stream.GetBuffer(&mut p, &mut frames, &mut flags, None, None)?;
                if frames == 0 {
                    break;
                }
                if frames > frames_max || frames > RATE || bytes > u32::MAX - 36 - frames * 2 {
                    stream.ReleaseBuffer(frames)?;
                    return Err(tr("Превышен размер записи WAV").into());
                }
                let n = frames as usize * 2;
                let wrote = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    file.write_all(&vec![0; n])
                } else if p.is_null() {
                    Err(std::io::Error::other(tr("Микрофон недоступен")))
                } else {
                    // WASAPI owns exactly this packet until ReleaseBuffer on this thread.
                    file.write_all(std::slice::from_raw_parts(p, n))
                };
                stream.ReleaseBuffer(frames)?;
                wrote?;
                bytes += frames * 2;
            }
            if stopping {
                break;
            }
        }
    }
    Ok(())
}
