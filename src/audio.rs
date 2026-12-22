use std::ptr;
use veladock::i18n::tr;
use windows::{
    Win32::{Foundation::*, Media::Audio::*, System::Com::*},
    core::{GUID, HRESULT, HSTRING, IUnknown_Vtbl, Interface, PCWSTR, Result},
};

const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

pub struct Output {
    pub id: HSTRING,
    pub name: String,
    pub selected: bool,
}
pub struct Channel {
    pub pid: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    session: ISimpleAudioVolume,
}

impl Channel {
    pub fn gain(&mut self, level: f32) -> Result<()> {
        let value = level.clamp(0., 1.);
        unsafe {
            self.session.SetMasterVolume(value, ptr::null())?;
        }
        self.volume = value;
        Ok(())
    }
    pub fn toggle(&mut self) -> Result<()> {
        unsafe {
            self.session.SetMute(!self.muted, ptr::null())?;
        }
        self.muted = !self.muted;
        Ok(())
    }
}

pub fn name(device: &IMMDevice) -> Option<String> {
    let store = unsafe { device.OpenPropertyStore(STGM_READ).ok()? };
    crate::shell::apps::string_property(store, &FRIENDLY_NAME).map(|s| s.to_string_lossy())
}
fn identifier(device: &IMMDevice) -> Result<HSTRING> {
    unsafe {
        let raw = device.GetId()?;
        let id = raw.to_hstring();
        CoTaskMemFree(Some(raw.as_ptr().cast()));
        Ok(id)
    }
}
#[derive(Default)]
pub struct Mixer {
    pub outputs: Vec<Output>,
    pub channels: Vec<Channel>,
}
impl Mixer {
    pub fn read() -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let default = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let selected = identifier(&default)?;
            let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut outputs = Vec::new();
            for i in 0..all.GetCount()? {
                let Ok(device) = all.Item(i) else { continue };
                let Ok(id) = identifier(&device) else {
                    continue;
                };
                outputs.push(Output {
                    selected: id == selected,
                    id,
                    name: name(&device)
                        .unwrap_or_else(|| veladock::local_format!("Выход {}", "Output {}", i + 1)),
                });
            }
            let manager: IAudioSessionManager2 = default.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            let mut channels = Vec::new();
            for i in 0..sessions.GetCount()? {
                let Ok(control) = sessions.GetSession(i) else {
                    continue;
                };
                if control.GetState()? == AudioSessionStateExpired {
                    continue;
                }
                let session = control.cast::<ISimpleAudioVolume>()?;
                let metadata = control.cast::<IAudioSessionControl2>()?;
                let pid = metadata.GetProcessId().unwrap_or_default();
                let path = crate::shell::process_path(pid);
                let name = if metadata.IsSystemSoundsSession() == S_OK {
                    tr("Системные звуки").to_string()
                } else if let Some(s) = std::path::Path::new(&path).file_stem() {
                    s.to_string_lossy().to_string()
                } else {
                    veladock::local_format!("Процесс {pid}", "Process {pid}")
                };
                channels.push(Channel {
                    pid,
                    name,
                    volume: session.GetMasterVolume()?,
                    muted: session.GetMute()?.as_bool(),
                    session,
                });
            }
            channels.sort_by(|a, b| a.name.cmp(&b.name).then(a.pid.cmp(&b.pid)));
            Ok(Self { outputs, channels })
        }
    }
}

// Windows has no documented desktop setter. This IID fixes the IPolicyConfig layout.
// Only change media and console outputs, leaving the communications endpoint untouched.
#[repr(transparent)]
#[derive(Clone)]
struct Policy(windows::core::IUnknown);
unsafe impl Interface for Policy {
    type Vtable = PolicyTable;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
#[repr(C)]
struct PolicyTable {
    parent: IUnknown_Vtbl,
    unused: [usize; 10],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
pub fn select(id: &HSTRING) -> Result<()> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let console = identifier(&devices.GetDefaultAudioEndpoint(eRender, eConsole)?)?;
        let media = identifier(&devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?)?;
        let policy: Policy = CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_INPROC_SERVER,
        )?;
        let set = |device: &HSTRING, role| {
            (policy.vtable().set)(policy.as_raw(), PCWSTR(device.as_ptr()), role).ok()
        };
        set(id, eConsole)?;
        if let Err(e) = set(id, eMultimedia).and_then(|_| {
            if identifier(&devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?)? == *id {
                Ok(())
            } else {
                Err(windows::core::Error::from(E_FAIL))
            }
        }) {
            let _ = set(&console, eConsole);
            let _ = set(&media, eMultimedia);
            return Err(e);
        }
        Ok(())
    }
}
