use crate::shell;
use veladock::i18n::tr;
pub mod sites;
pub mod tray;
pub enum Output {
    Message(String),
    Icons(Vec<veladock::tray::Pin>),
}
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Variant::VARIANT},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{Error, Result, w},
};
#[derive(Clone, Copy)]
pub enum Control {
    Tray,
    Quiet(Option<bool>),
    Flight(Option<bool>),
    Saver(Option<bool>),
    Camera(bool),
}

fn tray(
    client: &IUIAutomation,
    dock: isize,
    anchor: POINT,
    task: &tray::Request,
) -> Result<Output> {
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), None)?;
        let cls = if shell::windows_build() >= 22000 {
            w!("TopLevelWindowForOverflowXamlIsland")
        } else {
            w!("NotifyIconOverflowWindow")
        };
        let popup = || {
            FindWindowW(cls, None)
                .ok()
                .filter(|h| shell::pid(*h) == shell::pid(bar) && IsWindowVisible(*h).as_bool())
        };
        let _ = SetForegroundWindow(bar);
        thread::sleep(Duration::from_millis(350));
        if popup().is_none()
            && let Err(e) = show_icons(client)
        {
            return if matches!(task, tray::Request::Native) {
                Err(e)
            } else {
                tray::inspect(client, bar, None, task)
            };
        }
        for _ in 0..16 {
            thread::sleep(Duration::from_millis(75));
            if let Some(h) = popup() {
                let mut dock_rect = RECT::default();
                let mut rect = RECT::default();
                GetWindowRect(HWND(dock as _), &mut dock_rect)?;
                GetWindowRect(h, &mut rect)?;
                let width = rect.right - rect.left;
                let height = rect.bottom - rect.top;
                if width <= 0 || height <= 0 {
                    continue;
                }
                let monitor = windows::Win32::Graphics::Gdi::MonitorFromPoint(
                    anchor,
                    windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
                );
                let mut info = windows::Win32::Graphics::Gdi::MONITORINFO {
                    cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
                    ..Default::default()
                };
                windows::Win32::Graphics::Gdi::GetMonitorInfoW(monitor, &mut info).ok()?;
                let area = info.rcMonitor;
                if width < area.right - area.left && height < area.bottom - area.top {
                    let x = (anchor.x - width / 2).clamp(area.left, area.right - width);
                    let y = if dock_rect.top - height >= area.top + 5 {
                        dock_rect.top - height - 5
                    } else {
                        dock_rect.bottom + 5
                    };
                    SetWindowPos(
                        h,
                        Some(HWND_TOPMOST),
                        x,
                        y.clamp(area.top, area.bottom - height),
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    )?;
                }
                let _ = SetForegroundWindow(h);
                let mut result = Output::Message(String::new());
                if !matches!(task, tray::Request::Native) {
                    thread::sleep(Duration::from_millis(225));
                    if popup() != Some(h) {
                        return Err(Error::from(E_FAIL));
                    }
                    let inspected = tray::inspect(client, bar, Some(h), task);
                    if !matches!(task, tray::Request::Click(_, true))
                        || !matches!(&inspected, Ok(Output::Message(s)) if s.is_empty())
                    {
                        thread::sleep(Duration::from_millis(90));
                        if popup() == Some(h) && shell::foreground() == h {
                            shell::shortcut(&[VK_ESCAPE]);
                        }
                        if matches!(task, tray::Request::Choose) {
                            let _ = SetForegroundWindow(HWND(dock as _));
                        }
                        return inspected;
                    }
                    result = inspected?;
                }
                for _ in 0..4800 {
                    if !IsWindowVisible(h).as_bool() {
                        return Ok(result);
                    }
                    let down = |k: VIRTUAL_KEY| GetAsyncKeyState(i32::from(k.0)) < 0;
                    let mut bounds = RECT::default();
                    let p = shell::cursor();
                    let outside = GetWindowRect(h, &mut bounds).is_ok()
                        && (p.x < bounds.left
                            || p.x >= bounds.right
                            || p.y < bounds.top
                            || p.y >= bounds.bottom);
                    if down(VK_ESCAPE) || (outside && (down(VK_LBUTTON) || down(VK_RBUTTON))) {
                        thread::sleep(Duration::from_millis(125));
                        break;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                if IsWindowVisible(h).as_bool() {
                    let _ = show_icons(client);
                }
                return Ok(result);
            }
        }
        if matches!(task, tray::Request::Native) {
            Err(Error::from(E_FAIL))
        } else {
            tray::inspect(client, bar, None, task)
        }
    }
}
fn show_icons(client: &IUIAutomation) -> Result<()> {
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"), None)?;
        if shell::windows_build() < 22000 {
            let area = FindWindowExW(Some(bar), None, w!("TrayNotifyWnd"), None)?;
            let arrow = FindWindowExW(Some(area), None, w!("Button"), None)?;
            if GetDlgCtrlID(arrow) != 1502 {
                return Err(Error::from(E_FAIL));
            }
            return PostMessageW(Some(arrow), BM_CLICK, WPARAM(0), LPARAM(0));
        }
        let root = client.ElementFromHandle(bar)?;
        let condition = client.CreatePropertyCondition(
            UIA_AutomationIdPropertyId,
            &VARIANT::from("SystemTrayIcon"),
        )?;
        let list = root.FindAll(TreeScope_Descendants, &condition)?;
        let mut button = None;
        for i in 0..list.Length()? {
            let e = list.GetElement(i)?;
            if e.CurrentClassName()? == "SystemTray.NormalButton" && e.CurrentIsEnabled()?.as_bool()
            {
                if button.is_some() {
                    return Err(Error::from(E_FAIL));
                }
                button = Some(e);
            }
        }
        let arrow = button.ok_or_else(|| Error::from(E_FAIL))?;
        arrow
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
            .Invoke()
    }
}
fn panel(h: HWND) -> bool {
    if !matches!(
        shell::class(h).as_str(),
        "Windows.UI.Core.CoreWindow" | "ControlCenterWindow"
    ) {
        return false;
    }
    let dir = std::env::var("WINDIR").unwrap_or_default().to_lowercase();
    let path = shell::exe(h).to_lowercase();
    !dir.is_empty()
        && (path == format!(r"{dir}\system32\shellhost.exe")
            || path.starts_with(&format!(r"{dir}\systemapps\shellexperiencehost_"))
                && path.ends_with(r"\shellexperiencehost.exe"))
}
// Use the current user's named Windows control and leave machine-wide and policy settings alone.
fn camera(client: &IUIAutomation, allow: bool) -> Result<String> {
    let id = "SystemSettings_CapabilityAccess_Camera_UserGlobal_ToggleSwitch";
    let condition =
        unsafe { client.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(id))? };
    let mut dir = [0; 512];
    let len = unsafe {
        windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW(Some(&mut dir))
    } as usize;
    if len == 0 || len >= dir.len() {
        return Err(E_FAIL.into());
    }
    let expected = format!(
        r"{}\ImmersiveControlPanel\SystemSettings.exe",
        String::from_utf16_lossy(&dir[..len])
    );
    shell::open("ms-settings:privacy-webcam");
    for _ in 0..32 {
        thread::sleep(Duration::from_millis(110));
        let h = shell::foreground();
        if !matches!(
            shell::class(h).as_str(),
            "ApplicationFrameWindow"
                | "WinUIDesktopWin32WindowClass"
                | "Windows.UI.Core.CoreWindow"
        ) {
            continue;
        }
        unsafe {
            let Ok(button) = client
                .ElementFromHandle(h)
                .and_then(|root| root.FindFirst(TreeScope_Descendants, &condition))
            else {
                continue;
            };
            if !shell::process_path(button.CurrentProcessId()? as u32)
                .eq_ignore_ascii_case(&expected)
                || !button.CurrentIsEnabled()?.as_bool()
                || h != shell::foreground()
            {
                return Err(E_ACCESSDENIED.into());
            }
            let pattern =
                button.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?;
            let desired = if allow {
                ToggleState_On
            } else {
                ToggleState_Off
            };
            let before = pattern.CurrentToggleState()?;
            if before != desired {
                if before == ToggleState_Indeterminate || shell::camera_access() != Some(!allow) {
                    return Err(E_FAIL.into());
                }
                pattern.Toggle()?;
            }
            for _ in 0..12 {
                if pattern.CurrentToggleState()? == desired && shell::camera_access() == Some(allow)
                {
                    return Ok(if allow {
                        tr("Доступ к камере разрешён")
                    } else {
                        tr("Доступ к камере запрещён")
                    }
                    .into());
                }
                thread::sleep(Duration::from_millis(80));
            }
            break;
        }
    }
    Err(E_FAIL.into())
}
fn toggle(client: &IUIAutomation, action: Control) -> Result<String> {
    let modern = shell::windows_build() >= 22000;
    let requested = match action {
        // Windows 10 Focus Assist cycles through three modes, so a binary request opens Settings.
        Control::Quiet(Some(_)) if !modern => return Err(E_FAIL.into()),
        Control::Quiet(v) | Control::Saver(v) | Control::Flight(v) => v,
        _ => None,
    };
    let (key, id) = match action {
        Control::Quiet(_) if modern => (VK_N, "DoNotDisturbButton"),
        Control::Quiet(_) => (VK_A, "Microsoft.QuickAction.QuietHours"),
        Control::Saver(_) => (VK_A, "Microsoft.QuickAction.BatterySaver"),
        _ => (VK_A, "Microsoft.QuickAction.AirplaneMode"),
    };
    let condition =
        unsafe { client.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(id))? };
    let old = shell::foreground();
    shell::shortcut(&[VK_LWIN, key]);
    let mut expanded = None;
    // A warm Action Center can acquire focus before its controls finish sliding onscreen.
    thread::sleep(Duration::from_millis(380));
    for attempt in 0..24 {
        thread::sleep(Duration::from_millis(100));
        let h = shell::foreground();
        if h == old || h.is_invalid() {
            continue;
        }
        if !panel(h) {
            continue;
        }
        unsafe {
            let Ok(root) = client.ElementFromHandle(h) else {
                continue;
            };
            let Ok(button) = root.FindFirst(TreeScope_Descendants, &condition) else {
                if !modern && attempt > 3 && expanded.is_none() {
                    let id = client.CreatePropertyCondition(
                        UIA_AutomationIdPropertyId,
                        &VARIANT::from("ExpandCollapseButton"),
                    )?;
                    let switch = root.FindFirst(TreeScope_Descendants, &id)?;
                    let actions = client.CreatePropertyCondition(
                        UIA_ClassNamePropertyId,
                        &VARIANT::from("ToggleButton"),
                    )?;
                    let count = root.FindAll(TreeScope_Descendants, &actions)?.Length()?;
                    if !(1..=4).contains(&count) {
                        break;
                    }
                    let button = switch
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?;
                    if shell::foreground() != h {
                        break;
                    }
                    button.Invoke()?;
                    expanded = Some(button);
                }
                continue;
            };
            if !button.CurrentIsOffscreen().is_ok_and(|b| !b.as_bool())
                || !button.CurrentIsEnabled().is_ok_and(|b| b.as_bool())
            {
                continue;
            }
            if shell::foreground() != h {
                break;
            }
            let message = if let Ok(pattern) =
                button.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            {
                let before = pattern.CurrentToggleState()?;
                let mut now = before;
                let change = requested.is_none_or(|on| on != (before == ToggleState_On));
                if change {
                    pattern.Toggle()?;
                    for _ in 0..10 {
                        thread::sleep(Duration::from_millis(65));
                        now = pattern.CurrentToggleState()?;
                        if now != before {
                            break;
                        }
                    }
                }
                if !modern && matches!(action, Control::Quiet(_)) {
                    button.CurrentName()?.to_string()
                } else {
                    if change && now == before {
                        return Err(Error::from(E_FAIL));
                    }
                    let name = if matches!(action, Control::Saver(_)) {
                        tr("Экономия энергии")
                    } else if matches!(action, Control::Quiet(_)) {
                        tr("Не беспокоить")
                    } else {
                        tr("Режим полёта")
                    };
                    format!(
                        "{name} • {}",
                        if now == ToggleState_On {
                            tr("вкл.")
                        } else {
                            tr("выкл.")
                        }
                    )
                }
            } else if requested.is_some() {
                shell::shortcut(&[VK_ESCAPE]);
                return Err(E_FAIL.into());
            } else {
                button
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke()?;
                String::new()
            };
            if let Some(button) = expanded
                && shell::foreground() == h
            {
                let _ = button.Invoke();
            }
            if shell::foreground() == h {
                shell::shortcut(&[VK_ESCAPE]);
            }
            return Ok(message);
        }
    }
    if let Some(button) = expanded
        && panel(shell::foreground())
    {
        unsafe {
            let _ = button.Invoke();
        }
    }
    Err(Error::from(E_FAIL))
}
pub fn activate(action: Control, dock: HWND, task: tray::Request) -> Receiver<Output> {
    let dock = dock.0 as isize;
    let anchor = shell::cursor();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let result =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .and_then(|client| match action {
                    Control::Camera(allow) => camera(&client, allow).map(Output::Message),
                    Control::Tray => tray(&client, dock, anchor, &task),
                    _ => toggle(&client, action).map(Output::Message),
                });
        CoUninitialize();
        let message = result.unwrap_or_else(|_| {
            match action {
                Control::Camera(_) => {
                    return Output::Message(tr("Проверьте доступ в параметрах Windows").into());
                }
                Control::Tray if !matches!(task, tray::Request::Native) => {
                    return Output::Message(tr("Откройте меню трея вручную").into());
                }
                Control::Tray => shell::shortcut(&[VK_LWIN, VK_B]),
                Control::Saver(_) => {
                    shell::open("ms-settings:powersleep");
                }
                Control::Flight(_) => {
                    shell::open("ms-settings:network-airplanemode");
                }
                Control::Quiet(_) => {
                    shell::open(if shell::windows_build() >= 22000 {
                        "ms-settings:notifications"
                    } else {
                        "ms-settings:quiethours"
                    });
                }
            }
            Output::Message(String::new())
        });
        let _ = tx.send(message);
    });
    rx
}
