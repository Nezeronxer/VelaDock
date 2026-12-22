use super::*;
use veladock::i18n::tr;
use veladock::tray::{self, Pin, SIDE};
use windows::core::Interface;

#[derive(Default)]
pub enum Request {
    #[default]
    Native,
    Choose,
    Click(String, bool),
}

struct Icon {
    name: String,
    root: HWND,
    element: IUIAutomationElement,
}

impl Icon {
    fn pin(&self) -> Option<Pin> {
        // Sample just the displayed glyph, never a tooltip or an obscuring window.
        unsafe {
            let r = self.element.CurrentBoundingRectangle().ok()?;
            let half =
                (windows::Win32::UI::HiDpi::GetDpiForWindow(self.root) as i32 / 12).clamp(8, 32);
            let x = r.left + (r.right - r.left) / 2;
            let y = r.top + (r.bottom - r.top) / 2;
            let visible = || {
                [
                    POINT { x, y },
                    POINT {
                        x: x - half,
                        y: y - half,
                    },
                    POINT {
                        x: x + half - 1,
                        y: y + half - 1,
                    },
                ]
                .iter()
                .all(|pt| GetAncestor(WindowFromPoint(*pt), GA_ROOT) == self.root)
            };
            if x - half < r.left || y - half < r.top || !visible() {
                return None;
            }
            let icon = crate::screen::pixels([x - half, y - half, x + half, y + half])?;
            if !visible() {
                return None;
            }
            let rgb = image::imageops::resize(
                &icon,
                SIDE as u32,
                SIDE as u32,
                image::imageops::FilterType::Triangle,
            )
            .pixels()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
            Some(Pin {
                name: self.name.clone(),
                rgb,
            })
        }
    }

    fn click(&self, client: &IUIAutomation, context: bool) -> Result<()> {
        unsafe {
            let e = &self.element;
            if tray::label(&e.CurrentName()?.to_string()) != Some(&self.name)
                || !e.CurrentIsEnabled()?.as_bool()
            {
                return Err(Error::from(E_FAIL));
            }
            if !context {
                return e
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke();
            }
            let modern = shell::windows_build() >= 22000;
            if modern
                && e.cast::<IUIAutomationElement3>()
                    .and_then(|v| v.ShowContextMenu())
                    .is_ok()
            {
                return Ok(());
            }
            e.SetFocus()?;
            thread::sleep(Duration::from_millis(65));
            let focused = client.GetFocusedElement()?;
            // On Windows 10 the toolbar holds focus for its active button.
            let selected = if modern {
                client.CompareElements(e, &focused)?.as_bool()
            } else {
                let toolbar = focused.CurrentNativeWindowHandle()?;
                shell::class(toolbar) == "ToolbarWindow32"
                    && GetAncestor(toolbar, GA_ROOT) == self.root
                    && e.CurrentHasKeyboardFocus()?.as_bool()
            };
            if selected && shell::pid(shell::foreground()) == shell::pid(self.root) {
                shell::shortcut(&[VK_SHIFT, VK_F10]);
                return Ok(());
            }
        }
        Err(Error::from(E_FAIL))
    }
}

fn buttons(client: &IUIAutomation, root: HWND, popup: bool, icons: &mut Vec<Icon>) -> Result<()> {
    unsafe {
        let modern = shell::windows_build() >= 22000;
        let area = if modern {
            root
        } else {
            let pager = if popup {
                root
            } else {
                let notify = FindWindowExW(Some(root), None, w!("TrayNotifyWnd"), None)?;
                FindWindowExW(Some(notify), None, w!("SysPager"), None)?
            };
            FindWindowExW(Some(pager), None, w!("ToolbarWindow32"), None)?
        };
        let condition = client.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_ButtonControlTypeId.0),
        )?;
        let list = client
            .ElementFromHandle(area)?
            .FindAll(TreeScope_Descendants, &condition)?;
        let owner = shell::pid(root);
        for i in 0..list.Length()?.min(128) {
            let e = list.GetElement(i)?;
            if e.CurrentProcessId()? as u32 != owner
                || !e.CurrentIsEnabled()?.as_bool()
                || modern
                    && (e.CurrentClassName()? != "SystemTray.NormalButton"
                        || e.CurrentAutomationId()? != "NotifyItemIcon")
            {
                continue;
            }
            let name = e.CurrentName()?.to_string();
            if let Some(name) = tray::label(&name) {
                icons.push(Icon {
                    name: name.into(),
                    root,
                    element: e,
                });
            }
        }
    }
    Ok(())
}

pub(super) fn inspect(
    client: &IUIAutomation,
    bar: HWND,
    popup: Option<HWND>,
    task: &Request,
) -> Result<Output> {
    let explorer = std::env::var("WINDIR")
        .ok()
        .map(|d| format!(r"{d}\explorer.exe"));
    if !explorer.is_some_and(|p| p.eq_ignore_ascii_case(&shell::exe(bar))) {
        return Err(Error::from(E_FAIL));
    }
    let mut buttons_found = Vec::new();
    if let Some(h) = popup {
        buttons(client, h, true, &mut buttons_found)?;
    }
    let _ = buttons(client, bar, false, &mut buttons_found);
    let unique = |target: &str| tray::unique(buttons_found.iter().map(|b| b.name.as_str()), target);
    match task {
        Request::Choose => {
            let pins = buttons_found
                .iter()
                .filter(|b| unique(&b.name).is_some())
                .filter_map(Icon::pin)
                .collect();
            Ok(Output::Icons(pins))
        }
        Request::Click(name, context) => {
            if let Some(i) = unique(name) {
                buttons_found[i].click(client, *context)?;
                Ok(Output::Message(String::new()))
            } else {
                Ok(Output::Message(tr("Значок изменился или исчез").into()))
            }
        }
        Request::Native => Err(Error::from(E_FAIL)),
    }
}
