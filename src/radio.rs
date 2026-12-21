use std::{
    ptr,
    sync::mpsc::{self, Receiver},
};
use windows::{
    Devices::Radios::*,
    Networking::{Connectivity::NetworkInformation, NetworkOperators::*},
    Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*, System::Com::*},
    core::{GUID, HSTRING, PCWSTR},
};

pub const SETTINGS: [&str; 4] = [
    "ms-settings:network-wifi",
    "ms-settings:bluetooth",
    "ms-settings:network-mobilehotspot",
    "ms-settings:network-airplanemode",
];
pub const LABELS: [&str; 4] = ["Wi-Fi", "Bluetooth", "Точка доступа", "В самолёте"];
type Result<T> = std::result::Result<T, String>;

#[derive(Clone)]
pub struct Profile {
    interface: GUID,
    pub name: String,
    pub quality: u32,
    pub connected: bool,
}
struct Client(HANDLE);
impl Drop for Client {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}
fn check(code: u32) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(code as _).to_string())
    }
}
impl Client {
    fn open() -> Result<Self> {
        let mut handle = HANDLE::default();
        unsafe {
            check(WlanOpenHandle(2, None, &mut 0, &mut handle))?;
        }
        Ok(Self(handle))
    }
    fn visible_profiles(&self) -> Result<Vec<Profile>> {
        let mut items = Vec::new();
        unsafe {
            let mut interfaces = ptr::null_mut();
            check(WlanEnumInterfaces(self.0, None, &mut interfaces))?;
            if interfaces.is_null() {
                return Ok(items);
            }
            let count = (*interfaces).dwNumberOfItems as usize;
            let list = ptr::addr_of!((*interfaces).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
            for n in 0..count {
                let id = (*list.add(n)).InterfaceGuid;
                let mut networks = ptr::null_mut();
                if WlanGetAvailableNetworkList(self.0, &id, 0, None, &mut networks) != 0
                    || networks.is_null()
                {
                    continue;
                }
                let count = (*networks).dwNumberOfItems as usize;
                let list = ptr::addr_of!((*networks).Network).cast::<WLAN_AVAILABLE_NETWORK>();
                for j in 0..count {
                    let p = &*list.add(j);
                    let name = &p.strProfileName;
                    let len = name.iter().position(|x| *x == 0).unwrap_or(name.len());
                    if len == 0 {
                        continue;
                    }
                    items.push(Profile {
                        interface: id,
                        name: String::from_utf16_lossy(&name[..len]),
                        quality: p.wlanSignalQuality.min(100),
                        connected: p.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    });
                }
                WlanFreeMemory(networks.cast());
            }
            WlanFreeMemory(interfaces.cast());
        }
        items.sort_by_key(|item| std::cmp::Reverse((item.connected, item.quality)));
        Ok(items)
    }
    fn switch(&self, p: &Profile) -> Result<()> {
        unsafe {
            if p.connected {
                return check(WlanDisconnect(self.0, &p.interface, None));
            }
            let name = HSTRING::from(&p.name);
            let params = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(name.as_ptr()),
                dot11BssType: dot11_BSS_type_any,
                ..Default::default()
            };
            check(WlanConnect(self.0, &p.interface, &params, None))
        }
    }
}

#[derive(Default)]
pub struct State {
    pub controls: Vec<(Radio, String, bool)>,
    pub profiles: Vec<Profile>,
    pub hotspot: Option<bool>,
    pub devices: Vec<(String, bool)>,
}
pub enum Action {
    Read,
    Change(Radio, bool),
    Join(Profile),
    Hotspot(bool),
}
fn hotspot() -> windows::core::Result<NetworkOperatorTetheringManager> {
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(
        &NetworkInformation::GetInternetConnectionProfile()?,
    )
}
fn devices() -> Vec<(String, bool)> {
    use windows::Devices::{Bluetooth::*, Enumeration::DeviceInformation};
    let mut names = std::collections::BTreeMap::new();
    let list =
        |q: windows::core::Result<HSTRING>| DeviceInformation::FindAllAsyncAqsFilter(&q?)?.join();
    for (paired, connected) in [
        (
            BluetoothDevice::GetDeviceSelectorFromPairingState(true),
            BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
                BluetoothConnectionStatus::Connected,
            ),
        ),
        (
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
            BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
                BluetoothConnectionStatus::Connected,
            ),
        ),
    ] {
        for (q, on) in [(paired, false), (connected, true)] {
            if let Ok(devices) = list(q) {
                for device in devices {
                    if let Ok(name) = device.Name()
                        && !name.is_empty()
                    {
                        *names.entry(name.to_string()).or_insert(false) |= on;
                    }
                }
            }
        }
    }
    let mut out: Vec<_> = names.into_iter().collect();
    out.sort_by_key(|(_, active)| !*active);
    out
}
fn status(tab: usize) -> Result<State> {
    let mut state = State::default();
    if tab < 2 {
        let kind = if tab == 0 {
            RadioKind::WiFi
        } else {
            RadioKind::Bluetooth
        };
        let all = Radio::GetRadiosAsync()
            .and_then(|op| op.join())
            .map_err(|e| e.to_string())?;
        for r in all {
            if r.Kind().ok() != Some(kind) {
                continue;
            }
            let active = match r.State() {
                Ok(RadioState::On) => true,
                Ok(RadioState::Off) => false,
                _ => continue,
            };
            let name = r
                .Name()
                .map(|s| s.to_string())
                .unwrap_or_else(|_| LABELS[tab].into());
            state.controls.push((r, name, active));
        }
        if tab == 0 {
            state.profiles = Client::open()
                .and_then(|client| client.visible_profiles())
                .unwrap_or_default();
        } else if state.controls.iter().any(|r| r.2) {
            state.devices = devices();
        }
    } else if tab == 2 {
        state.hotspot = match hotspot().and_then(|m| m.TetheringOperationalState()) {
            Ok(TetheringOperationalState::On) => Some(true),
            Ok(TetheringOperationalState::Off) => Some(false),
            _ => None,
        }
    }
    Ok(state)
}

pub fn start(tab: usize, action: Action) -> Receiver<Result<State>> {
    // Start the Windows permission request on the UI thread, then wait off the UI thread.
    let permission = matches!(action, Action::Change(..)).then(Radio::RequestAccessAsync);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let run = || -> Result<State> {
            let err = |e: windows::core::Error| e.to_string();
            match action {
                Action::Change(r, on) => {
                    let access = permission
                        .ok_or("Нет разрешения")?
                        .map_err(err)?
                        .join()
                        .map_err(err)?;
                    if access != RadioAccessStatus::Allowed {
                        return Err("Windows запретила переключение".into());
                    }
                    let value = if on { RadioState::On } else { RadioState::Off };
                    if r.SetStateAsync(value).map_err(err)?.join().map_err(err)?
                        != RadioAccessStatus::Allowed
                    {
                        return Err("Не удалось изменить состояние радиомодуля".into());
                    }
                }
                Action::Join(p) => {
                    Client::open()?.switch(&p)?;
                    std::thread::sleep(std::time::Duration::from_millis(1350));
                }
                Action::Hotspot(on) => {
                    let mgr = hotspot().map_err(err)?;
                    let result = if on {
                        mgr.StartTetheringAsync()
                    } else {
                        mgr.StopTetheringAsync()
                    }
                    .map_err(err)?
                    .join()
                    .map_err(err)?;
                    if result.Status().map_err(err)? != TetheringOperationStatus::Success {
                        return Err(format!(
                            "Точка доступа недоступна. {}",
                            result.AdditionalErrorMessage().map_err(err)?
                        ));
                    }
                }
                Action::Read => {}
            }
            status(tab)
        };
        let _ = tx.send(run());
    });
    rx
}
