use std::sync::mpsc::{self, Receiver};
use veladock::i18n::tr;
use windows::{
    Win32::{
        Devices::Display::*,
        Foundation::HWND,
        Graphics::Gdi::*,
        System::{Com::*, Variant::VARIANT, Wmi::*},
        UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
    },
    core::{BSTR, PCWSTR, w},
};

// The magnification matrix is shared. Never replace a color correction set by another app.
use windows::Win32::UI::Magnification::*;
use windows::Win32::{Foundation::COLORREF, UI::WindowsAndMessaging::*};
pub enum Night {
    Filter {
        original: MAGCOLOREFFECT,
        warm: MAGCOLOREFFECT,
    },
    Tint(HWND),
}
impl Night {
    pub fn start() -> Result<Self, String> {
        let unavailable = tr("Тёплый фильтр недоступен на этом экране");
        unsafe {
            if cfg!(target_arch = "x86") {
                use windows::Win32::System::Threading::*;
                let mut wow = windows::core::BOOL::default();
                if IsWow64Process(GetCurrentProcess(), &mut wow).is_err() || wow.as_bool() {
                    return Self::tint().map_err(|_| unavailable.into());
                }
            }
            MagInitialize().ok().map_err(|_| unavailable)?;
            let mut original = MAGCOLOREFFECT::default();
            if !MagGetFullscreenColorEffect(&mut original).as_bool() {
                let _ = MagUninitialize();
                return Err(unavailable.into());
            }
            if original
                .transform
                .iter()
                .enumerate()
                .any(|(i, &v)| (v - f32::from(i % 6 == 0)).abs() > 0.0001)
            {
                let _ = MagUninitialize();
                return Err(tr("На экране уже используется цветовой фильтр").into());
            }
            let mut warm = original;
            warm.transform[6] = 0.86;
            warm.transform[12] = 0.67;
            if !MagSetFullscreenColorEffect(&warm).as_bool() {
                let _ = MagUninitialize();
                return Err(unavailable.into());
            }
            Ok(Self::Filter { original, warm })
        }
    }
    // Magnification does not support WOW64. DWM can blend a click-through warm tint.
    fn tint() -> windows::core::Result<Self> {
        use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        unsafe extern "system" fn message(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe {
                if msg == WM_DISPLAYCHANGE {
                    let _ = SetWindowPos(
                        h,
                        None,
                        GetSystemMetrics(SM_XVIRTUALSCREEN),
                        GetSystemMetrics(SM_YVIRTUALSCREEN),
                        GetSystemMetrics(SM_CXVIRTUALSCREEN),
                        GetSystemMetrics(SM_CYVIRTUALSCREEN),
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
                DefWindowProcW(h, msg, w, l)
            }
        }
        unsafe {
            let class = w!("VelaDock.Warm");
            let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.into();
            let brush = CreateSolidBrush(COLORREF(0x002D8AFF));
            if brush.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            let wc = WNDCLASSW {
                lpszClassName: class,
                hInstance: module,
                lpfnWndProc: Some(message),
                hbrBackground: brush,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                let e = windows::core::Error::from_thread();
                let _ = DeleteObject(brush.into());
                return Err(e);
            }
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                class,
                None,
                WS_POPUP,
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
                None,
                None,
                Some(module),
                None,
            );
            let h = match window {
                Ok(h) => h,
                Err(e) => {
                    let _ = UnregisterClassW(class, Some(module));
                    return Err(e);
                }
            };
            let layer = Self::Tint(h);
            SetLayeredWindowAttributes(h, COLORREF(0), 40, LWA_ALPHA)?;
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            Ok(layer)
        }
    }
    pub fn active(&self) -> bool {
        unsafe {
            match self {
                Self::Filter { warm, .. } => {
                    let mut effect = MAGCOLOREFFECT::default();
                    MagGetFullscreenColorEffect(&mut effect).as_bool() && &effect == warm
                }
                Self::Tint(h) => IsWindowVisible(*h).as_bool(),
            }
        }
    }
}
impl Drop for Night {
    fn drop(&mut self) {
        let current = self.active();
        unsafe {
            match self {
                Self::Filter { original, .. } => {
                    if current {
                        let _ = MagSetFullscreenColorEffect(original);
                    }
                    let _ = MagUninitialize();
                }
                Self::Tint(h) => {
                    let _ = DestroyWindow(*h);
                    if let Ok(module) =
                        windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                    {
                        let _ = UnregisterClassW(w!("VelaDock.Warm"), Some(module.into()));
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Backlight {
    pub value: Option<f32>,
    pending: Option<Receiver<Option<f32>>>,
    next: Option<f32>,
    adjustment: i8,
    monitor: isize,
    read_at: u64,
}

impl Backlight {
    pub fn set(&mut self, v: f32) {
        let v = v.clamp(0., 1.);
        self.value = Some(v);
        self.next = Some(v);
        self.adjustment = 0;
    }
    pub fn adjust(&mut self, delta: i8) {
        if let Some(level) = self.value {
            self.set(level + f32::from(delta) / 100.)
        } else {
            self.adjustment = delta;
            self.refresh();
        }
    }
    pub fn active_request(&self) -> bool {
        self.next.is_some() || self.pending.is_some()
    }
    pub fn refresh(&mut self) {
        self.read_at = 0;
    }
    pub fn tick(&mut self, window: HWND, now: u64) -> bool {
        let current = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) }.0 as isize;
        if current != self.monitor {
            *self = Self {
                monitor: current,
                ..Default::default()
            };
        }
        let mut changed = false;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                result => {
                    if self.next.is_none() {
                        self.value = result.ok().flatten().map(|v| v.clamp(0., 1.));
                        changed = true;
                    }
                    self.pending = None;
                    let adjustment = std::mem::take(&mut self.adjustment);
                    if adjustment != 0 && self.value.is_some() {
                        self.adjust(adjustment);
                    }
                }
            }
        }
        if self.next.is_some() || now >= self.read_at {
            self.read_at = now + 30;
            let value = self.next.take();
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            // Serialise monitor I/O away from the UI and coalesce intermediate slider positions.
            std::thread::spawn(move || {
                let m = HMONITOR(current as _);
                let v = external(m, value).or_else(|| unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
                    let result = internal(m, value);
                    CoUninitialize();
                    result
                });
                let _ = tx.send(v);
            });
        }
        changed
    }
}

fn external(m: HMONITOR, value: Option<f32>) -> Option<f32> {
    unsafe {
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

fn property(item: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    unsafe { item.Get(name, 0, &mut v, None, None).ok()? };
    Some(v)
}
fn wmi(namespace: &str) -> Option<IWbemServices> {
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let empty = BSTR::new();
        let service = locator
            .ConnectServer(
                &BSTR::from(namespace),
                &empty,
                &empty,
                &empty,
                0,
                &empty,
                None,
            )
            .ok()?;
        CoSetProxyBlanket(
            &service,
            10,
            0,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .ok()?;
        Some(service)
    }
}

#[derive(Default, Clone)]
pub struct Sensors {
    pub primary: Option<(f32, &'static str)>,
    pub readings: Vec<(String, f32)>,
}
pub fn temperature() -> Sensors {
    let mut sensors = Sensors::default();
    for (space, sql) in [
        (
            r"ROOT\LibreHardwareMonitor",
            "SELECT Identifier,Name,Value FROM Sensor WHERE SensorType='Temperature'",
        ),
        (
            r"ROOT\OpenHardwareMonitor",
            "SELECT Identifier,Name,Value FROM Sensor WHERE SensorType='Temperature'",
        ),
        (
            r"ROOT\WMI",
            "SELECT InstanceName,CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
        ),
        (
            r"ROOT\CIMV2",
            "SELECT Name,Temperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
        ),
    ] {
        let Some(wmi) = wmi(space) else {
            continue;
        };
        let Ok(rows) = (unsafe {
            wmi.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(sql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
        }) else {
            continue;
        };
        let mut primary = None::<f32>;
        for _ in 0..96 {
            let mut row = [None];
            let mut count = 0;
            if unsafe { rows.Next(3500, &mut row, &mut count) }.is_err() {
                break;
            }
            let Some(item) = &row[0] else { break };
            let (key, value, scale) = match space {
                r"ROOT\WMI" => (w!("InstanceName"), w!("CurrentTemperature"), 10.),
                r"ROOT\CIMV2" => (w!("Name"), w!("Temperature"), 1.),
                _ => (w!("Identifier"), w!("Value"), 0.),
            };
            let Some(name) = property(item, key)
                .and_then(|p| BSTR::try_from(&p).ok())
                .map(|s| s.to_string().to_ascii_lowercase())
            else {
                continue;
            };
            let Some(raw) = property(item, value).and_then(|p| f64::try_from(&p).ok()) else {
                continue;
            };
            let t = if scale > 0. {
                raw / scale - 273.15
            } else {
                raw
            } as f32;
            if !(0.0..=130.).contains(&t) {
                continue;
            }
            // ACPI zones can represent an entire chassis, even when named CPUZ.
            if scale > 0. || name.contains("cpu") || name.contains("proc") {
                primary = Some(primary.map_or(t, |old| old.max(t)));
            }
            let label = if scale > 0. {
                name.to_uppercase()
            } else {
                property(item, w!("Name"))
                    .and_then(|p| BSTR::try_from(&p).ok())
                    .map(|v| v.to_string())
                    .unwrap_or(name)
            };
            sensors.readings.push((label, t));
        }
        if let Some(t) = primary {
            sensors.primary = Some((
                t,
                if space.ends_with("HardwareMonitor") {
                    "CPU"
                } else {
                    "ACPI"
                },
            ));
            break;
        }
    }
    sensors
}
fn internal(m: HMONITOR, value: Option<f32>) -> Option<f32> {
    unsafe {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as _;
        GetMonitorInfoW(m, &mut info.monitorInfo).ok().ok()?;
        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as _,
            ..Default::default()
        };
        EnumDisplayDevicesW(
            PCWSTR(info.szDevice.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
        .ok()
        .ok()?;
        let name = String::from_utf16_lossy(&device.DeviceID);
        let service = wmi(r"ROOT\WMI")?;
        let class = if value.is_some() {
            "WmiMonitorBrightnessMethods"
        } else {
            "WmiMonitorBrightness"
        };
        let query = service
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(format!("SELECT * FROM {class} WHERE Active=TRUE")),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;
        for _ in 0..16 {
            let mut row = [None];
            let mut count = 0;
            query.Next(1200, &mut row, &mut count).ok().ok()?;
            let item = row[0].as_ref()?;
            let instance = BSTR::try_from(&property(item, w!("InstanceName"))?).ok()?;
            if !veladock::same_monitor(&name, &instance.to_string()) {
                continue;
            }
            let Some(v) = value else {
                return Some(
                    u32::try_from(&property(item, w!("CurrentBrightness"))?).ok()? as f32 / 100.,
                );
            };
            let path = BSTR::try_from(&property(item, w!("__PATH"))?).ok()?;
            let mut schema = None;
            service
                .GetObject(
                    &BSTR::from(class),
                    WBEM_FLAG_RETURN_WBEM_COMPLETE,
                    None,
                    Some(&mut schema),
                    None,
                )
                .ok()?;
            let mut signature = None;
            schema?
                .GetMethod(
                    w!("WmiSetBrightness"),
                    0,
                    &mut signature,
                    std::ptr::null_mut(),
                )
                .ok()?;
            let args = signature?.SpawnInstance(0).ok()?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
            args.Put(
                w!("Brightness"),
                0,
                &VARIANT::from((v * 100.).round() as u8),
                0,
            )
            .ok()?;
            let mut reply = None;
            service
                .ExecMethod(
                    &path,
                    &BSTR::from("WmiSetBrightness"),
                    WBEM_FLAG_RETURN_WBEM_COMPLETE,
                    None,
                    &args,
                    Some(&mut reply),
                    None,
                )
                .ok()?;
            let code = u32::try_from(&property(&reply?, w!("ReturnValue"))?).ok()?;
            return (code == 0).then_some(v);
        }
        None
    }
}
