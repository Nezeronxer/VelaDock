use std::{env, fs, mem::size_of, path::PathBuf, process::Command, ptr};
use veladock::i18n::tr;
use windows::{
    Win32::{
        Foundation::*,
        Globalization::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::FileSystem::*,
        System::{Power::*, SystemInformation::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use winreg::{RegKey, enums::*};

pub mod apps;
pub fn hwnd(w: &Window) -> HWND {
    let RawWindowHandle::Win32(h) = w.window_handle().unwrap().as_raw() else {
        unreachable!()
    };
    HWND(h.hwnd.get() as _)
}
pub fn budget(bytes: usize) -> windows::core::Result<()> {
    use windows::Win32::System::{Memory::*, Threading::GetCurrentProcess};
    unsafe {
        SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            128 * 1024,
            bytes,
            QUOTA_LIMITS_HARDWS_MAX_ENABLE,
        )
    }
}

pub fn home() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("VelaDock")
}
pub fn codex_sessions() -> Option<PathBuf> {
    let home = env::var_os("CODEX_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("USERPROFILE")?).join(".codex")))?;
    let dir = home.join("sessions");
    if !local_path(dir.to_str()?) {
        return None;
    }
    use std::os::windows::fs::MetadataExt;
    for path in [&home, &dir] {
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return None;
        }
    }
    Some(dir)
}

pub fn chatgpt_installed() -> bool {
    use windows::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;
    [
        w!("OpenAI.Codex_2p2nqsd0c76g0"),
        w!("OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0"),
    ]
    .into_iter()
    .any(|family| {
        let (mut count, mut length) = (0, 0);
        let result =
            unsafe { GetPackagesByPackageFamily(family, &mut count, None, &mut length, None) };
        result == ERROR_INSUFFICIENT_BUFFER && count > 0
    })
}

pub fn choose(owner: HWND, folder: bool) -> Result<Option<String>> {
    use windows::Win32::System::Com::*;
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut flags =
            dialog.GetOptions()? | FOS_DONTADDTORECENT | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
        flags |= if folder {
            FOS_PICKFOLDERS
        } else {
            FOS_FILEMUSTEXIST
        };
        dialog.SetOptions(flags)?;
        if let Err(e) = dialog.Show(Some(owner)) {
            return if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                Ok(None)
            } else {
                Err(e)
            };
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(text?))
    }
}
pub fn open(target: &str) -> bool {
    if target.is_empty() || target.contains('\0') {
        return false;
    }
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as isize
            > 32
    }
}
pub fn shortcut(keys: &[VIRTUAL_KEY]) {
    let mut input = Vec::new();
    for (iter, flags) in [
        (keys.to_vec(), KEYBD_EVENT_FLAGS(0)),
        (keys.iter().copied().rev().collect(), KEYEVENTF_KEYUP),
    ] {
        for key in iter {
            input.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
        }
    }
    unsafe {
        SendInput(&input, size_of::<INPUT>() as i32);
    }
}
pub fn confirm(owner: HWND, msg: &str) -> bool {
    unsafe {
        MessageBoxW(
            Some(owner),
            &HSTRING::from(msg),
            w!("VelaDock"),
            MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn show_error(msg: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(msg),
            w!("VelaDock"),
            MB_ICONERROR | MB_OK,
        );
    }
}
pub fn class(h: HWND) -> String {
    let mut b = [0; 128];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}
pub fn pid(h: HWND) -> u32 {
    let mut id = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut id));
    }
    id
}
pub fn exe(h: HWND) -> String {
    process_path(pid(h))
}
pub fn process_path(id: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
            return String::new();
        };
        let mut b = [0; 2048];
        let mut len = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut len)
            .is_ok();
        let _ = CloseHandle(p);
        if ok {
            String::from_utf16_lossy(&b[..len as usize])
        } else {
            String::new()
        }
    }
}
pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}
pub fn active() -> bool {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetLastInputInfo(&mut info).as_bool()
            && (GetTickCount64() as u32).wrapping_sub(info.dwTime) < 60000
    }
}
pub fn desktop_foreground(show_desktop: bool) -> bool {
    let h = foreground();
    if h.is_invalid() {
        return false;
    }
    let name = class(h);
    matches!(
        name.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "DV2ControlHost"
    ) || (show_desktop && matches!(name.as_str(), "Progman" | "WorkerW"))
        || (matches!(
            name.as_str(),
            "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow"
        ) && exe(h)
            .to_ascii_lowercase()
            .ends_with("\\startmenuexperiencehost.exe"))
}
pub fn fullscreen(b: [i32; 4]) -> bool {
    let h = foreground();
    if h.is_invalid()
        || pid(h) == std::process::id()
        || matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    {
        return false;
    }
    let mut r = RECT::default();
    unsafe {
        !IsZoomed(h).as_bool()
            && GetWindowRect(h, &mut r).is_ok()
            && veladock::full_screen(b, [r.left, r.top, r.right, r.bottom])
    }
}
pub fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}
pub fn client_cursor(hwnd: HWND, scale: f32) -> egui::Pos2 {
    let mut point = cursor();
    unsafe {
        let _ = ScreenToClient(hwnd, &mut point);
    }
    egui::pos2(point.x as f32 / scale, point.y as f32 / scale)
}

pub fn animations() -> bool {
    let mut enabled = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::addr_of_mut!(enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled.as_bool()
}

pub fn round(
    h: HWND,
    width: i32,
    height: i32,
    r: i32,
    alpha: Option<u8>,
    (panel, strip, start, left, gap, raised): (i32, i32, i32, i32, i32, [i32; 3]),
    bar: i32,
) {
    unsafe {
        let region = if panel > 0 || raised[2] > 0 {
            let edge = bar.abs();
            let (first, last, top, bottom) = if bar > 0 {
                (0, edge, edge + gap, height)
            } else {
                (height - edge, height, 0, height - edge - gap)
            };
            let region = CreateRoundRectRgn(start, first, start + strip + 1, last + 1, r, r);
            if panel > 0 {
                let dialog = CreateRoundRectRgn(left, top, left + panel + 1, bottom + 1, r, r);
                CombineRgn(Some(region), Some(region), Some(dialog), RGN_OR);
                let _ = DeleteObject(dialog.into());
            }
            if raised[2] > 0 {
                let icons = CreateRectRgn(
                    start + raised[0],
                    if bar > 0 { last - 1 } else { first - raised[2] },
                    start + raised[1],
                    if bar > 0 { last + raised[2] } else { first + 1 },
                );
                CombineRgn(Some(region), Some(region), Some(icons), RGN_OR);
                let _ = DeleteObject(icons.into());
            }
            region
        } else {
            CreateRoundRectRgn(0, 0, width + 1, height + 1, r, r)
        };
        if SetWindowRgn(h, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
        }
        let flags = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let mut next = (flags | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        if alpha.is_some() {
            next = (next | WS_EX_LAYERED.0) & !WS_EX_NOREDIRECTIONBITMAP.0;
        }
        if next != flags {
            SetWindowLongW(h, GWL_EXSTYLE, next as i32);
        }
        if let Some(a) = alpha {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), a, LWA_ALPHA);
        }
    }
}
fn appbar(message: u32, state: u32) -> u32 {
    let mut d = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        lParam: LPARAM(state as _),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut d) as u32 }
}
fn windhawk_taskbar() -> bool {
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
        .into_iter()
        .any(|root| {
            [KEY_WOW64_64KEY, KEY_WOW64_32KEY].into_iter().any(|view| {
                let Ok(mods) = RegKey::predef(root)
                    .open_subkey_with_flags(r"SOFTWARE\Windhawk\Engine\Mods", KEY_READ | view)
                else {
                    return false;
                };
                mods.enum_keys().flatten().any(|name| {
                    name.to_ascii_lowercase().contains("taskbar")
                        && mods
                            .open_subkey_with_flags(name, KEY_READ | view)
                            .is_ok_and(|key| key.get_value::<u32, _>("Disabled").unwrap_or(0) == 0)
                })
            })
        })
}

fn monitor_bounds(h: HWND) -> Option<[i32; 4]> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) }
        .as_bool()
        .then(|| {
            let r = info.rcMonitor;
            [r.left, r.top, r.right, r.bottom]
        })
}

fn competing_panel(h: HWND, class: &str) -> bool {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(h, &mut rect) }.is_err()
        || rect.bottom <= rect.top
        || class != "SmoothShell"
            && i64::from(rect.right) - i64::from(rect.left)
                < 3 * (i64::from(rect.bottom) - i64::from(rect.top))
    {
        return false;
    }
    let Some(screen) = monitor_bounds(h) else {
        return false;
    };
    let path = exe(h);
    veladock::layout::panel_conflict(
        path.rsplit('\\').next().unwrap_or(""),
        class,
        [rect.left, rect.top, rect.right, rect.bottom],
        screen,
    )
}

const HIDDEN_BY: PCWSTR = w!("VelaDock.HiddenBy");

fn bars() -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        let kind = class(h);
        if matches!(kind.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
            || unsafe { !GetPropW(h, HIDDEN_BY).is_invalid() }
            || unsafe { IsWindowVisible(h).as_bool() } && competing_panel(h, &kind)
        {
            unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) }
        }
        true.into()
    }
    let mut v = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

fn restore(state: u32, owner: u32) {
    for h in bars() {
        unsafe {
            if GetPropW(h, HIDDEN_BY).0 as usize == owner as usize
                && RemovePropW(h, HIDDEN_BY).is_ok()
            {
                let _ = ShowWindowAsync(h, SW_SHOWNA);
            }
        }
    }
    if appbar(ABM_GETSTATE, 0) != state {
        appbar(ABM_SETSTATE, state);
    }
}
fn restore_guard(pid: u32, state: u32) {
    let marker = home().join(format!("guard-{pid}"));
    if marker.exists() {
        restore(state, pid);
        let _ = fs::remove_file(marker);
    }
}

// Logoff can terminate the watchdog too. Restore before returning to Windows,
// while Explorer still handles appbar messages. A cancelled logoff does nothing.
unsafe extern "system" fn session_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    original: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_ENDSESSION && w.0 != 0 {
            restore_guard(std::process::id(), original as u32);
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(session_proc), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
pub fn watchdog(args: &[String]) {
    let [pid, original] = args else { return };
    let (Ok(pid), Ok(state)) = (pid.parse::<u32>(), original.parse::<u32>()) else {
        return;
    };
    if state > 3 {
        return;
    }
    if let Ok(p) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        unsafe {
            WaitForSingleObject(p, INFINITE);
            let _ = CloseHandle(p);
        }
    }
    restore_guard(pid, state);
}
pub struct Taskbar {
    state: u32,
    pub conflict: bool,
    mode: usize,
    scope: Option<[i32; 4]>,
    marker: PathBuf,
    guard: Option<std::process::Child>,
}
impl Taskbar {
    pub fn new() -> Self {
        Self {
            state: appbar(ABM_GETSTATE, 0),
            conflict: windhawk_taskbar(),
            mode: 0,
            scope: None,
            marker: home().join(format!("guard-{}", std::process::id())),
            guard: None,
        }
    }
    pub fn watch_session(&self, hwnd: HWND) -> Result<()> {
        // Pass a copy, never a pointer into the movable Rust UI.
        let original = self.state as usize;
        unsafe {
            SetProcessShutdownParameters(0x300, 0)?;
            SetWindowSubclass(hwnd, Some(session_proc), 1, original).ok()
        }
    }
    pub fn ensure_guard(&mut self) -> std::io::Result<&mut std::process::Child> {
        if self
            .guard
            .as_mut()
            .is_none_or(|g| !matches!(g.try_wait(), Ok(None)))
        {
            self.guard = Some(
                Command::new(env::current_exe()?)
                    .arg("--guard")
                    .args([std::process::id().to_string(), self.state.to_string()])
                    .spawn()?,
            );
        }
        Ok(self.guard.as_mut().unwrap())
    }
    pub fn apply(&mut self, mode: usize) -> std::io::Result<()> {
        if mode == self.mode {
            return Ok(());
        }
        if self.mode != 0 {
            restore(self.state, std::process::id());
            self.mode = 0;
        }
        if mode == 0 {
            let _ = fs::remove_file(&self.marker);
            return Ok(());
        }
        fs::create_dir_all(home())?;
        fs::write(&self.marker, b"restore")?;
        if let Err(e) = self.ensure_guard() {
            let _ = fs::remove_file(&self.marker);
            return Err(e);
        }
        if self.scope.is_none() || mode == 1 {
            appbar(ABM_SETSTATE, self.state | ABS_AUTOHIDE);
        }
        self.mode = mode;
        self.refresh();
        Ok(())
    }
    pub fn limit_to(&mut self, scope: Option<[i32; 4]>) {
        if self.scope == scope {
            return;
        }
        self.scope = scope;
        if self.mode == 2 {
            restore(self.state, std::process::id());
            if self.scope.is_none() {
                appbar(ABM_SETSTATE, self.state | ABS_AUTOHIDE);
            }
            self.refresh();
        }
    }
    pub fn detect_conflict(&mut self) {
        self.conflict = windhawk_taskbar()
            || bars().into_iter().any(|h| {
                !matches!(
                    class(h).as_str(),
                    "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
                ) && self
                    .scope
                    .is_none_or(|bounds| monitor_bounds(h) == Some(bounds))
            });
    }
    pub fn refresh(&self) {
        if self.mode != 2 {
            return;
        }
        for h in bars() {
            if self
                .scope
                .is_some_and(|bounds| monitor_bounds(h) != Some(bounds))
            {
                continue;
            }
            unsafe {
                // Mark only windows we actually hide, so the watchdog can restore each one.
                if IsWindowVisible(h).as_bool()
                    && SetPropW(h, HIDDEN_BY, Some(HANDLE(std::process::id() as usize as _)))
                        .is_ok()
                {
                    let _ = ShowWindowAsync(h, SW_HIDE);
                }
            }
        }
    }
}
impl Drop for Taskbar {
    fn drop(&mut self) {
        let _ = self.apply(0);
    }
}

#[derive(Clone, Debug)]
pub struct App {
    pub handle: HWND,
    pub title: String,
    pub path: String,
}
pub fn windows() -> Vec<App> {
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(h).as_bool()
                || pid(h) == std::process::id()
                || h == GetShellWindow()
            {
                return true.into();
            }
            let flags = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if flags & WS_EX_APPWINDOW.0 == 0
                && (flags & WS_EX_TOOLWINDOW.0 != 0 || GetWindow(h, GW_OWNER).is_ok())
            {
                return true.into();
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, ptr::from_mut(&mut cloaked).cast(), 4);
            let mut b = [0; 512];
            let len = GetWindowTextW(h, &mut b) as usize;
            if len > 0
                && cloaked == 0
                && !matches!(
                    class(h).as_str(),
                    "Progman" | "WorkerW" | "Windows.UI.Core.CoreWindow"
                )
            {
                (*(l.0 as *mut Vec<App>)).push(App {
                    handle: h,
                    title: String::from_utf16_lossy(&b[..len]),
                    path: exe(h),
                });
            }
        }
        true.into()
    }
    let mut v = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
pub fn activate(h: HWND, last: HWND) {
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        if h == last && !IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_MINIMIZE);
        } else {
            if IsIconic(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
    }
}
pub fn pinned() -> Vec<String> {
    let Some(base) = env::var_os("APPDATA") else {
        return vec![];
    };
    let path =
        PathBuf::from(base).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|p| {
            p.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
        })
        .take(128)
        .map(|p| p.path().to_string_lossy().to_string())
        .collect()
}
pub fn link_target(path: &str) -> Option<String> {
    use windows::Win32::System::Com::*;
    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return None;
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(path), STGM_READ)
            .ok()?;
        // Explorer's taskbar shortcut is a shell item without an executable target.
        if link
            .cast()
            .ok()
            .and_then(apps::app_id)
            .is_some_and(|id| id == "Microsoft.Windows.Explorer")
        {
            let path = exe(GetShellWindow());
            if !path.is_empty() {
                return Some(path);
            }
        }
        let mut buf = [0u16; 2048];
        link.GetPath(&mut buf, ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|c| *c == 0)?;
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
    }
}
pub fn local_path(path: &str) -> bool {
    // Removable, fixed or RAM. Keep read-only optical drives out of file actions.
    matches!(drive_type(path), 2 | 3 | 6)
}

fn drive_type(path: &str) -> u32 {
    let b = path.as_bytes();
    if b.len() < 3
        || !b[0].is_ascii_alphabetic()
        || b[1] != b':'
        || !matches!(b[2], b'\\' | b'/')
        || path.contains('\0')
    {
        return 0;
    }
    let root = format!("{}:\\", b[0] as char);
    unsafe { GetDriveTypeW(&HSTRING::from(root)) }
}
// The Shell can load icon providers from disk. Use only from the image worker.
pub fn icon(path: &str) -> Option<egui::ColorImage> {
    if !matches!(drive_type(path), 2 | 3 | 5 | 6) {
        return None;
    }
    unsafe {
        let item: Result<IShellItemImageFactory> =
            SHCreateItemFromParsingName(&HSTRING::from(path), None);
        if let Ok(item) = item
            && let Ok(bmp) = item.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY)
        {
            let image = read_bitmap(bmp);
            let _ = DeleteObject(bmp.into());
            if image.is_some() {
                return image;
            }
        }
    }
    small_icon(path)
}

fn read_bitmap(bmp: HBITMAP) -> Option<egui::ColorImage> {
    let mut meta = BITMAP::default();
    if unsafe {
        GetObjectW(
            bmp.into(),
            size_of::<BITMAP>() as i32,
            Some(ptr::from_mut(&mut meta).cast()),
        )
    } == 0
    {
        return None;
    }
    let (w, h) = (meta.bmWidth, meta.bmHeight);
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
        return None;
    }
    let mut bytes = vec![0u8; (w * h * 4) as usize];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let got = unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let lines = GetDIBits(
            dc,
            bmp,
            0,
            h as _,
            Some(bytes.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        lines
    };
    if got != h || bytes.as_chunks::<4>().0.iter().all(|b| b[3] == 0) {
        return None;
    }
    for b in bytes.as_chunks_mut::<4>().0 {
        b.swap(0, 2);
    }
    // Some extractors leave straight RGB channels, including white in transparent pixels.
    let image = if bytes
        .as_chunks::<4>()
        .0
        .iter()
        .any(|[r, g, b, a]| r.max(g).max(b) > a)
    {
        egui::ColorImage::from_rgba_unmultiplied
    } else {
        egui::ColorImage::from_rgba_premultiplied
    };
    Some(image([w as _, h as _], &bytes))
}

fn small_icon(path: &str) -> Option<egui::ColorImage> {
    unsafe {
        let mut info = SHFILEINFOW::default();
        if SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as _,
            SHGFI_ICON | SHGFI_LARGEICON,
        ) == 0
        {
            return None;
        }
        let icon = info.hIcon;
        let b = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &b, DIB_RGB_COLORS, &mut pixels, None, 0) else {
            let _ = DestroyIcon(icon);
            return None;
        };
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        let ok = DrawIconEx(dc, 0, 0, icon, 32, 32, 0, None, DI_NORMAL).is_ok();
        let _ = GdiFlush();
        let mut rgba = std::slice::from_raw_parts(pixels as *const u8, 4096).to_vec();
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        let _ = DestroyIcon(icon);
        for px in rgba.as_chunks_mut::<4>().0 {
            px.swap(0, 2)
        }
        ok.then(|| egui::ColorImage::from_rgba_premultiplied([32, 32], &rgba))
    }
}
// Windows 11 24H2 can enable standard energy saver without the legacy battery-saver flag.
static ENERGY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);
pub struct EnergyWatch(HPOWERNOTIFY);
impl Drop for EnergyWatch {
    fn drop(&mut self) {
        unsafe {
            let _ = PowerSettingUnregisterNotification(self.0);
        }
    }
}

pub fn watch_saver() -> Option<EnergyWatch> {
    if windows_build() < 26100 {
        return None;
    }
    const STATUS: GUID = GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);
    unsafe extern "system" fn change(
        _: *const std::ffi::c_void,
        kind: u32,
        setting: *const std::ffi::c_void,
    ) -> u32 {
        if kind == PBT_POWERSETTINGCHANGE && !setting.is_null() {
            let data = unsafe { &*setting.cast::<POWERBROADCAST_SETTING>() };
            if data.PowerSetting == STATUS && data.DataLength == 4 && data.Data[0] <= 2 {
                ENERGY.store(data.Data[0], std::sync::atomic::Ordering::Relaxed);
            }
        }
        0
    }
    let mut sub = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(change),
        Context: ptr::null_mut(),
    };
    let mut handle = ptr::null_mut();
    unsafe {
        PowerSettingRegisterNotification(
            &STATUS,
            DEVICE_NOTIFY_CALLBACK,
            HANDLE(ptr::from_mut(&mut sub).cast()),
            &mut handle,
        )
    }
    .ok()
    .ok()?;
    Some(EnergyWatch(HPOWERNOTIFY(handle as isize)))
}

pub fn keep_awake(on: bool) -> Result<()> {
    let mut flags = ES_CONTINUOUS;
    if on {
        flags |= ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED;
    }
    if unsafe { SetThreadExecutionState(flags) }.0 == 0 {
        return Err(Error::from(E_FAIL));
    }
    Ok(())
}
pub fn camera_access() -> Option<bool> {
    let key=RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam").ok()?;
    match key.get_value::<String, _>("Value").ok()?.as_str() {
        "Allow" => Some(true),
        "Deny" => Some(false),
        _ => None,
    }
}
pub fn desktop_icons(toggle: bool) -> Result<bool> {
    use windows::Win32::System::{
        Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IServiceProvider},
        Variant::VARIANT,
    };
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let dir = VARIANT::from(CSIDL_DESKTOP as i32);
        let window = shell.FindWindowSW(
            &dir,
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut 0,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = window
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let view: IFolderView2 = browser.QueryActiveShellView()?.cast()?;
        let mask = FWF_NOICONS.0 as u32;
        let flags = view.GetCurrentFolderFlags()?;
        if toggle {
            view.SetCurrentFolderFlags(mask, !flags & mask)?;
            let after = view.GetCurrentFolderFlags()?;
            if (after ^ flags) & mask == 0 {
                return Err(Error::from(E_FAIL));
            }
            return Ok(after & mask == 0);
        }
        Ok(flags & mask == 0)
    }
}
pub fn saver() -> bool {
    let level = ENERGY.load(std::sync::atomic::Ordering::Relaxed);
    if level != u8::MAX {
        return level != 0;
    }
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status).is_ok() && status.SystemStatusFlag == 1 }
}

#[derive(Clone)]
pub struct Removable {
    pub root: String,
    volume: [u16; 64],
}

impl Removable {
    fn read(root: String) -> Option<Self> {
        if drive_type(&root) != 2 {
            return None;
        }
        let mut volume = [0; 64];
        unsafe {
            use windows::Win32::System::Diagnostics::Debug::*;
            let name = HSTRING::from(&root);
            // Empty readers retain their drive letters after the media is ejected.
            let mut previous = THREAD_ERROR_MODE::default();
            SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut previous)).ok()?;
            let mounted = GetVolumeInformationW(&name, None, Some(&mut 0), None, None, None)
                .and_then(|()| GetVolumeNameForVolumeMountPointW(&name, &mut volume));
            let _ = SetThreadErrorMode(previous, None);
            mounted.ok()?;
        }
        Some(Self { root, volume })
    }
    pub fn list() -> Vec<Self> {
        let drives = unsafe { GetLogicalDrives() };
        (b'A'..=b'Z')
            .filter(|letter| drives & (1 << (*letter - b'A')) != 0)
            .filter_map(|letter| Self::read(format!("{}:\\", char::from(letter))))
            .collect()
    }
    pub fn eject(&self, hwnd: HWND) -> Result<()> {
        // A newly mounted device may reuse the previous drive letter.
        if !Self::read(self.root.clone()).is_some_and(|disk| disk.volume == self.volume) {
            return Err(Error::from(E_INVALIDARG));
        }
        unsafe {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(&self.root), None)?;
            let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
            let popup = CreatePopupMenu()?;
            let result = menu
                .QueryContextMenu(popup, 0, 1, 0x7fff, CMF_NORMAL)
                .ok()
                .and_then(|()| {
                    menu.InvokeCommand(&CMINVOKECOMMANDINFO {
                        cbSize: size_of::<CMINVOKECOMMANDINFO>() as _,
                        hwnd,
                        lpVerb: s!("Eject"),
                        nShow: SW_SHOWNORMAL.0,
                        ..Default::default()
                    })
                });
            let _ = DestroyMenu(popup);
            result
        }
    }
}

#[derive(Clone, Copy)]
pub struct Battery {
    pub level: u8,
    pub ac: bool,
    pub charging: bool,
}
pub fn battery() -> Option<Battery> {
    let mut b = SYSTEM_POWER_STATUS::default();
    unsafe {
        GetSystemPowerStatus(&mut b).ok()?;
    }
    const BATTERY_FLAG_CHARGING: u8 = 8;
    (b.BatteryLifePercent <= 100 && b.BatteryFlag != 128).then_some(Battery {
        level: b.BatteryLifePercent,
        ac: b.ACLineStatus == 1,
        charging: b.BatteryFlag != 255 && b.BatteryFlag & BATTERY_FLAG_CHARGING != 0,
    })
}
pub fn language(h: HWND) -> String {
    unsafe {
        let lang = GetKeyboardLayout(GetWindowThreadProcessId(h, None)).0 as usize as u32 & 65535;
        let mut b = [0; 16];
        let n = GetLocaleInfoW(lang, LOCALE_SISO639LANGNAME2, Some(&mut b));
        let n = if n > 1 {
            n
        } else {
            GetLocaleInfoW(lang, LOCALE_SISO639LANGNAME, Some(&mut b)).max(1)
        } as usize;
        String::from_utf16_lossy(&b[..n - 1]).to_uppercase()
    }
}
fn system_tool(file: &'static str) -> Option<Command> {
    let mut buf = [0u16; 512];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if !(1..buf.len()).contains(&len) {
        return None;
    }
    let mut dir = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    if cfg!(target_arch = "x86")
        && let Some(root) = dir.parent()
    {
        let native = root.join("Sysnative");
        if native.join(file).is_file() {
            dir = native;
        }
    }
    Some(Command::new(dir.join(file)))
}

// Keep Windows' own file selection and confirmation dialog.
pub fn cleanup(drive: &str) -> bool {
    local_path(drive)
        && system_tool("cleanmgr.exe")
            .is_some_and(|mut tool| tool.arg("/d").arg(&drive[..1]).spawn().is_ok())
}

pub fn session(action: veladock::search::SessionCommand) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use veladock::search::SessionCommand::*;
    // A nonzero shutdown timeout implies force-close. Always allow apps to protect unsaved work.
    let args: &[&str] = match action {
        Lock => return unsafe { windows::Win32::System::Shutdown::LockWorkStation() },
        Sleep => {
            return unsafe {
                let mut states = SYSTEM_POWER_CAPABILITIES::default();
                if !GetPwrCapabilities(&mut states) {
                    return Err(Error::from_thread());
                }
                // Only request standby. On a hibernate-only PC Windows can fall back to S4.
                if !(states.SystemS1 || states.SystemS2 || states.SystemS3 || states.AoAc) {
                    return Err(Error::new(
                        E_FAIL,
                        tr("Сон недоступен. Проверьте powercfg /a"),
                    ));
                }
                if SetSuspendState(false, false, false) {
                    Ok(())
                } else {
                    Err(Error::from_thread())
                }
            };
        }
        SignOut => &["/l"],
        Restart => &["/r", "/t", "0"],
        PowerOff => &["/s", "/t", "0"],
    };
    let status = system_tool("shutdown.exe")
        .ok_or_else(Error::from_thread)?
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()
        .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::new(E_FAIL, tr("Windows отклонила команду")))
    }
}

pub fn window_command(
    owner: HWND,
    target: HWND,
    action: veladock::search::WindowCommand,
) -> Result<()> {
    use veladock::search::WindowCommand::*;
    let Some(app) = windows().into_iter().find(|a| a.handle == target) else {
        return Err(Error::new(E_FAIL, tr("Нет активного приложения")));
    };
    let process = pid(target);
    if action == Close
        && !confirm(
            owner,
            &veladock::local_format!("Закрыть окно «{}»?", "Close the “{}” window?", app.title),
        )
    {
        return Ok(());
    }
    if process == 0 || pid(target) != process {
        return Err(Error::new(E_FAIL, tr("Окно уже закрыто")));
    }
    unsafe {
        let show = match action {
            Close => return PostMessageW(Some(target), WM_CLOSE, WPARAM(0), LPARAM(0)),
            Minimize => SW_MINIMIZE,
            Maximize => SW_MAXIMIZE,
            Restore => SW_RESTORE,
        };
        ShowWindowAsync(target, show).ok()?;
        if action != Minimize {
            let _ = SetForegroundWindow(target);
        }
    }
    Ok(())
}

pub fn storage_roots() -> impl Iterator<Item = String> {
    let drives = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(move |letter| drives & (1 << (*letter - b'A')) != 0)
        .map(|letter| format!("{}:\\", char::from(letter)))
        .filter(|path| match drive_type(path) {
            2 => Removable::read(path.clone()).is_some(),
            3 | 6 => true,
            _ => false,
        })
}
pub fn storage(drive: &str) -> Option<(u64, u64)> {
    if !local_path(drive) {
        return None;
    }
    let mut free = 0;
    let mut total = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(drive),
            Some(&mut free),
            Some(&mut total),
            None,
        )
        .ok()?;
    }
    (total > 0).then_some((free, total))
}
pub fn trash() -> Option<(i64, i64)> {
    let mut q = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as _,
        ..Default::default()
    };
    unsafe {
        SHQueryRecycleBinW(None, &mut q).ok()?;
    }
    Some((q.i64NumItems, q.i64Size))
}
pub fn empty_trash(owner: HWND) -> Result<()> {
    unsafe { SHEmptyRecycleBinW(Some(owner), None, 0) }
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub fn startup() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>("VelaDock"))
        .is_ok()
}
pub fn autorun(on: bool) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if on {
        key.set_value(
            "VelaDock",
            &format!("\"{}\"", env::current_exe()?.display()),
        )
    } else {
        key.delete_value("VelaDock")
    }
}
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
pub fn light_theme() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(PERSONALIZE)
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .unwrap_or(1)
        != 0
}
pub fn theme(light: bool) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(PERSONALIZE)?;
    let v = u32::from(light);
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        key.set_value(name, &v)?;
    }
    std::thread::Builder::new()
        .name("system-theme".into())
        .spawn(|| unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("ImmersiveColorSet").as_ptr() as _),
                SMTO_ABORTIFHUNG,
                100,
                None,
            );
        })?;
    Ok(())
}
pub fn windows_build() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
            .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or_default()
    })
}

#[derive(Default)]
pub struct WorkArea(Option<(HWND, [i32; 4], i32)>);
impl WorkArea {
    pub fn reserve(&mut self, h: HWND, bounds: [i32; 4], edge: i32) {
        if self.0 == Some((h, bounds, edge)) {
            return;
        }
        self.clear();
        if edge == 0 {
            return;
        }
        let [left, top, right, bottom] = bounds;
        let mut d = APPBARDATA {
            hWnd: h,
            cbSize: size_of::<APPBARDATA>() as _,
            uCallbackMessage: WM_APP + 78,
            uEdge: if edge < 0 { ABE_BOTTOM } else { ABE_TOP },
            rc: RECT {
                left,
                top,
                right,
                bottom,
            },
            ..Default::default()
        };
        unsafe {
            if SHAppBarMessage(ABM_NEW, &mut d) == 0 {
                return;
            }
            SHAppBarMessage(ABM_QUERYPOS, &mut d);
            if edge < 0 {
                d.rc.top = d.rc.bottom + edge
            } else {
                d.rc.bottom = d.rc.top + edge
            }
            SHAppBarMessage(ABM_SETPOS, &mut d);
        }
        self.0 = Some((h, bounds, edge))
    }
    fn clear(&mut self) {
        if let Some((h, ..)) = self.0.take() {
            let mut d = APPBARDATA {
                hWnd: h,
                cbSize: size_of::<APPBARDATA>() as _,
                ..Default::default()
            };
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &mut d);
            }
        }
    }
}
impl Drop for WorkArea {
    fn drop(&mut self) {
        self.clear()
    }
}
pub struct Thumbnail {
    handle: isize,
    source: SIZE,
    last: Option<(RECT, u8)>,
}
impl Thumbnail {
    pub fn register(dest: HWND, src: HWND) -> Result<Self> {
        unsafe {
            let handle = DwmRegisterThumbnail(dest, src)?;
            Ok(Self {
                handle,
                source: DwmQueryThumbnailSourceSize(handle).unwrap_or_default(),
                last: None,
            })
        }
    }
    pub fn fitted_size(&self, w: i32, h: i32) -> (i32, i32) {
        let SIZE { cx, cy } = self.source;
        if cx <= 0 || cy <= 0 {
            return (w, h);
        }
        let fit = (w as f32 / cx as f32).min(h as f32 / cy as f32);
        (
            (cx as f32 * fit).round().max(1.) as i32,
            (cy as f32 * fit).round().max(1.) as i32,
        )
    }
    pub fn update(&mut self, mut rect: RECT, opacity: u8) -> Result<()> {
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let (width, height) = self.fitted_size(w, h);
        rect.left += (w - width) / 2;
        rect.top += (h - height) / 2;
        rect.right = rect.left + width;
        rect.bottom = rect.top + height;
        if self.last != Some((rect, opacity)) {
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: rect,
                fVisible: (opacity > 0).into(),
                opacity,
                ..Default::default()
            };
            unsafe { DwmUpdateThumbnailProperties(self.handle, &properties)? };
            self.last = Some((rect, opacity));
        }
        Ok(())
    }
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.handle);
        }
    }
}
pub fn close_window(h: HWND) {
    unsafe {
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}
