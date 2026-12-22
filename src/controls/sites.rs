//! Optional, local-only Screen Time breakdown. No browser commands or history.
use super::*;
use std::{sync::mpsc::SyncSender, time::Instant};
use veladock::sites::Domain;

#[derive(Copy, Clone, PartialEq)]
enum Browser {
    Edge,
    Firefox,
}

impl Browser {
    fn detect(exe: &str) -> Option<Self> {
        match exe.to_ascii_lowercase().as_str() {
            "msedge.exe" => Some(Self::Edge),
            "firefox.exe" => Some(Self::Firefox),
            _ => None,
        }
    }

    fn read(self, client: &IUIAutomation, h: HWND) -> Option<Domain> {
        if h != shell::foreground() || self != Self::detect(shell::exe(h).rsplit('\\').next()?)? {
            return None;
        }
        let (class, suffix) = match self {
            Self::Edge => ("Chrome_WidgetWin_1", "Microsoft Edge"),
            Self::Firefox => ("MozillaWindowClass", "Mozilla Firefox"),
        };
        if shell::class(h) != class {
            return None;
        }
        unsafe {
            let mut buffer = [0u16; 512];
            let n = GetWindowTextW(h, &mut buffer) as usize;
            let title = String::from_utf16_lossy(&buffer[..n]);
            if n == buffer.len() - 1 || !veladock::sites::regular_window(&title, suffix) {
                return None;
            }
            let root = client.ElementFromHandle(h).ok()?;
            // An address bar may keep an unsubmitted query even after losing focus.
            // Read only the document URL exposed by the foreground browser.
            let selector = client
                .CreatePropertyCondition(
                    UIA_ControlTypePropertyId,
                    &VARIANT::from(UIA_DocumentControlTypeId.0),
                )
                .ok()?;
            let page = root.FindFirst(TreeScope_Descendants, &selector).ok()?;
            if page.CurrentProcessId().ok()? as u32 != shell::pid(h)
                || page.CurrentIsOffscreen().ok()?.as_bool()
                || page.CurrentIsPassword().ok()?.as_bool()
                || (self == Self::Edge && page.CurrentAutomationId().ok()? != "RootWebArea")
                || shell::foreground() != h
            {
                return None;
            }
            let url = page
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|v| v.CurrentValue())
                .or_else(|_| {
                    page.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                        UIA_LegacyIAccessiblePatternId,
                    )?
                    .CurrentValue()
                })
                .ok()?;
            let domain = veladock::sites::domain(&url.to_string())?;
            (shell::foreground() == h).then_some(domain)
        }
    }
}

// One outstanding sample at most. A slow UI Automation provider must not stall rendering.
pub struct Monitor {
    request: SyncSender<(usize, Browser, Instant)>,
    reply: Receiver<(usize, Instant, Domain)>,
}
impl Monitor {
    fn start() -> Self {
        let (request, requests) = mpsc::sync_channel::<(usize, Browser, Instant)>(1);
        let (answers, reply) = mpsc::sync_channel(1);
        thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            if let Ok(client) =
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            {
                while let Ok((addr, browser, at)) = requests.recv() {
                    if at.elapsed() < Duration::from_secs(1)
                        && let Some(host) = browser.read(&client, HWND(addr as _))
                    {
                        let _ = answers.try_send((addr, at, host));
                    }
                }
            }
            CoUninitialize();
        });
        Self { request, reply }
    }
    pub fn sample(worker: &mut Option<Self>, h: HWND, app: &str) -> Option<Domain> {
        let browser = Browser::detect(app)?;
        let monitor = worker.get_or_insert_with(Self::start);
        let sample = monitor.reply.try_recv().ok();
        let _ = monitor
            .request
            .try_send((h.0.addr(), browser, Instant::now()));
        let (addr, at, host) = sample?;
        (addr == h.0.addr() && at.elapsed() < Duration::from_millis(1800)).then_some(host)
    }
}
