use std::sync::mpsc::{self, Receiver};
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

#[derive(Default)]
pub struct Backlight {
    pub value: Option<f32>,
    pending: Option<Receiver<Option<f32>>>,
    next: Option<f32>,
    monitor: isize,
    read_at: u64,
}

impl Backlight {
    pub fn set(&mut self, v: f32) {
        let v = v.clamp(0., 1.);
        self.value = Some(v);
        self.next = Some(v);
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
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let empty = BSTR::new();
        let service = locator
            .ConnectServer(
                &BSTR::from(r"ROOT\WMI"),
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
