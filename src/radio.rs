use std::{
    ptr,
    sync::mpsc::{self, Receiver},
};
use veladock::i18n::tr;
use veladock::quick::*;
use windows::{
    Devices::Radios::*,
    Networking::{Connectivity::NetworkInformation, NetworkOperators::*},
    Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*, System::Com::*},
    core::{GUID, HSTRING, PCWSTR},
};

pub const SETTINGS: [&str; LABELS.len()] = [
    "ms-settings:network-wifi",
    "ms-settings:bluetooth",
    "ms-settings:network-mobilehotspot",
    "ms-settings:network-airplanemode",
    "ms-settings:network-ethernet",
    "ms-settings:powersleep",
    "ms-settings:notifications",
    "ms-settings:devicesconnected",
    "ms-settings:sound",
    "ms-settings:privacy-webcam",
    "ms-settings:powersleep",
    "ms-settings:themes",
    "ms-settings:display",
];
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
pub struct Summary {
    pub wifi: Option<bool>,
    pub wireless: [Vec<(Radio, bool)>; 2],
    pub internet: bool,
    pub ethernet: Vec<(String, bool)>,
    pub hotspot: Option<bool>,
    pub usb: Vec<crate::shell::Removable>,
    pub icons: Option<bool>,
    pub camera: Option<bool>,
}
pub fn inspect(enabled: Buttons) -> Receiver<Summary> {
    use windows::Networking::Connectivity::NetworkConnectivityLevel as Level;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Summary {
            usb: crate::shell::Removable::list(),
            ..Default::default()
        };
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            let _ = tx.send(state);
            return;
        }
        if enabled[DESKTOP] {
            state.icons = crate::shell::desktop_icons(false).ok();
        }
        if enabled[CAMERA] {
            state.camera = crate::shell::camera_access();
        }
        if let Ok(radios) = Radio::GetRadiosAsync().and_then(|op| op.join()) {
            if cfg!(target_arch = "x86_64") {
                state.wifi = Some(false);
            }
            for radio in radios {
                let slot = match radio.Kind() {
                    Ok(RadioKind::WiFi) => {
                        state.wifi = Some(true);
                        WIFI
                    }
                    Ok(RadioKind::Bluetooth) => BLUETOOTH,
                    _ => continue,
                };
                if let Ok(s @ (RadioState::On | RadioState::Off)) = radio.State() {
                    state.wireless[slot].push((radio, s == RadioState::On));
                }
            }
        }
        if let Ok(profiles) = NetworkInformation::GetConnectionProfiles() {
            for p in profiles {
                let Ok(level) = p.GetNetworkConnectivityLevel() else {
                    continue;
                };
                if level == Level::None {
                    continue;
                }
                let online = level == Level::InternetAccess;
                match p.NetworkAdapter().and_then(|a| a.IanaInterfaceType()) {
                    Ok(6) => state.ethernet.push((
                        p.ProfileName()
                            .map_or_else(|_| "Ethernet".into(), |s| s.to_string()),
                        online,
                    )),
                    Ok(71) => {
                        state.internet |= online;
                        state.wifi = Some(true);
                    }
                    _ => {}
                }
            }
        }
        state.hotspot = status(HOTSPOT).ok().and_then(|s| s.hotspot);
        let _ = tx.send(state);
        unsafe { CoUninitialize() };
    });
    rx
}

#[derive(Default)]
pub struct State {
    pub controls: Vec<(Radio, String, bool)>,
    pub profiles: Vec<Profile>,
    pub hotspot: Option<bool>,
    pub devices: Vec<(String, bool, Option<u8>)>,
}
pub enum Action {
    Read,
    Change(Option<Radio>, bool),
    Join(Profile),
    Desktop(Option<bool>),
    Hotspot(bool),
}
fn hotspot() -> windows::core::Result<NetworkOperatorTetheringManager> {
    NetworkOperatorTetheringManager::CreateFromConnectionProfile(
        &NetworkInformation::GetInternetConnectionProfile()?,
    )
}
fn battery_level(id: &HSTRING) -> windows::core::Result<u8> {
    use windows::{
        Devices::Bluetooth::{BluetoothLEDevice, GenericAttributeProfile::*},
        Storage::Streams::DataReader,
    };
    let device = BluetoothLEDevice::FromIdAsync(id)?.join()?;
    let service = device
        .GetGattServicesForUuidAsync(GattServiceUuids::Battery()?)?
        .join()?
        .Services()?
        .GetAt(0)?;
    let characteristic = service
        .GetCharacteristicsForUuidAsync(GattCharacteristicUuids::BatteryLevel()?)?
        .join()?
        .Characteristics()?
        .GetAt(0)?;
    let result = characteristic.ReadValueAsync()?.join()?;
    DataReader::FromBuffer(&result.Value()?)?.ReadByte()
}

#[derive(Default)]
pub struct Batteries {
    pending: Option<Receiver<Result<State>>>,
    pub levels: Vec<(String, u8)>,
    pub next: u64,
}
impl Batteries {
    pub fn tick(&mut self, now: u64) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                state => {
                    self.levels = state
                        .ok()
                        .and_then(|s| s.ok())
                        .unwrap_or_default()
                        .devices
                        .into_iter()
                        .filter_map(|(n, _, b)| Some((n, b?)))
                        .collect();
                    self.pending = None;
                    self.next = now + 60;
                }
            }
        }
        if now >= self.next {
            self.pending = Some(start(1, Action::Read));
        }
    }
}
fn devices() -> Vec<(String, bool, Option<u8>)> {
    use windows::Devices::{Bluetooth::*, Enumeration::DeviceInformation};
    let mut names = std::collections::BTreeMap::new();
    let list =
        |q: windows::core::Result<HSTRING>| DeviceInformation::FindAllAsyncAqsFilter(&q?)?.join();
    for (ble, paired, connected) in [
        (
            false,
            BluetoothDevice::GetDeviceSelectorFromPairingState(true),
            BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
                BluetoothConnectionStatus::Connected,
            ),
        ),
        (
            true,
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
                        let entry = names.entry(name.to_string()).or_insert((false, None));
                        entry.0 |= on;
                        if ble
                            && on
                            && device
                                .Pairing()
                                .and_then(|p| p.IsPaired())
                                .unwrap_or_default()
                        {
                            entry.1 = device
                                .Id()
                                .and_then(|id| battery_level(&id))
                                .ok()
                                .filter(|v| *v <= 100);
                        }
                    }
                }
            }
        }
    }
    let mut out: Vec<_> = names.into_iter().map(|(n, (on, b))| (n, on, b)).collect();
    out.sort_by_key(|(_, active, _)| !*active);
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
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            let _ = tx.send(Err(tr("Не удалось подключиться к Windows").into()));
            return;
        }
        let run = || -> Result<State> {
            let err = |e: windows::core::Error| e.to_string();
            match action {
                Action::Change(r, on) => {
                    let access = permission
                        .ok_or(tr("Нет разрешения"))?
                        .map_err(err)?
                        .join()
                        .map_err(err)?;
                    if access != RadioAccessStatus::Allowed {
                        return Err(tr("Windows запретила переключение").into());
                    }
                    let r = if let Some(r) = r {
                        r
                    } else {
                        let mut state = status(tab)?;
                        if state.controls.len() != 1 {
                            return Err(tr("Выберите доступный адаптер в переключателях").into());
                        }
                        state.controls.remove(0).0
                    };
                    let value = if on { RadioState::On } else { RadioState::Off };
                    if r.SetStateAsync(value).map_err(err)?.join().map_err(err)?
                        != RadioAccessStatus::Allowed
                    {
                        return Err(tr("Не удалось изменить состояние радиомодуля").into());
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
                        return Err(veladock::local_format!(
                            "Точка доступа недоступна. {}",
                            "Hotspot unavailable. {}",
                            result.AdditionalErrorMessage().map_err(err)?
                        ));
                    }
                }
                Action::Desktop(desired) => {
                    if desired.is_none()
                        || desired != Some(crate::shell::desktop_icons(false).map_err(err)?)
                    {
                        crate::shell::desktop_icons(true)
                            .map_err(|_| tr("Проводник не переключил значки рабочего стола"))?;
                    }
                }
                Action::Read => {}
            }
            status(tab)
        };
        let _ = tx.send(run());
        unsafe { CoUninitialize() };
    });
    rx
}
