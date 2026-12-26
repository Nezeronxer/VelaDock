use super::*;
use windows::Win32::{
    Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId},
    System::Com::{StructuredStorage::*, *},
    UI::Shell::{Common::IObjectArray, PropertiesSystem::*},
};

thread_local! {
    static FLASHES: std::cell::RefCell<Vec<HWND>> = const { std::cell::RefCell::new(Vec::new()) };
}
pub struct ShellEvents(HWND);
impl ShellEvents {
    pub fn listen(window: HWND) -> Option<Self> {
        unsafe { RegisterShellHookWindow(window) }
            .as_bool()
            .then_some(Self(window))
    }
}
impl Drop for ShellEvents {
    fn drop(&mut self) {
        unsafe {
            let _ = DeregisterShellHookWindow(self.0);
        }
    }
}
pub fn watch_flash() -> impl Fn(&MSG) {
    let id = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    move |m| {
        if id != 0 && m.message == id && m.wParam.0 as u32 == HSHELL_HIGHBIT | HSHELL_REDRAW {
            FLASHES.with_borrow_mut(|pending| {
                let target = HWND(m.lParam.0 as _);
                if pending.len() < 64 && !pending.contains(&target) {
                    pending.push(target);
                }
            });
        }
    }
}
pub fn take_flashes() -> Vec<HWND> {
    FLASHES.with_borrow_mut(std::mem::take)
}

pub fn reveal(path: &str) -> Result<()> {
    if !local_path(path) {
        return Err(Error::from(E_INVALIDARG));
    }
    unsafe {
        let mut item = ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path), None, &mut item, 0, None)?;
        let result = SHOpenFolderAndSelectItems(item, None, 0);
        CoTaskMemFree(Some(item.cast()));
        result
    }
}

pub fn recycle(owner: HWND, paths: &[String]) -> Result<bool> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        op.SetOwnerWindow(owner)?;
        op.SetOperationFlags(FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_WANTNUKEWARNING)?;
        for path in paths {
            if !local_path(path) || std::path::Path::new(path).file_name().is_none() {
                return Err(Error::from(E_INVALIDARG));
            }
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            op.DeleteItem(&item, None)?;
        }
        op.PerformOperations()?;
        Ok(!op.GetAnyOperationsAborted()?.as_bool())
    }
}

pub(super) fn app_id(store: IPropertyStore) -> Option<HSTRING> {
    string_property(store, &PKEY_AppUserModel_ID)
}
pub fn string_property(store: IPropertyStore, key: &PROPERTYKEY) -> Option<HSTRING> {
    unsafe {
        let mut value = store.GetValue(key).ok()?;
        let mut text = [0; 512];
        let result = PropVariantToString(&value, &mut text);
        let _ = PropVariantClear(&mut value);
        result.ok()?;
        let len = text.iter().position(|&c| c == 0)?;
        (len > 0).then(|| HSTRING::from_wide(&text[..len]))
    }
}

pub fn description(path: &str) -> Option<String> {
    if !local_path(path) {
        return None;
    }
    let store =
        unsafe { SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT).ok()? };
    string_property(
        store,
        &windows::Win32::Storage::EnhancedStorage::PKEY_FileDescription,
    )
    .map(|s| s.to_string())
}
fn window_id(hwnd: HWND) -> Option<HSTRING> {
    unsafe {
        if let Ok(store) = SHGetPropertyStoreForWindow(hwnd)
            && let Some(id) = app_id(store)
        {
            return Some(id);
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid(hwnd)).ok()?;
        let mut buf = [0; 512];
        let mut len = buf.len() as u32;
        let ok = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(process);
        ok.ok().ok()?;
        let end = buf.iter().position(|&c| c == 0)?;
        Some(HSTRING::from_wide(&buf[..end]))
    }
}

pub fn recent_documents(hwnd: Option<HWND>, path: &str) -> Vec<String> {
    unsafe {
        let id = hwnd.and_then(window_id).or_else(|| {
            if !local_path(path) {
                return None;
            }
            app_id(
                SHGetPropertyStoreFromParsingName(
                    &HSTRING::from(path),
                    None,
                    GPS_FASTPROPERTIESONLY,
                )
                .ok()?,
            )
        });
        let Some(id) = id else { return vec![] };
        let Ok(app): Result<IApplicationDocumentLists> =
            CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)
        else {
            return vec![];
        };
        if app.SetAppID(&id).is_err() {
            return vec![];
        }
        let Ok(list): Result<IObjectArray> = app.GetList(ADLT_RECENT, 6) else {
            return vec![];
        };
        (0..list.GetCount().unwrap_or(0).min(6))
            .filter_map(|i| {
                let item: IShellItem = list.GetAt(i).ok()?;
                let file = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
                let name = file.to_string();
                CoTaskMemFree(Some(file.as_ptr().cast()));
                name.ok().filter(|p| local_path(p))
            })
            .collect()
    }
}

pub fn hung(hwnd: HWND) -> bool {
    unsafe { IsHungAppWindow(hwnd).as_bool() }
}

pub fn end_hung(hwnd: HWND, expected: u32) -> Result<()> {
    unsafe {
        if expected == std::process::id() || expected == 0 {
            return Err(Error::from(E_INVALIDARG));
        }
        let process = OpenProcess(PROCESS_TERMINATE, false, expected)?;
        let result = if pid(hwnd) == expected && hung(hwnd) {
            TerminateProcess(process, 1)
        } else {
            Err(Error::from(E_ABORT))
        };
        let _ = CloseHandle(process);
        result
    }
}
