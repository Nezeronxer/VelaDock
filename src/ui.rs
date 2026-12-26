use crate::{
    controls::{self, Control},
    metrics::{self, Metrics},
    net, radio, shell,
};
use chrono::{Datelike, Local, NaiveDate, Timelike, Utc};
use effects::SwitchUi;
use egui::*;
use std::{collections::HashMap, path::Path, sync::mpsc::Receiver, time::Instant};
use veladock::{
    GROUPS, Settings, THEMES,
    i18n::tr,
    timer::{Cycle, Timer, duration, stopwatch},
};
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

#[derive(PartialEq, Eq)]
enum Face {
    Standard,
    Inline,
    Preview,
}

pub struct Dock {
    popup: effects::Popup,
    pub composed: bool,
    pub animate: bool,
    light_theme: bool,
    night: Option<crate::display::Night>,
    capture: Option<crate::screen::Capture>,
    pub picker: Option<crate::screen::Picker>,
    recent: recent::Recents,
    shot: shots::Shot,
    walls: wallpaper::Gallery,
    hover: Option<(HWND, Instant)>,
    hint: Option<(Id, f64)>,
    previews: Vec<files::Preview>,
    preview_left: Option<Instant>,
    preview_page: usize,
    pub cfg: Settings,
    pub hwnd: HWND,
    pub taskbar: shell::Taskbar,
    pub monitors: usize,
    pub screen_width: f32,
    height: f32,
    height_motion: veladock::motion::Tween,
    pub anchor: Option<f32>,
    pub geometry: [f32; 4],
    pub frame_pointer: Pos2,
    selected_tile: Option<usize>,
    profile_selection: usize,
    confirm_remove: bool,
    collapsed: bool,
    resizing: Option<(i32, f32)>,
    pub bounds: [i32; 4],
    pub backend: String,
    pub glass_mode: Option<i32>,
    pub page: String,
    pub quit: bool,
    rx: Receiver<Metrics>,
    demand: std::sync::Arc<std::sync::atomic::AtomicU8>,
    cover: Option<TextureHandle>,
    m: Metrics,
    mixer: Option<crate::audio::Mixer>,
    last: HWND,
    apps: Vec<shell::App>,
    pins: Vec<String>,
    resolved: HashMap<String, String>,
    launchers: Vec<veladock::launcher::Item>,
    launch: apps::State,
    pub lens: veladock::motion::Magnifier,
    tiles: veladock::motion::Row,
    pub raised: [f32; 3],
    app_menu: Option<(String, Option<HWND>, bool)>,
    recent_window: HWND,
    icons: files::Images,
    since: Instant,
    now: u64,
    last_save: u64,
    saved: Vec<u8>,
    pub alarm: String,
    alarm_until: u64,
    messages: std::collections::VecDeque<(String, usize)>,
    next_event: i64,
    reminders: veladock::timer::Reminders,
    pub recording: Option<crate::recorder::Recording>,
    last_memo: Option<std::path::PathBuf>,
    watch: Timer,
    timer: Timer,
    pomo: Timer,
    cycle: Cycle,
    group: usize,
    filter: String,
    edit: String,
    query: String,
    fx: [String; 2],
    selected: NaiveDate,
    weekly: bool,
    sites: Option<controls::sites::Monitor>,
    event_time: [u32; 2],
    calendar_service: usize,
    calendar_options: bool,
    err: String,
    brightness: crate::display::Backlight,
    storage: Option<(u64, u64)>,
    scan: Option<veladock::storage::Scan>,
    bin: Option<(i64, i64)>,
    command: String,
    smart: search::Search,
    phone: phone::Phone,
    programs: Vec<String>,
    shortcuts: gallery::Shortcuts,
    pub feeds: net::Feeds,
    system_action: Option<(Control, Receiver<controls::Output>)>,
    tray_state: tray::Tray,
    radio_tab: usize,
    switches: switches::Switches,
    pub saver: bool,
    batteries: radio::Batteries,
    radios: radio::State,
    updating: Option<Receiver<Result<radio::State, String>>>,
    token: String,
    client: String,
    client_secret: String,
    login: Option<net::auth::Login>,
    permission: Option<crate::notifications::Permission>,
    release_check: Option<Receiver<net::Release>>,
    release: Option<net::Release>,
    mail: online::Mailbox,
    context: String,
    drag: Option<String>,
    grab_x: f32,
    offset: f32,
}
impl Dock {
    pub fn new(cfg: Settings, hwnd: HWND) -> Self {
        let demand = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(metrics::demand(
            &cfg, false,
        )));
        let mut d = Self {
            popup: Default::default(),
            walls: Default::default(),
            composed: false,
            animate: shell::animations(),
            light_theme: shell::light_theme(),
            night: None,
            capture: None,
            picker: None,
            recent: Default::default(),
            shot: Default::default(),
            hover: None,
            hint: None,
            previews: vec![],
            preview_left: None,
            preview_page: 0,
            height: f32::from(cfg.height()),
            height_motion: veladock::motion::Tween::new(f32::from(cfg.height())),
            release_check: cfg.check_updates.then(net::check_release),
            release: None,
            cfg,
            hwnd,
            taskbar: shell::Taskbar::new(),
            monitors: 1,
            bounds: [0; 4],
            backend: String::new(),
            glass_mode: None,
            page: String::new(),
            quit: false,
            rx: metrics::sample(demand.clone()),
            demand,
            cover: None,
            m: Metrics {
                power: shell::battery(),
                ..Default::default()
            },
            mixer: None,
            last: shell::foreground(),
            apps: vec![],
            pins: shell::pinned(),
            resolved: HashMap::new(),
            launchers: vec![],
            launch: Default::default(),
            lens: Default::default(),
            tiles: Default::default(),
            raised: [0.; 3],
            app_menu: None,
            recent_window: HWND::default(),
            icons: files::Images::new(),
            since: Instant::now(),
            now: 0,
            last_save: 0,
            saved: vec![],
            alarm: String::new(),
            alarm_until: 0,
            messages: Default::default(),
            next_event: 0,
            reminders: Default::default(),
            recording: None,
            last_memo: None,
            watch: Timer::default(),
            timer: Timer::default(),
            pomo: Timer::default(),
            cycle: Cycle::default(),
            screen_width: 1024.,
            anchor: None,
            geometry: [0.; 4],
            frame_pointer: Pos2::ZERO,
            selected_tile: None,
            profile_selection: 0,
            confirm_remove: false,
            collapsed: false,
            resizing: None,
            group: 0,
            filter: String::new(),
            edit: String::new(),
            query: String::new(),
            fx: Default::default(),
            selected: Local::now().date_naive(),
            weekly: false,
            sites: None,
            event_time: [12, 0],
            calendar_service: 0,
            calendar_options: false,
            err: String::new(),
            brightness: Default::default(),
            storage: None,
            scan: None,
            bin: None,
            command: String::new(),
            smart: Default::default(),
            phone: Default::default(),
            programs: vec![],
            shortcuts: Default::default(),
            feeds: net::Feeds::default(),
            system_action: None,
            tray_state: Default::default(),
            radio_tab: 0,
            switches: Default::default(),
            saver: shell::saver(),
            batteries: Default::default(),
            radios: Default::default(),
            updating: None,
            token: String::new(),
            client: String::new(),
            client_secret: String::new(),
            mail: Default::default(),
            login: None,
            permission: None,
            context: String::new(),
            drag: None,
            grab_x: 0.,
            offset: 0.,
        };
        if d.cfg.talk_key
            || d.cfg
                .layout
                .iter()
                .any(|id| matches!(id.as_str(), "Talk" | "Search" | "Smart Search"))
        {
            d.shortcuts.scan();
        }
        d.refresh();
        d.apply_taskbar();
        d
    }
    pub fn taskbar_mode(&self) -> usize {
        if matches!(self.system_action, Some((Control::Tray, _))) {
            0
        } else if self.cfg.mode == 1 && self.taskbar.conflict {
            2
        } else {
            self.cfg.mode
        }
    }
    fn apply_taskbar(&mut self) {
        let target = self.taskbar_mode();
        if let Err(e) = self.taskbar.apply(target) {
            self.cfg.mode = 0;
            self.err = e.to_string();
        }
    }
    pub fn pin(&mut self, path: String) {
        self.cfg.hidden_pins.retain(|p| p != &path);
        if !self.cfg.pins.contains(&path)
            && (!self.cfg.apps.windows_pins || !self.pins.contains(&path))
        {
            self.cfg.pins.push(path);
        }
        if !self.cfg.layout.iter().any(|w| w == "Apps") {
            self.cfg.insert("Apps", 0)
        }
    }
    fn unpin(&mut self, path: &str) {
        self.cfg.pins.retain(|p| p != path);
        self.cfg.apps.detach(path);
        if self.pins.iter().any(|p| p == path) && !self.cfg.hidden_pins.iter().any(|p| p == path) {
            self.cfg.hidden_pins.push(path.into());
        }
    }
    fn regroup(&mut self) {
        let pins = self
            .pins
            .iter()
            .filter(|p| {
                self.cfg.apps.windows_pins
                    && !self.cfg.hidden_pins.contains(p)
                    && !self.cfg.pins.contains(p)
            })
            .chain(&self.cfg.pins);
        let resolved = &mut self.resolved;
        for path in pins.clone() {
            if !resolved.contains_key(path) {
                resolved.insert(
                    path.clone(),
                    shell::link_target(path).unwrap_or_else(|| path.clone()),
                );
            }
        }
        self.launchers = self.cfg.apps.arrange(veladock::launcher::group(
            pins.map(|p| (p.as_str(), resolved[p].as_str())),
            self.apps.iter().map(|a| a.path.as_str()),
        ));
    }
    fn launcher_window(&self, i: usize) -> Option<&shell::App> {
        let item = self.launchers.get(i.checked_sub(1)?)?;
        let mut apps = item.windows.iter().filter_map(|idx| self.apps.get(*idx));
        apps.clone()
            .find(|a| a.handle == self.last)
            .or_else(|| apps.next())
    }
    fn refresh(&mut self) {
        self.demand.store(
            metrics::demand(&self.cfg, self.page == "widgets"),
            std::sync::atomic::Ordering::Relaxed,
        );
        let apps = shell::windows();
        self.apps
            .retain(|a| apps.iter().any(|x| x.handle == a.handle));
        for a in apps {
            if let Some(old) = self.apps.iter_mut().find(|x| x.handle == a.handle) {
                *old = a
            } else {
                self.apps.push(a)
            }
        }
        if self.now.is_multiple_of(15) && self.layout_has("Apps") {
            self.pins = shell::pinned();
        }
        self.launch
            .attention
            .retain(|h, _| self.apps.iter().any(|a| a.handle.0.addr() == *h));
        self.regroup();
        if self.cfg.mode == 1 && self.now.is_multiple_of(3) {
            self.taskbar.detect_conflict();
        }
        if self.taskbar_mode() != 0
            && let Err(e) = self.taskbar.ensure_guard()
        {
            self.cfg.mode = 0;
            self.err = e.to_string();
            self.apply_taskbar();
        }
        self.taskbar.refresh();
        if self.layout_has("Storage") || self.page == "widgets" {
            self.storage = shell::storage(&self.cfg.drive);
        }
        self.recent.refresh(
            self.now,
            self.layout_has("Downloads"),
            self.layout_has("Recent Screenshots"),
            self.layout_has("Screenshot Capture"),
        );
        if self.layout_has("Recycle Bin") {
            self.bin = shell::trash();
        }
        if self.layout_has("Recently Opened") {
            let front = shell::foreground();
            let path = if self.recent_window != front && front != self.hwnd {
                self.apps
                    .iter()
                    .find(|a| a.handle == front)
                    .map(|a| a.path.as_str())
                    .filter(|p| shell::local_path(p))
            } else {
                None
            };
            if path.is_some() {
                self.recent_window = front;
            }
            veladock::launcher::record(&mut self.cfg.recent, path, Local::now());
        }
        if self.layout_has("Device Batteries") {
            self.batteries.tick(self.now);
        }
        self.feeds.tick(&self.cfg);
    }
    fn layout_has(&self, id: &str) -> bool {
        self.cfg.layout.iter().any(|x| x == id) || self.page == id
    }
    fn save(&mut self) {
        if let Ok(bytes) = serde_json::to_vec(&self.cfg)
            && bytes != self.saved
        {
            match self.cfg.save(&shell::home().join("settings.json")) {
                Ok(()) => self.saved = bytes,
                Err(e) => self.err = e.to_string(),
            }
        }
        self.last_save = self.now;
    }
    fn millis(&self) -> u64 {
        self.since.elapsed().as_millis() as u64
    }
    fn advance(&mut self) {
        self.cycle.next_phase();
        self.pomo.reset();
        self.toggle("Pomodoro");
    }
    fn clock_action(&mut self, id: &str) {
        match id {
            "Pomodoro" => self.advance(),
            "Timer" => self.timer.reset(),
            _ => self.watch.lap(self.millis()),
        }
    }
    fn record(&mut self) {
        if let Some(mut rec) = self.recording.take() {
            match rec.stop() {
                Ok(path) => {
                    self.last_memo = Some(path);
                    self.alarm = tr("Запись сохранена").into();
                    self.alarm_until = self.now + 3;
                }
                Err(e) => {
                    self.page = "Recorder".into();
                    self.err = veladock::local_format!(
                        "Проверьте микрофон и доступ к папке записей. {e}",
                        "Check microphone access and the recordings folder. {e}"
                    );
                }
            }
        } else {
            self.err.clear();
            self.recording = Some(crate::recorder::Recording::start());
        }
    }
    pub fn tick(&mut self) -> bool {
        self.shortcuts.update(&mut self.programs);
        self.listen();
        if self
            .phone
            .session
            .as_ref()
            .is_some_and(|s| s.left() == 0 || !self.cfg.layout.iter().any(|id| id == "Phone"))
        {
            self.phone.stop();
        }
        if self
            .recording
            .as_ref()
            .is_some_and(|rec| rec.finished() || !self.cfg.layout.iter().any(|id| id == "Recorder"))
        {
            self.record();
        }
        let h = shell::foreground();
        if h != self.hwnd && !h.is_invalid() {
            self.last = h
        }
        if let Some((_, rx)) = &self.system_action {
            match rx.try_recv() {
                Ok(controls::Output::Icons(icons)) => {
                    self.system_action = None;
                    self.tray_state.set(icons, &mut self.cfg.tray);
                    self.go("Tray");
                }
                Ok(controls::Output::Message(message)) => {
                    self.system_action = None;
                    if !message.is_empty() {
                        self.alarm = message;
                        self.alarm_until = self.now + 3;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.system_action = None,
                _ => {}
            }
        }
        self.apply_taskbar();
        let now = self.since.elapsed().as_secs();
        let dt = now - self.now;
        let ms = self.millis();
        let mut elapsed = (self.layout_has("Brightness") || self.brightness.active_request())
            && self.brightness.tick(self.hwnd, now);
        for target in shell::apps::take_flashes() {
            if target != self.last && self.apps.iter().any(|app| app.handle == target) {
                self.launch
                    .attention
                    .entry(target.0.addr())
                    .or_insert_with(Instant::now);
                elapsed = true;
            }
        }
        elapsed |= self.switch_tick(now);
        elapsed |= self.launch.attention.remove(&self.last.0.addr()).is_some();
        if self.timer.running() && self.timer.remaining_seconds(ms, self.cfg.timer) == 0 {
            self.timer.reset();
            self.messages.push_back((tr("Таймер завершён").into(), 0));
            elapsed = true;
        }
        if self.pomo.running()
            && self
                .pomo
                .remaining_seconds(ms, self.cycle.seconds(&self.cfg))
                == 0
        {
            if !self.cycle.resting() {
                let day = self
                    .cfg
                    .days
                    .entry(Local::now().date_naive().to_string())
                    .or_default();
                day.rounds = day.rounds.saturating_add(1);
                let stamp = Local::now();
                day.rounds_at
                    .push((stamp.hour() * 60 + stamp.minute()) as u16);
            }
            self.advance();
            let message = if self.cycle.resting() {
                tr("Время отдохнуть")
            } else {
                tr("Начало фокуса")
            };
            self.messages.push_back((message.into(), 1));
            elapsed = true;
        }
        if dt == 0 {
            return elapsed;
        }
        self.now = now;
        if self.page == "saved" && now >= self.shot.until {
            self.dismiss();
        }
        self.animate = shell::animations();
        self.saver = shell::saver();
        if self.layout_has("Theme Toggle")
            || matches!(self.page.as_str(), "widgets" | "display_mode")
            || self.night.is_some()
        {
            self.light_theme = shell::light_theme();
            if self.light_theme || self.night.as_ref().is_some_and(|night| !night.active()) {
                self.night = None;
            }
        }
        self.poll_login();
        if let Some(check) = &self.release_check {
            use std::sync::mpsc::TryRecvError;
            let result = match check.try_recv() {
                Ok(status) => Some(status),
                Err(TryRecvError::Disconnected) => Some(Err(tr("Нет ответа от GitHub").into())),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(status) = result {
                self.release_check = None;
                if let Ok(Some(tag)) = &status
                    && self.alarm.is_empty()
                {
                    self.alert(&veladock::local_format!(
                        "Вышла VelaDock {tag}",
                        "VelaDock {tag} available"
                    ));
                }
                self.release = Some(status);
            }
        }
        if matches!(self.page.as_str(), "Audio Output" | "Microphone") {
            self.refresh_mixer();
        } else {
            self.mixer = None;
        }
        if now >= self.alarm_until {
            self.alarm.clear();
        }
        while let Ok(m) = self.rx.try_recv() {
            if m.song.title != self.m.song.title
                || m.song.artist != self.m.song.artist
                || m.song.cover.is_none()
            {
                self.cover = None;
            }
            self.m = m
        }
        self.refresh();
        let time = Local::now();
        self.check_reminders(time);
        self.wallpaper_tick(time.date_naive());
        let date = time.format("%F").to_string();
        if !(self.cfg.track && self.cfg.track_sites) {
            self.sites = None;
        }
        if self.cfg.track && shell::active() && self.last == h {
            let path = shell::exe(h);
            if let Some(app) = Path::new(&path).file_name() {
                let day = self.cfg.days.entry(date).or_default();
                let app = app.to_string_lossy();
                let seconds = dt.min(6) as u32;
                day.track(time.hour() as _, &app, seconds);
                if self.cfg.track_sites
                    && let Some(host) = controls::sites::Monitor::sample(&mut self.sites, h, &app)
                {
                    day.track_site(host, seconds);
                }
            }
            while self.cfg.days.len() > 365 {
                self.cfg.days.pop_first();
            }
        }
        if self.now - self.last_save >= if self.page.is_empty() { 15 } else { 2 } {
            self.save()
        }
        true
    }
    fn alert(&mut self, label: &str) {
        self.alarm = label.into();
        // A native dialog may have paused tick while the user was deciding.
        self.alarm_until = self.since.elapsed().as_secs() + 4;
    }
    pub fn height(&self) -> f32 {
        self.height.round()
    }
    pub fn changing_size(&self) -> bool {
        self.height != f32::from(self.cfg.height())
    }
    pub fn step_height(&mut self) {
        let goal = f32::from(self.cfg.height());
        let duration = if self.animate && self.cfg.style.height == 0 {
            0.2
        } else {
            0.
        };
        self.height = self.height_motion.update(
            self.since.elapsed().as_secs_f64(),
            goal,
            duration,
            veladock::motion::OUT,
        );
    }
    fn inset(&self) -> f32 {
        self.cfg.style.inset(self.height())
    }
    fn tile_height(&self) -> f32 {
        self.height() - 2. * self.inset()
    }
    fn gutters(&self) -> f32 {
        36. + 2. * self.inset() + self.profile_width()
    }
    fn tile_width(&self, id: &str) -> f32 {
        let h = self.tile_height() + 8.;
        let ratio = match id {
            "Apps" => {
                return (self.launchers.len() + usize::from(self.cfg.style.start)).max(1) as f32
                    * (h - 9.)
                    + 8.;
            }
            "CPU"
            | "RAM"
            | "Battery"
            | "Battery Dots"
            | "Battery Ring"
            | "Battery Gauge"
            | "Battery Core"
            | "Day Number"
            | "Analog Minimal"
            | "Analog Classic"
            | "Analog Classic Dark"
            | "Now Playing Mini"
            | "Recycle Bin"
            | "Language"
            | "Keyboard"
            | "Notifications"
            | "Show Desktop"
            | "Theme Toggle"
            | "Do Not Disturb"
            | "Wallpaper Gallery" => 1.,
            "Tray" if !self.cfg.tray.is_empty() => 0.62 * (self.cfg.tray.len() + 1) as f32,
            "Tray" => 1.,
            "System Stats" => 1.96,
            "World Clock" => 3.65,
            "Weather Forecast" => 4.55,
            "Recent Screenshots" => 3.,
            "Downloads" => 3.4,
            "Stock" => 2.6,
            "Metric" => 3.1,
            "Screenshot Capture" if self.layout_has("Recent Screenshots") => 2.5,
            "Screenshot Capture" => 2.55 + 0.78 * self.recent.shots().len() as f32,
            "Now Playing" | "7 Days" => 4.2,
            "Now Playing Bar" => 3.7,
            "Now Playing (compact)" => 3.1,
            "Hourly" | "Today & Forecast" => 3.95,
            "Day Timeline" => 5.2,
            "Clock" if self.cfg.seconds && self.cfg.use12 => 2.8,
            "Clock" if self.cfg.seconds || self.cfg.use12 => 2.4,
            "Clock & Weather" => 1.2,
            "World Clocks" => 0.94 * self.cfg.clock_count as f32,
            "Flip Clock" | "Date" => 2.45,
            "Weather Details" | "Weather Status" | "Sunrise & Sunset" | "Stock Watchlist"
            | "Currency" | "GitHub Activity" | "Stock Chart" | "Crypto" | "AI Limits" => 3.35,
            name if veladock::usage::SOURCES.contains(&name) => 3.35,
            "World Time" | "Temperature" | "Network" | "Polar Overview" => 3.2,
            "DeepSeek Balance" => 3.65,
            "Device Batteries" => {
                1.1 * ((self.batteries.levels.len() + usize::from(self.m.power.is_some()))
                    .clamp(1, 4) as f32)
            }
            "Quick Toggles" => 0.58 * veladock::quick::width(&self.buttons()),
            "Recorder" => 2.25,
            "Talk" => 1.65,
            "Smart Search" => 2.8,
            "Timer" | "Stopwatch" | "Pomodoro" => 2.85,
            "Clock" | "Weather" | "Microphone" => 1.95,
            _ => 2.8,
        };
        ratio * h
    }
    fn content_width(&self) -> f32 {
        self.cfg
            .layout
            .iter()
            .map(|w| self.tile_width(w) + f32::from(self.cfg.style.spacing))
            .sum::<f32>()
            + self.gutters()
    }
    pub fn fit_initial_layout(&mut self, screen: f32) {
        if shell::codex_sessions().is_some() || shell::chatgpt_installed() {
            self.cfg.insert("ChatGPT Usage", 1);
        }
        if self.m.power.is_none() {
            self.cfg.layout.retain(|id| id != "Battery");
        }
        // Keep launchers in view while Explorer is still restoring its windows.
        let margin = self.tile_height() - 1.;
        for optional in ["Year Progress", "Screen Time", "CPU", "RAM", "Audio Output"] {
            if self.content_width() + margin <= screen {
                break;
            }
            self.cfg.layout.retain(|id| id != optional);
        }
        if self.content_width() >= screen {
            self.cfg.insert("Clock", 0);
        }
    }
    pub fn width_for(&self, screen: f32) -> f32 {
        if self.collapsed && self.alarm.is_empty() {
            return self.height().min(screen);
        }
        let alert = if self.alarm.is_empty() { 0. } else { 215. };
        (self.cfg.style.strip_width(self.content_width(), screen) + alert).min(screen)
    }
    fn width(&self) -> f32 {
        self.width_for(self.screen_width)
    }
    fn accent(&self) -> Color32 {
        let [r, g, b] = self.cfg.style.accent;
        rgb(r, g, b)
    }
    fn app_slot(&self, x: f32) -> usize {
        self.lens
            .nearest(x - 4.)
            .unwrap_or(((x - 4.) / (self.tile_height() - 1.)) as usize)
    }
    fn app_at(&self, slot: usize) -> usize {
        let start = self
            .cfg
            .apps
            .start_slot(&self.launchers, self.cfg.style.start);
        if slot == start {
            0
        } else {
            slot + usize::from(slot < start)
        }
    }
    fn app_position(&self, x: f32) -> usize {
        self.app_at(self.app_slot(x))
    }
    pub fn popup_width(&self) -> f32 {
        if calendar::opens(&self.page) {
            return if self.calendar_options { 780. } else { 360. };
        }
        match self.page.as_str() {
            s if s.starts_with("Now Playing") => 432.,
            "widgets" => 1152.,
            "saved" => 358.,
            "Downloads" => 418.,
            "Storage" => 394.,
            "Recycle Bin" | "Recently Opened" => 354.,
            "Stock" | "Stock Chart" | "Stock Watchlist" => 388.,
            "Wallpaper Gallery" => 1060.,
            "preview" => 16. + 248. * self.preview_apps().count().clamp(1, 3) as f32,
            "from" | "to" => 400.,
            "menu" if self.context.is_empty() => 248.,
            "menu" => 310.,
            "profiles" => 320.,
            "settings" | "display_mode" => 340.,
            "options" => 650.,
            _ => 510.,
        }
    }
    pub fn popup_height(&self) -> f32 {
        if calendar::opens(&self.page) {
            return 556.;
        }
        match self.page.as_str() {
            "widgets" | "Wallpaper Gallery" => 640.,
            "saved" => 70.,
            "Downloads" => self.recent.height(),
            "Storage" => 530.,
            "Quick Toggles" if self.radio_tab == veladock::quick::CAMERA => 312.,
            "Quick Toggles" => 390.,
            "Recycle Bin" => 310.,
            "Recently Opened" => 94. + self.cfg.recent.len().clamp(2, 7) as f32 * 46.,
            "Stock" | "Stock Chart" | "Stock Watchlist" => 488.,
            "DeepSeek Balance" => {
                350. + self
                    .feeds
                    .values
                    .get("DeepSeek Balance")
                    .map_or(0., |c| c.rows.len().min(8) as f32 * 18.)
            }
            "from" | "to" => 416.,
            s if s.starts_with("Now Playing") => 218.,
            "Audio Output" | "Microphone" => self.mixer.as_ref().map_or(214., |m| {
                (208. + 26. * m.outputs.len() as f32 + 34. * m.channels.len().max(1) as f32)
                    .min(425.)
            }),
            "profiles" => (108. + self.cfg.profiles.len() as f32 * 31.).min(435.),
            "menu" => {
                let base = if self.context == "Apps" && self.app_menu.is_some() {
                    (446. + 28. * self.launch.docs.len() as f32).min(568.)
                } else if self.context == "Tray"
                    || matches!(
                        self.context.as_str(),
                        "Screenshot Capture" | "Recent Screenshots"
                    ) && self.shot.path.is_some()
                {
                    316.
                } else if self.context.is_empty() {
                    if self.cfg.style.locked { 197. } else { 232. }
                } else {
                    271.
                };
                if self.cfg.profiles.len() > 1 {
                    base + 33. * self.cfg.profiles.len().div_ceil(3).min(3) as f32
                } else {
                    base
                }
            }
            "display_mode" => {
                if self.err.is_empty() {
                    214.
                } else {
                    264.
                }
            }
            "settings" => 400.,
            "options" | "Smart Search" | "Phone" | "Talk" | "Timer" | "Pomodoro" => 505.,
            "Screen Time" | "Day Timeline" | "Todos" | "Notes" | "Gmail" => 500.,
            "preview" => {
                if self.preview_apps().count() > 3 {
                    212.
                } else {
                    185.
                }
            }
            "group" | "stack" | "recycle" => self.file_height(),
            _ => 350.,
        }
    }
    pub fn dismiss(&mut self) {
        self.anchor = None;
        self.launch.stop_drag();
        self.shot = Default::default();
        self.launch.docs.clear();
        self.stop_previews();
        self.launch.pending.clear();
        self.smart.listening = None;
        self.token.clear();
        self.client.clear();
        self.client_secret.clear();
        self.mail = Default::default();
        self.hover = None;
        self.hint = None;
        self.drag = None;
        if !self.page.is_empty() {
            self.page.clear();
            self.save();
        }
    }
    fn go(&mut self, id: &str) {
        if id != "menu" {
            self.collapsed = false;
        }
        self.launch.pending.clear();
        self.stop_previews();
        self.page = if self.page == id {
            String::new()
        } else {
            id.to_owned()
        };
        self.token.clear();
        self.client.clear();
        self.client_secret.clear();
        self.mail = Default::default();
        self.edit.clear();
        self.err.clear();
        if !matches!(
            self.page.as_str(),
            "Screenshot Capture" | "Recent Screenshots" | "menu"
        ) {
            self.shot = Default::default();
        }
        if self.page == "Wallpaper Gallery" {
            self.wallpaper_open();
        }
        if self.page == "Quick Toggles" && self.updating.is_none() {
            self.radios = Default::default();
            self.updating = Some(radio::start(self.radio_tab, radio::Action::Read));
        }
        if matches!(id, "Audio Output" | "Microphone") {
            self.refresh_mixer();
        }
        if id == "Brightness" {
            self.brightness.refresh()
        }

        if id == "Phone" && self.phone.session.is_none() {
            self.phone.scan();
        }
        if id == "Smart Search" {
            self.start_search();
        }
        if matches!(self.page.as_str(), "Commands" | "widgets") {
            self.shortcuts.scan()
        }
        if calendar::opens(id) || matches!(id, "Day Timeline" | "Screen Time") {
            self.calendar_options = false;
            self.selected = Local::now().date_naive();
            self.event_time = [(Local::now().hour() + 1) % 24, 0];
        }
        self.confirm_remove = false;
        if id == "profiles" {
            self.profile_selection = self.cfg.active;
        }
        if id == "widgets" {
            self.selected_tile = None;
            self.filter.clear()
        }
        if self.page.is_empty() {
            self.save();
        }
    }

    fn finish_shot(&mut self, ctx: &Context, img: image::RgbaImage) {
        match crate::screen::save(ctx, &img) {
            Ok(path) => {
                self.anchor = None;
                self.go("saved");
                self.shot.until = self.now + 4;
                self.shot.path = Some(path.to_string_lossy().into_owned());
                self.recent.captured(path);
            }
            Err(e) => self.alert(&short(&e, 26)),
        }
    }
    pub fn live_glass(&self) -> bool {
        self.cfg.theme == 0 && !self.cfg.style.recordings && self.cfg.style.clear == 0
    }
    fn light_tile(&self) -> bool {
        self.cfg.style.clear == 2 || (self.cfg.style.clear == 0 && self.cfg.theme == 3)
    }
    fn background(&self) -> Color32 {
        if self.composed && self.cfg.style.clear != 0 {
            return Color32::TRANSPARENT;
        }
        [
            if self.composed && self.cfg.style.recordings {
                rgb(24, 37, 55).gamma_multiply(f32::from(self.cfg.opacity) / 100.)
            } else {
                rgb(26, 38, 52)
            },
            if self.composed {
                rgb(60, 75, 98).gamma_multiply(self.cfg.opacity as f32 / 100.)
            } else {
                rgb(60, 75, 98)
            },
            rgb(13, 14, 16),
            rgb(248, 248, 252),
            rgb(18, 19, 44),
        ][self.cfg.theme]
    }
    fn backdrop(&self, ui: &Ui, glass: &mut crate::screen::Glass, hwnd: HWND, r: Rect) {
        let radius = self.cfg.style.radius;
        if !glass.render(ui, hwnd, r, self.live_glass(), radius, self.saver) {
            ui.painter().rect_filled(r, radius, self.background());
            if self.composed && self.cfg.style.clear != 0 {
                let menu = if self.collapsed && self.alarm.is_empty() {
                    r.shrink(self.inset())
                } else {
                    let center = r.right_center() - vec2(17.5 + self.inset(), 0.);
                    Rect::from_center_size(center, vec2(31., self.tile_height()))
                };
                let fill = if self.light_tile() {
                    rgb(248, 248, 250)
                } else {
                    Color32::from_rgba_unmultiplied(23, 22, 36, 224)
                };
                ui.painter().rect_filled(menu, radius, fill);
                ui.painter().rect_stroke(
                    menu,
                    radius,
                    Stroke::new(1., Color32::from_white_alpha(34)),
                    StrokeKind::Inside,
                );
            }
            return;
        }
        let tint = self.cfg.opacity.saturating_mul(2);
        ui.painter()
            .rect_filled(r, radius, Color32::from_rgba_unmultiplied(18, 28, 38, tint));
        ui.painter().rect_stroke(
            r,
            radius,
            Stroke::new(1.0_f32, Color32::from_white_alpha(66)),
            StrokeKind::Inside,
        );
    }
    // A single dock owns the timers, shortcuts, connections and editable state on all screens.
    pub fn mirror(&mut self, ctx: &Context, glass: &mut crate::screen::Glass, hwnd: HWND) {
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let mut r = ui.max_rect();
            self.backdrop(ui, glass, hwnd, r);
            if self.collapsed && self.alarm.is_empty() {
                text(ui, r.center(), "•••", 16., ui.visuals().text_color());
                return;
            }
            let margin = 33. + self.inset() + self.profile_width();
            text(
                ui,
                r.right_center() - vec2(18. + self.inset(), 0.),
                "•••",
                15.,
                ui.visuals().text_color(),
            );
            if self.profile_width() > 0. {
                let p = r.right_center() - vec2(49. + self.inset(), 0.);
                ui.painter().circle_filled(p, 12., self.accent());
                text(
                    ui,
                    p,
                    &(self.cfg.active + 1).to_string(),
                    13.,
                    Color32::WHITE,
                );
            }
            if !self.alarm.is_empty() {
                let a = Rect::from_min_size(r.min + vec2(4., 3.), vec2(207., r.height() - 6.));
                ui.painter().rect_filled(a, 12, self.accent());
                text(ui, a.center(), &short(&self.alarm, 23), 14., Color32::WHITE);
                r.min.x += 215.;
            }
            let content = self.content_width();
            let mut x = r.left() + self.inset() + 1. + self.cfg.style.offset(r.width() - content)
                - self.offset.min((content - r.width()).max(0.));
            ui.set_clip_rect(Rect::from_min_max(
                r.min + vec2(self.inset() + 1., 0.),
                r.max - vec2(margin, 0.),
            ));
            for id in self.cfg.layout.clone() {
                let width = self.tile_width(&id);
                self.paint(
                    ui,
                    Rect::from_min_size(
                        pos2(x, r.top() + self.inset()),
                        vec2(width, self.tile_height()),
                    ),
                    &id,
                    false,
                    Face::Standard,
                );
                x += width + f32::from(self.cfg.style.spacing);
            }
        });
    }
    pub fn ui(&mut self, ctx: &Context, glass: &mut crate::screen::Glass) {
        if self.cover.is_none()
            && let Some(img) = self.m.song.cover.as_ref()
        {
            self.cover = Some(ctx.load_texture("artwork", img.clone(), TextureOptions::LINEAR));
        }
        use crate::screen::{self, Capture, Selection};
        if let Some(picker) = self.picker.as_mut() {
            if let Some(result) = picker.show(ctx) {
                self.picker = None;
                if let Selection::Save(img) = result {
                    self.finish_shot(ctx, img);
                }
                ctx.request_repaint();
            }
            return;
        }
        if let Some(kind) = self.capture.take() {
            match glass.grab(self.hwnd, self.bounds) {
                Ok(img) if kind == Capture::Screen => self.finish_shot(ctx, img),
                Ok(img) => {
                    self.picker = Some(screen::Picker::new(ctx, img, kind, self.bounds));
                    ctx.request_repaint();
                    return;
                }
                Err(e) => self.alert(&short(&e, 26)),
            }
        }
        self.reset_previews();
        if self.scan.as_ref().is_some_and(|scan| {
            !scan.valid(Path::new(&self.cfg.drive)) || (!scan.done() && self.page != "Storage")
        }) {
            self.scan = None;
        }
        let light = self.cfg.theme == 3;
        if ctx.style().visuals.dark_mode == light
            || ctx.style().visuals.override_text_color.is_none()
        {
            let mut visuals = if light {
                Visuals::light()
            } else {
                Visuals::dark()
            };
            visuals.override_text_color = Some(if light {
                rgb(23, 24, 31)
            } else {
                rgb(245, 246, 250)
            });
            visuals.window_corner_radius = CornerRadius::same(16);
            for state in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
                &mut visuals.widgets.open,
            ] {
                state.corner_radius = CornerRadius::same(8);
                state.bg_stroke = Stroke::NONE;
            }
            if !light {
                visuals.extreme_bg_color = rgb(15, 18, 27);
                visuals.widgets.inactive.bg_fill = rgb(43, 48, 63);
                visuals.widgets.inactive.weak_bg_fill = rgb(43, 48, 63);
                visuals.widgets.hovered.weak_bg_fill = rgb(58, 65, 84);
            }
            ctx.set_visuals(visuals);
            ctx.style_mut(|s| s.spacing.button_padding = vec2(9., 5.));
        }
        let accent = self.accent();
        let selection = accent.gamma_multiply(if light { 0.22 } else { 0.44 });
        if ctx.style().visuals.selection.bg_fill != selection {
            ctx.style_mut(|s| {
                s.visuals.selection.bg_fill = selection;
                s.visuals.hyperlink_color = accent;
                s.visuals.selection.stroke = Stroke::new(1., accent);
            });
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if matches!(self.page.as_str(), "switch" | "stack" | "group")
                && self.apps.iter().any(|a| a.handle == self.last)
                && shell::foreground() == self.hwnd
            {
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.last);
                }
            }
            self.dismiss();
            self.alarm.clear();
        }
        self.apply_taskbar();
        if self.page.is_empty() {
            self.popup.closed();
        }
        let time = if self.animate { 0.15 } else { 0. };
        if ctx.style().animation_time != time {
            ctx.style_mut(|s| s.animation_time = time);
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let r = ui.max_rect();
            let h = self.height().min(r.height());
            let bar = Rect::from_min_size(
                pos2(
                    r.left(),
                    if self.cfg.top {
                        r.top()
                    } else {
                        r.bottom() - h
                    },
                ),
                vec2(r.width(), h),
            );
            let [start, strip, panel_left, panel_width] = self.geometry;
            let bar = Rect::from_min_size(bar.min + vec2(start, 0.), vec2(strip, h));
            self.backdrop(ui, glass, self.hwnd, bar);
            let bounds =
                Rect::from_min_size(r.min + vec2(panel_left, 0.), vec2(panel_width, r.height()));
            let gap = 8.
                + if self.hold_icons() {
                    self.raised[2]
                } else {
                    0.
                };
            let panel = if self.cfg.top {
                Rect::from_min_max(pos2(bounds.left(), bar.bottom() + gap), bounds.max)
            } else {
                Rect::from_min_max(bounds.min, pos2(bounds.right(), bar.top() - gap))
            };
            let single = self.page == "preview" && self.preview_apps().count() == 1;
            if (single || panel.width() > 32. && panel.height() > 32.) && !self.page.is_empty() {
                let (transform, opacity) = self.popup.enter(ui, &self.page, panel, self.cfg.top);
                ui.with_visual_transform(transform, |ui| {
                    ui.set_opacity(opacity);
                    ui.painter().rect_filled(
                        panel,
                        self.cfg.style.radius,
                        if light {
                            rgb(248, 249, 253)
                        } else {
                            Color32::from_rgba_unmultiplied(
                                21,
                                24,
                                35,
                                if self.composed { 243 } else { 255 },
                            )
                        },
                    );
                    ui.painter().rect_stroke(
                        panel,
                        self.cfg.style.radius,
                        Stroke::new(
                            1.,
                            if light {
                                Color32::from_black_alpha(30)
                            } else {
                                Color32::from_white_alpha(38)
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    let mut u = ui.new_child(
                        UiBuilder::new()
                            .max_rect(panel.shrink(if single {
                                1.
                            } else if self.page == "menu" {
                                8.
                            } else {
                                12.
                            }))
                            .layout(Layout::top_down(Align::Min)),
                    );
                    u.set_clip_rect(panel);
                    u.spacing_mut().item_spacing = vec2(8., 7.);
                    if self.page == "menu" {
                        u.spacing_mut().item_spacing.y = 1.;
                        ScrollArea::vertical()
                            .id_salt(("menu", &self.context))
                            .show(&mut u, |ui| {
                                if !self.err.is_empty() {
                                    ui.colored_label(RED, &self.err);
                                }
                                self.menu(ui);
                            });
                    } else if self.page == "widgets" {
                        self.gallery(&mut u)
                    } else if matches!(
                        self.page.as_str(),
                        "Stock" | "Stock Chart" | "Stock Watchlist"
                    ) {
                        self.stocks(&mut u, &self.page.clone())
                    } else if self.page == "display_mode" {
                        self.display_mode(&mut u)
                    } else if self.page == "Storage" {
                        self.disk_panel(&mut u)
                    } else if self.page == "Recycle Bin" {
                        self.bin_panel(&mut u)
                    } else if self.page == "Recently Opened" {
                        self.recent_panel(&mut u)
                    } else if self.page == "saved" {
                        self.saved_shot(&mut u)
                    } else if calendar::opens(&self.page) {
                        self.calendar(&mut u);
                    } else if self.page == "settings" {
                        ScrollArea::vertical()
                            .id_salt("compact")
                            .show(&mut u, |u| self.compact_settings(u));
                    } else if self.page == "preview" {
                        self.preview(&mut u, transform, opacity)
                    } else {
                        let page = self.page.clone();
                        u.horizontal(|ui| {
                            match page.as_str() {
                                "ChatGPT Usage" => {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(22.), Sense::hover());
                                    online::chatgpt_mark(ui, r, ui.visuals().text_color());
                                }
                                "Audio Output" | "Microphone" => media::symbol(ui, '\u{e767}', "♪"),
                                s if s.starts_with("Now Playing") => {
                                    media::symbol(ui, '\u{e8d6}', "♪")
                                }
                                _ => {}
                            }
                            ui.heading(match page.as_str() {
                                "options" => tr("Все настройки"),
                                "Tray" => tr("Значки трея"),
                                "profiles" => tr("Профили"),
                                "Wallpaper Gallery" => tr("Обои"),
                                "Quick Toggles" => tr("Быстрые переключатели"),
                                "Screenshot Capture" => tr("Снимки экрана"),
                                "switch" => tr("Открытые окна"),
                                "stack" => stem(&self.launch.stack),
                                "group" => tr("Группа приложений"),
                                "recycle" => tr("Корзина"),
                                "from" => tr("Конвертировать из"),
                                "to" => tr("Конвертировать в"),
                                s => veladock::catalog::display(s),
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(" × ").clicked() {
                                    self.go(&page)
                                }
                                if page == "options" && ui.button(tr("‹ Назад")).clicked() {
                                    self.go("settings");
                                }
                            });
                        });
                        u.separator();
                        if page == "Wallpaper Gallery" {
                            self.wallpapers(&mut u);
                            return;
                        }
                        ScrollArea::vertical().id_salt(&page).show(&mut u, |ui| {
                            if !self.err.is_empty() {
                                ui.colored_label(Color32::LIGHT_RED, &self.err);
                            }
                            match page.as_str() {
                                "from" | "to" => self.fx_picker(ui, page == "to"),
                                "options" => self.settings(ui),
                                "profiles" => self.choose_profile(ui),
                                "switch" => self.switch_windows(ui),
                                "stack" => self.stack(ui),
                                "group" => self.folder(ui),
                                "recycle" => self.show_recycle(ui),
                                _ => self.detail(ui, &page),
                            }
                        });
                    }
                });
            }
            if self.alarm.is_empty() {
                self.bar(ui, bar);
            } else {
                let a = Rect::from_min_size(bar.min + vec2(4., 3.), vec2(207., h - 6.));
                self.bar(ui, Rect::from_min_max(bar.min + vec2(215., 0.), bar.max));
                ui.painter().rect_filled(a, 12, rgb(31, 111, 230));
                text(
                    ui,
                    a.center(),
                    &format!("{}   ×", short(&self.alarm, 23)),
                    14.,
                    Color32::WHITE,
                );
                if ui.interact(a, Id::new("alert"), Sense::click()).clicked() {
                    self.alarm.clear()
                }
            }
        });
    }
    fn show_hint(&mut self, ui: &Ui, bar: Rect, hovered: Option<(&str, Rect)>, prior: f32) {
        if ui.input(|i| i.pointer.any_down()) {
            // Moving the HWND between press and release cancels clicks and slider drags.
            if self.hint.is_some() && self.page.is_empty() && self.raised[2] == 0. {
                self.raised = [0., 0., prior];
            }
            return;
        }
        let Some((id, tile)) = hovered.filter(|_| {
            self.composed
                && self.cfg.style.names
                && self.page.is_empty()
                && self.drag.is_none()
                && self.raised[2] == 0.
        }) else {
            self.hint = None;
            return;
        };
        let key = Id::new(("hint", id));
        let now = ui.input(|i| i.time);
        if self.hint.is_none_or(|(old, _)| old != key) {
            self.hint = Some((key, now));
        }
        let elapsed = now - self.hint.unwrap().1 - 0.45;
        if elapsed < 0. {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(-elapsed));
            return;
        }
        let progress = if self.animate {
            veladock::motion::OUT.at((elapsed as f32 / 0.12).min(1.))
        } else {
            1.
        };
        if progress < 1. {
            ui.ctx().request_repaint();
        }
        let layer = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, key));
        let label = short(veladock::catalog::display(id), 40);
        let name = layer.layout_no_wrap(label, FontId::proportional(12.), Color32::WHITE);
        let width = (name.size().x + 20.).ceil().min(self.screen_width);
        let min_x = self.geometry[0] - self.cfg.style.offset(self.screen_width - self.geometry[1]);
        let left = (tile.center().x - width / 2.)
            .clamp(min_x, min_x + (self.screen_width - width).max(0.))
            .round();
        let rise = 3. * (1. - progress);
        let top = if self.cfg.top {
            bar.bottom() + 6. - rise
        } else {
            bar.top() - 32. + rise
        };
        self.raised = [
            left - self.geometry[0] - 1.,
            left - self.geometry[0] + width + 1.,
            34.,
        ];
        let rect = Rect::from_min_size(pos2(left, top), vec2(width, 26.));
        layer.rect_filled(
            rect,
            9,
            Color32::from_rgba_unmultiplied(28, 28, 30, (239. * progress) as _),
        );
        layer.galley_with_override_text_color(
            rect.center() - name.size() * 0.5,
            name,
            Color32::from_white_alpha((255. * progress) as _),
        );
    }
    fn bar(&mut self, ui: &mut Ui, r: Rect) {
        let h = r.height();
        let previous_anchor = self.anchor;
        // Repositioning the window on press can cancel the click while another popup is open.
        if let Some(p) = ui.input(|i| i.pointer.interact_pos().filter(|_| i.pointer.any_click()))
            && r.contains(p)
        {
            self.anchor = Some(p.x - self.geometry[0]);
        }
        if self.collapsed && self.alarm.is_empty() {
            self.hint = None;
            let response = ui
                .interact(r, Id::new("restore"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tr("Развернуть панель"));
            response.widget_info(|| {
                WidgetInfo::labeled(WidgetType::Button, true, tr("Развернуть панель"))
            });
            text(
                ui,
                r.center(),
                "•••",
                16.,
                if response.hovered() {
                    self.accent()
                } else {
                    ui.visuals().text_color()
                },
            );
            if response.clicked() {
                self.collapsed = false;
                self.dismiss();
            }
            if response.secondary_clicked() {
                self.context.clear();
                self.go("menu");
            }
            return;
        }
        let more = Rect::from_min_size(pos2(r.right() - 33. - self.inset(), r.top()), vec2(31., h));
        let response = ui.interact(more, Id::new("menu"), Sense::click_and_drag());
        text(ui, more.center(), "•••", 15., ui.visuals().text_color());
        if response.clicked() || response.secondary_clicked() {
            self.context.clear();
            self.go("menu")
        }
        if response.dragged() && !self.cfg.style.locked {
            let p = shell::cursor();
            self.cfg.top = p.y < (self.bounds[1] + self.bounds[3]) / 2;
        }
        if response.drag_stopped() {
            self.save()
        }
        let cursor = self.frame_pointer;
        let mut hovered = more.contains(cursor).then_some((tr("Меню"), more));
        self.resize_bar(ui, r);
        let right = self.profile_button(ui, more);
        let area = Rect::from_min_max(r.min + vec2(self.inset() + 1., 0.), pos2(right, r.bottom()));
        let mut sub = ui.new_child(UiBuilder::new().max_rect(area));
        sub.set_clip_rect(area);
        let ui = &mut sub;
        let content = self.content_width();
        let overflow = (content - r.width()).max(0.);
        if ui.rect_contains_pointer(area) {
            self.offset -= ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x)
        }
        self.offset = self.offset.clamp(0., overflow);
        let time = ui.input(|i| i.time);
        let layout = self.cfg.layout.clone();
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let mut widths = layout
            .iter()
            .map(|name| {
                (
                    name.as_str(),
                    self.tile_width(name) + self.cfg.style.spacing as f32,
                )
            })
            .collect::<Vec<_>>();
        let mut dest = layout.len();
        if let (Some(id), Some(pos)) = (&self.drag, pointer)
            && r.contains(pos)
        {
            let origin = area.left() - self.offset + self.cfg.style.offset(r.width() - content);
            dest = veladock::motion::drag_position(&mut widths, id, pos.x - self.grab_x - origin);
        }
        if self.tiles.layout(
            time,
            widths.into_iter(),
            self.animate && self.resizing.is_none() && !self.changing_size(),
        ) {
            ui.ctx().request_repaint();
        }
        // The right edge of the last moving tile already includes the closing gap.
        let occupied = if self.drag.is_some() {
            content
        } else {
            layout
                .last()
                .and_then(|key| self.tiles.position(key, time))
                .map_or(content, |slot| slot.x + slot.width + self.gutters())
        };
        let base = area.left() - self.offset + self.cfg.style.offset(r.width() - occupied);
        let prior = self.raised[2];
        let mut x = base - self.update_apps(ui, area, base);
        for (id, slot) in self.tiles.departing(time) {
            let w = (slot.width - self.cfg.style.spacing as f32).max(1.);
            let rect = Rect::from_min_size(
                pos2(x + slot.x, r.top() + self.inset()),
                vec2(w, self.tile_height()),
            );
            ui.with_visual_transform(
                effects::around(rect.center(), 0.5 + slot.opacity * 0.5, 0.),
                |u| {
                    u.multiply_opacity(slot.opacity);
                    self.paint(u, rect, &id, false, Face::Standard);
                },
            );
        }
        self.launch.bar = None;
        self.launch.hit = None;
        self.launch.bin = None;
        for id in &layout {
            let Some(slot) = self.tiles.position(id, time) else {
                continue;
            };
            let mut w = self.tile_width(id);
            let left = x + slot.x;
            if id == "Apps" {
                w += self.lens.extra;
                x += self.lens.extra;
            }
            let rect = Rect::from_min_size(
                pos2(left, r.top() + self.inset()),
                vec2(w, self.tile_height()),
            );
            if !area.intersects(rect) {
                continue;
            }
            let hit = if id == "Apps" && self.raised[2] > 0. {
                let mut hit = rect;
                if self.cfg.top {
                    hit.max.y += self.raised[2];
                } else {
                    hit.min.y -= self.raised[2];
                }
                ui.set_clip_rect(Rect::from_min_max(
                    pos2(area.min.x, ui.max_rect().min.y.min(hit.min.y)),
                    pos2(area.max.x, ui.max_rect().max.y.max(hit.max.y)),
                ));
                hit
            } else {
                rect
            };
            let resp = ui.interact(hit, Id::new(("tile", id)), Sense::click_and_drag());
            if id != "Apps" && rect.intersect(area).contains(cursor) {
                hovered = Some((id.as_str(), rect));
            }
            if id == "Apps" {
                self.launch.bar = Some(rect);
                self.launch.hit = Some(hit.intersect(ui.clip_rect()));
                if self.page != "widgets" {
                    self.app_input(ui, rect, &resp);
                }
            }
            if id == "Recycle Bin" {
                self.launch.bin = Some(rect.intersect(area));
            }
            let inline = matches!(id.as_str(), "Search" | "Commands") && self.page != "widgets";
            let moving = self.drag.as_ref() == Some(id);
            ui.set_opacity(if moving { 0. } else { slot.opacity });
            self.paint(
                ui,
                rect,
                id,
                resp.hovered(),
                if inline { Face::Inline } else { Face::Standard },
            );
            ui.set_opacity(1.);
            if id == "Apps" {
                ui.set_clip_rect(area);
            }
            if !moving && id != "Apps" && !inline {
                let down = resp.is_pointer_button_down_on();
                let darkness = effects::tween(
                    ui,
                    resp.id.with("press"),
                    f32::from(down),
                    if down { 0. } else { 0.3 },
                    veladock::motion::PRESS,
                );
                if darkness > 0. {
                    ui.painter().rect_filled(
                        rect,
                        self.cfg.style.radius,
                        Color32::from_black_alpha((41. * darkness) as u8),
                    );
                }
            }
            if !moving && id == "Currency" && self.page != "widgets" {
                self.fx_inline(ui, rect);
            }
            if inline && !moving {
                let mut field = rect.shrink2(vec2(7., rect.height() * 0.18));
                field.min.x += 21.;
                self.search_field(ui, id == "Commands", Some(field));
            }
            if id == "Apps"
                && self.launch.drag.is_none()
                && !self.launch.external
                && self.cfg.style.previews
                && (self.page.is_empty() || self.page == "preview")
                && self.drag.is_none()
                && let Some(pos) = self.launch.hit.and_then(|bounds| {
                    // Resize/move can precede WM_MOUSEMOVE when the preview opens.
                    let pos = self.frame_pointer;
                    bounds.contains(pos).then_some(pos)
                })
            {
                let i = self.app_position(pos.x - rect.left());
                if let Some(handle) = self.launcher_window(i).map(|app| app.handle) {
                    let since = match self.hover {
                        Some((h, since)) if h == handle => since,
                        _ => {
                            self.preview_page = 0;
                            Instant::now()
                        }
                    };
                    self.hover = Some((handle, since));
                    let remaining =
                        veladock::motion::preview_wait(self.page == "preview", since.elapsed());
                    if !remaining.is_zero() {
                        // An intermediate zoom frame supersedes the previous repaint request.
                        ui.ctx().request_repaint_after(remaining);
                    } else if !resp.dragged() && !resp.clicked() {
                        self.anchor = Some(
                            rect.left() - self.geometry[0]
                                + 4.
                                + self
                                    .lens
                                    .slots
                                    .get(self.app_slot(pos.x - rect.left()))
                                    .map_or(0., |v| v.0),
                        );
                        if self.page.is_empty() {
                            self.page = "preview".into();
                        }
                        self.preview_left = None;
                    }
                } else if self.page.is_empty() {
                    self.hover = None;
                }
            } else if id == "Apps" && self.page.is_empty() {
                self.hover = None;
            }
            if resp.secondary_clicked() {
                if id == "Tray"
                    && self.page != "widgets"
                    && let Some(p) = resp.interact_pointer_pos()
                    && self.hit_tray((p.x - rect.left()) / rect.width(), true)
                {
                    return;
                }
                self.context = id.clone();
                self.app_menu = None;
                self.shot = Default::default();
                if matches!(id.as_str(), "Screenshot Capture" | "Recent Screenshots")
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    self.shot.path = self
                        .shot_slot(id, (p.x - rect.left()) / rect.width())
                        .checked_sub(4)
                        .and_then(|i| self.recent.shots().get(i))
                        .cloned();
                }
                if id == "Apps"
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let i = self.app_position(p.x - rect.left());
                    if i == 0 && self.page != "widgets" {
                        self.dismiss();
                        shell::shortcut(&[VK_LWIN, VK_X]);
                        return;
                    }
                    self.start_menu(i);
                }
                self.go("menu");
            }
            let slider = matches!(id.as_str(), "Audio Output" | "Brightness")
                && self.page != "widgets"
                && ui.input(|i| {
                    i.pointer
                        .press_origin()
                        .is_some_and(|p| p.y > rect.center().y)
                });
            if resp.drag_started()
                && !slider
                && self.launch.drag.is_none()
                && (!self.cfg.style.locked || self.page == "widgets")
            {
                self.grab_x = ui.input(|i| {
                    i.pointer
                        .press_origin()
                        .map_or(0., |p| p.x - rect.center().x)
                });
                self.drag = Some(id.clone());
            }
            if resp.dragged()
                && !slider
                && self.launch.drag.is_none()
                && self.page != "widgets"
                && !self.cfg.style.locked
            {
                let y = shell::cursor().y;
                if y < self.bounds[1] + 70 {
                    self.cfg.top = true
                } else if y > self.bounds[3] - 70 {
                    self.cfg.top = false
                }
            }
            if slider
                && resp.dragged()
                && let Some(p) = resp.interact_pointer_pos()
            {
                self.change_level(id, rect, p)
            }
            if resp.clicked()
                && let Some(p) = resp.interact_pointer_pos()
            {
                let transport =
                    self.page.starts_with("Now Playing") && id.starts_with("Now Playing");
                self.click(id, rect, p);
                if transport && self.page.starts_with("Now Playing") {
                    self.anchor = previous_anchor;
                }
            }
            if self.page == "widgets" && !moving {
                let pt = rect.right_top() + vec2(-7., 7.);
                ui.painter().circle_filled(pt, 8., rgb(240, 57, 59));
                text(ui, pt, "−", 14., Color32::WHITE);
                if ui
                    .interact(
                        Rect::from_center_size(pt, vec2(19., 19.)),
                        Id::new(("remove", id)),
                        Sense::click(),
                    )
                    .clicked()
                {
                    self.cfg.layout.retain(|w| w != id);
                }
            }
        }
        self.show_hint(ui, r, hovered, prior);
        if let Some(id) = self.drag.clone() {
            let release = ui.input(|i| i.pointer.any_released());
            if let Some(p) = pointer {
                let center = pos2(
                    p.x - self.grab_x,
                    if self.page == "widgets" && !r.contains(p) {
                        p.y
                    } else {
                        r.center().y
                    },
                );
                let rect = Rect::from_center_size(
                    center,
                    vec2(self.tile_width(&id).min(area.width()), self.tile_height()),
                );
                let mut ghost = ui.new_child(
                    UiBuilder::new()
                        .layer_id(LayerId::new(Order::Tooltip, Id::new("drag")))
                        .max_rect(rect),
                );
                ghost.set_clip_rect(ui.ctx().screen_rect());
                ghost.multiply_opacity(0.92);
                ghost
                    .painter()
                    .rect_filled(rect, self.cfg.style.radius, self.background());
                self.paint(&mut ghost, rect, &id, true, Face::Standard);
                if release {
                    if r.contains(p) {
                        self.cfg.insert(&id, dest);
                        self.save();
                    }
                    if self.animate {
                        self.tiles.release(&id, rect.left() - base, time);
                    }
                }
            }
            if release {
                self.drag = None;
                ui.ctx().request_repaint();
            }
        }
        if ui.input(|i| i.pointer.secondary_clicked())
            && pointer.is_some_and(|p| area.contains(p))
            && self.page != "menu"
        {
            self.context.clear();
            self.go("menu")
        }
    }
    fn change_level(&mut self, id: &str, r: Rect, p: Pos2) {
        let v = ((p.x - r.left() - 10.) / (r.width() - 20.)).clamp(0., 1.);
        if id == "Brightness" {
            if self.brightness.value.is_some() {
                self.brightness.set(v);
            }
            return;
        }
        if metrics::volume(v).is_ok() {
            self.m.volume = Some(v);
            self.m.muted = false;
        }
    }

    fn control(&mut self, what: Control) {
        self.dispatch(what, Default::default());
    }
    fn dispatch(&mut self, what: Control, tray: controls::tray::Request) {
        if self.system_action.is_none() {
            self.dismiss();
            if matches!(what, Control::Tray)
                && let Err(e) = self.taskbar.apply(0)
            {
                self.err = e.to_string();
                return;
            }
            self.system_action = Some((what, controls::activate(what, self.hwnd, tray)));
        }
    }
    fn click(&mut self, id: &str, r: Rect, p: Pos2) {
        let portion = (p.x - r.left()) / r.width();
        match id {
            "Apps" => {
                let i = self.app_position(p.x - r.left());
                self.click_app(i, false);
            }
            "Currency"
                if portion > 0.72
                    && self.page != "widgets"
                    && self
                        .feeds
                        .values
                        .get(id)
                        .is_some_and(|c| !c.rates.is_empty()) =>
            {
                let v = (p.y - r.center().y) / r.height();
                if v.abs() < 0.14 {
                    if let Some((a, b)) = self.cfg.pair.split_once('/') {
                        self.cfg.pair = format!("{b}/{a}");
                        self.dismiss();
                        self.save();
                    }
                } else {
                    self.go(if v > 0. { "to" } else { "from" });
                }
            }
            "Brightness" if p.y > r.center().y && self.brightness.value.is_some() => {
                self.change_level(id, r, p)
            }
            "Audio Output" => {
                if p.y > r.center().y {
                    self.change_level(id, r, p)
                } else if portion < 0.3 {
                    match metrics::mute(false) {
                        Ok(()) => self.m.muted = !self.m.muted,
                        Err(e) => self.alert(&e.to_string()),
                    }
                } else {
                    self.go(id)
                }
            }
            "Microphone" => {
                if let Err(e) = metrics::mute(portion < 0.5) {
                    self.err = e.to_string();
                    self.go("Microphone")
                }
            }
            s if s.starts_with("Now Playing") => self.media_click(r, id, p),
            "Timer" | "Stopwatch" | "Pomodoro" => {
                let dx = (r.right() - p.x) / r.height();
                if dx < 0.83 {
                    self.toggle(id);
                } else if dx < 1.37 && self.secondary_clock(id) {
                    self.clock_action(id);
                } else {
                    self.go(id);
                }
            }
            "Todos" if portion < 0.4 => {
                let index = usize::from(
                    portion > 0.24
                        && p.y > r.center().y
                        && self.cfg.todos.iter().filter(|t| !t.done).nth(1).is_some(),
                );
                if let Some((i, _)) = self
                    .cfg
                    .todos
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| !t.done)
                    .nth(index)
                {
                    self.cfg.set_done(i, true, Local::now().date_naive());
                    self.save();
                } else {
                    self.go(id)
                }
            }
            "CPU" | "RAM" | "System Stats" | "Top CPU" | "Top RAM" => {
                shell::shortcut(&[VK_CONTROL, VK_SHIFT, VK_ESCAPE]);
            }
            "Talk" if self.page != "widgets" => self.talk(false),
            "Recorder" if self.page != "widgets" => {
                if portion < 0.78 {
                    self.record()
                } else {
                    self.go(id)
                }
            }
            "Tray" => {
                if !self.hit_tray(portion, false) {
                    self.control(Control::Tray);
                }
            }
            "Notifications" => shell::shortcut(&[
                VK_LWIN,
                if shell::windows_build() >= 22000 {
                    VK_N
                } else {
                    VK_A
                },
            ]),
            "Show Desktop" => shell::shortcut(&[VK_LWIN, VK_D]),
            "Language" => shell::shortcut(&[VK_LWIN, VK_SPACE]),
            "Keyboard" => {
                shell::shortcut(&[VK_LWIN, VK_CONTROL, VK_O]);
            }
            "Do Not Disturb" => self.control(Control::Quiet(None)),
            "Theme Toggle" => {
                if let Err(e) = self.set_display_mode(usize::from(self.light_theme)) {
                    self.alert(&e);
                }
            }
            "Screenshot Capture" | "Recent Screenshots" => {
                use crate::screen::Capture;
                self.page.clear();
                let i = self.shot_slot(id, portion);
                match i {
                    0 => self.capture = Some(Capture::Screen),
                    1 => self.capture = Some(Capture::Window),
                    2 => self.capture = Some(Capture::Area),
                    _ => {
                        if let Some(path) = i
                            .checked_sub(4)
                            .and_then(|idx| self.recent.shots().get(idx))
                        {
                            shell::open(path);
                        } else {
                            let path = crate::screen::folder();
                            if std::fs::create_dir_all(&path).is_ok() {
                                shell::open(&path.to_string_lossy());
                            }
                        }
                    }
                }
            }
            "Quick Toggles" => self.switch_click(portion),
            _ => self.go(id),
        }
    }
    fn secondary_clock(&self, id: &str) -> bool {
        match id {
            "Pomodoro" => true,
            "Timer" => self.timer.running() || self.timer.elapsed(self.millis()) > 0,
            _ => self.watch.running(),
        }
    }
    fn toggle(&mut self, id: &str) {
        let ms = self.millis();
        match id {
            "Timer" => self.timer.toggle(ms),
            "Pomodoro" => {
                if !self.cycle.resting()
                    && !self.pomo.running()
                    && self.pomo.elapsed(ms) == 0
                    && !shell::fullscreen(self.bounds)
                    && let Some(url) = veladock::timer::music_url(&self.cfg.focus_music)
                {
                    shell::open(url.as_str());
                }
                self.pomo.toggle(ms);
            }
            _ => self.watch.toggle(ms),
        }
    }
    fn menu(&mut self, ui: &mut Ui) {
        ui.spacing_mut().button_padding = vec2(8., 3.);
        let main = self.context.is_empty();
        let accent = self.accent();
        let item = |ui: &mut Ui, icon: char, label: &str, danger: bool| {
            let height = if main { 34. } else { 27. };
            let (r, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            let hot = resp.hovered() || resp.has_focus();
            let k = effects::tween(
                ui,
                resp.id.with("highlight"),
                f32::from(hot),
                0.14,
                veladock::motion::RISE,
            );
            let fg = if !danger {
                ui.visuals().text_color()
            } else if ui.visuals().dark_mode {
                rgb(255, 142, 143)
            } else {
                rgb(172, 26, 38)
            };
            let tint = if danger { fg } else { accent };
            let pressed = resp.is_pointer_button_down_on();
            let p = ui.painter();
            if k > 0. {
                p.rect_filled(
                    r,
                    10,
                    tint.gamma_multiply(k * if pressed { 0.27 } else { 0.16 }),
                );
                p.rect_filled(
                    Rect::from_center_size(r.left_center() + vec2(2., 0.), vec2(3., 16. * k)),
                    2,
                    tint,
                );
            }
            let ink = if danger {
                fg
            } else {
                tint.lerp_to_gamma(fg, 0.36)
            };
            tiles::glyph(ui, r.left_center() + vec2(21., 0.), icon, "•", 15., ink);
            let next = matches!(icon, '\u{e80a}' | '\u{e713}');
            if next {
                tiles::glyph(
                    ui,
                    r.right_center() - vec2(17. - 2. * k, 0.),
                    '\u{e76c}',
                    "›",
                    10.,
                    fg.gamma_multiply(0.62),
                );
            }
            tiles::line(
                p,
                r.left_center() + vec2(40., 0.),
                r.width() - if next { 66. } else { 48. },
                label,
                FontId::proportional(if main { 14. } else { 13.5 }),
                fg,
            );
            resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
        };
        let id = self.context.clone();
        if id == "Apps"
            && let Some((path, h, pinned)) = self.app_menu.clone()
        {
            ui.strong(short(stem(&path), 28));
            if !path.is_empty()
                && self
                    .cfg
                    .apps
                    .groups
                    .iter()
                    .all(|g| !g.paths.contains(&path))
                && ui
                    .button(if pinned {
                        tr("Открепить в VelaDock")
                    } else {
                        tr("Закрепить")
                    })
                    .clicked()
            {
                if pinned {
                    self.unpin(&path);
                } else {
                    self.pin(path.clone());
                }
                self.regroup();
                self.save();
                self.page.clear();
            }
            if !path.is_empty() {
                self.app_actions(ui, &path, h);
            }
            if let Some(h) = h
                && self.apps.iter().any(|a| a.handle == h)
                && ui.button(tr("Закрыть окно")).clicked()
            {
                shell::close_window(h);
                self.page.clear();
            }
            ui.separator();
        }
        if id == "Tray" && ui.button(tr("Выбрать значки для панели…")).clicked()
        {
            self.dispatch(Control::Tray, controls::tray::Request::Choose);
            return;
        }
        if matches!(id.as_str(), "Screenshot Capture" | "Recent Screenshots") {
            self.shot_menu(ui);
        }
        if item(ui, '\u{e80a}', tr("Виджеты…"), false) {
            self.go("widgets");
        }
        if item(ui, '\u{e713}', tr("Настройки…"), false) {
            self.go("settings");
        }
        if !id.is_empty() {
            if item(
                ui,
                '\u{e8a7}',
                &if matches!(id.as_str(), "Brightness" | "Theme Toggle") {
                    tr("Режим экрана…").into()
                } else {
                    veladock::local_format!(
                        "Открыть · {}",
                        "Open · {}",
                        veladock::catalog::display(&id)
                    )
                },
                false,
            ) {
                self.go(if matches!(id.as_str(), "Brightness" | "Theme Toggle") {
                    "display_mode"
                } else {
                    &id
                });
            }
            if item(ui, '\u{e738}', tr("Убрать с панели"), false) {
                self.cfg.layout.retain(|w| w != &id);
                self.dismiss();
            }
        }
        if self.cfg.profiles.len() > 1 {
            self.profile_list(ui, false);
        }
        ui.separator();
        if item(
            ui,
            if self.collapsed {
                '\u{e740}'
            } else {
                '\u{e73f}'
            },
            if self.collapsed {
                tr("Развернуть")
            } else {
                tr("Свернуть")
            },
            false,
        ) {
            self.collapsed = !self.collapsed;
            self.raised = [0.; 3];
            self.lens = Default::default();
            self.launch.bar = None;
            self.launch.hit = None;
            self.launch.bin = None;
            self.dismiss();
        }
        if !self.cfg.style.locked
            && item(
                ui,
                if self.cfg.top { '\u{e74b}' } else { '\u{e74a}' },
                if self.cfg.top {
                    tr("Перенести вниз")
                } else {
                    tr("Перенести вверх")
                },
                false,
            )
        {
            self.cfg.top = !self.cfg.top;
            self.dismiss();
        }
        if item(ui, '\u{e9d9}', tr("Диспетчер задач"), false) {
            self.dismiss();
            shell::shortcut(&[VK_CONTROL, VK_SHIFT, VK_ESCAPE]);
        }
        if item(ui, '\u{e7e8}', tr("Выйти из VelaDock"), true) {
            self.quit = true;
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|u| {
            u.label(tr("Язык интерфейса"));
            let old = self.cfg.english;
            u.selectable_value(&mut self.cfg.english, false, "Русский");
            u.selectable_value(&mut self.cfg.english, true, "English");
            u.separator();
            if u.button(tr("Компактные островки")).clicked() {
                self.cfg.compact_islands();
                self.save();
            }
            if old != self.cfg.english {
                veladock::i18n::set_english(self.cfg.english);
                self.save();
            }
        });
        self.layout_settings(ui);
        ui.switch(
            &mut self.cfg.track,
            tr("Считать экранное время на этом компьютере"),
        );
        ui.collapsing(tr("Звуки и напоминания"), |u| {
            self.sound_settings(u)
        });
        ui.horizontal_wrapped(|u| {
            u.switch(&mut self.cfg.todo_key, tr("Alt+T • задачи"));
            u.switch(&mut self.cfg.talk_key, tr("Alt+Space • голосовые команды"));
        });
        ui.horizontal(|u| {
            u.label(tr("Часы"));
            u.selectable_value(&mut self.cfg.use12, false, tr("24 часа"));
            u.selectable_value(&mut self.cfg.use12, true, tr("12 часов"));
            u.switch(&mut self.cfg.seconds, tr("Секунды"));
        });
        let mut a = shell::startup();
        if ui
            .switch(&mut a, tr("Запускать при входе в Windows"))
            .changed()
            && let Err(e) = shell::autorun(a)
        {
            self.err = e.to_string();
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Виджеты")).clicked() {
                self.go("widgets")
            }
            if ui.button(tr("Вернуть начальный набор")).clicked() {
                self.cfg.layout = Settings::default().layout;
                self.fit_initial_layout(self.screen_width);
                self.offset = 0.;
                self.save();
            }
            if ui.button(tr("Папка данных")).clicked() {
                shell::open(&shell::home().to_string_lossy());
            }
            if ui.button(tr("Обновления")).clicked() {
                shell::open("https://github.com/Nezeronxer/VelaDock/releases");
            }
        });
        ui.horizontal_wrapped(|u| {
            u.switch(
                &mut self.cfg.check_updates,
                tr("Проверять версию на GitHub при запуске"),
            );
            if u.add_enabled(
                self.release_check.is_none(),
                Button::new(tr("Проверить сейчас")),
            )
            .clicked()
            {
                self.release_check = Some(net::check_release());
            }
        });
        if self.release_check.is_some() {
            ui.weak(tr("Проверка версии…"));
        } else if let Some(result) = &self.release {
            match result {
                Ok(Some(tag)) => {
                    if ui
                        .link(veladock::local_format!(
                            "Открыть выпуск {tag} на GitHub",
                            "View release {tag} on GitHub"
                        ))
                        .clicked()
                    {
                        shell::open(&format!(
                            "https://github.com/Nezeronxer/VelaDock/releases/tag/{tag}"
                        ));
                    }
                }
                Ok(None) => {
                    ui.weak(tr("Новых сборок для этой архитектуры нет"));
                }
                Err(error) => {
                    ui.weak(error);
                }
            }
        }
        ui.small(format!(
            "VelaDock {}   •   Direct3D 11   •   {}   •   {}",
            env!("CARGO_PKG_VERSION"),
            self.backend,
            if self.composed {
                "DirectComposition"
            } else {
                "HWND"
            }
        ));
        if self.live_glass()
            && let Some(code) = self.glass_mode
        {
            if code == 0 {
                ui.small(tr("Стекло • Direct2D"));
            } else {
                ui.small(veladock::local_format!(
                    "Стекло • сетка Direct3D 11 (0x{code:08X})",
                    "Glass • Direct3D 11 mesh (0x{code:08X})"
                ));
            }
        }
        if ui.button(tr("Завершить работу")).clicked() {
            self.quit = true;
        }
    }
    fn zone(&self, i: usize) -> (String, chrono::NaiveDateTime) {
        if let Ok(tz) = self.cfg.cities[i].parse::<chrono_tz::Tz>() {
            return (
                tz.name().rsplit('/').next().unwrap_or("").replace('_', " "),
                Utc::now().with_timezone(&tz).naive_local(),
            );
        }
        let z = self.cfg.zones[i];
        (
            format!(
                "UTC {}{:02}:{:02}",
                if z < 0 { "−" } else { "+" },
                z.abs() / 60,
                z.abs() % 60
            ),
            Utc::now().naive_utc() + chrono::Duration::minutes(z.into()),
        )
    }
    fn paint(&mut self, ui: &mut Ui, r: Rect, id: &str, hover: bool, face: Face) {
        if !ui.is_rect_visible(r) {
            return;
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(r));
        child.set_clip_rect(if id == "Apps" && self.launch.bar == Some(r) {
            ui.clip_rect()
        } else {
            ui.clip_rect().intersect(r)
        });
        let ui = &child;
        let p = ui.painter();
        let c = r.center();
        let h = r.height();
        let focus = id == "Pomodoro";
        let fg = if self.light_tile() && !focus {
            rgb(20, 22, 29)
        } else {
            Color32::WHITE
        };
        let sub = fg.gamma_multiply(0.72);
        let tint = match self.cfg.style.clear {
            1 => rgb(20, 21, 24),
            2 => rgb(248, 248, 250),
            3 => {
                let base = if id.starts_with("Now Playing") {
                    rgb(50, 39, 61)
                } else {
                    rgb(22, 21, 35)
                };
                let tone = base.lerp_to_gamma(self.accent(), if hover { 0.21 } else { 0.035 });
                tone.gamma_multiply(f32::from(self.cfg.opacity) / 100.)
            }
            _ if self.light_tile() && !focus => Color32::from_black_alpha(14),
            _ => Color32::from_white_alpha(18),
        };
        let accent = match id {
            "Pomodoro" if self.cycle.resting() => GREEN,
            "Pomodoro" => RED,
            "Stopwatch" => rgb(239, 144, 19),
            _ => self.accent(),
        };
        let radius = self.cfg.style.radius.min((h / 2.) as u8);
        if focus {
            p.rect_filled(r, radius, rgb(31, 31, 34));
        } else if self.cfg.style.clear != 0
            || (!self.cfg.style.clean && (id != "Apps" || self.cfg.apps.cards))
            || (hover && id != "Apps")
        {
            p.rect_filled(r, radius, tint);
            if self.cfg.style.clear == 3 && !hover {
                p.rect_stroke(
                    r,
                    radius,
                    Stroke::new(1., Color32::from_white_alpha(38)),
                    StrokeKind::Inside,
                );
            }
        }
        if hover && id != "Apps" || matches!(id, "Pomodoro" | "Timer") {
            p.rect_stroke(
                r,
                radius,
                Stroke::new(if hover { 1.5_f32 } else { 1. }, accent),
                StrokeKind::Inside,
            );
        }
        let now = Local::now();
        let day = self.cfg.days.get(&now.format("%F").to_string());
        let m = &self.m;
        let s = h / 52.;
        let label = |title: &str, value: &str| {
            let content = online::usage_rect(ui, r, id, fg);
            let x = content.left() + 10. * s;
            let width = content.width() - 20. * s;
            tiles::line(
                p,
                pos2(x, c.y - 10. * s),
                width,
                title,
                FontId::proportional(11. * s),
                sub,
            );
            tiles::line(p, pos2(x, c.y + 8. * s), width, value, strong(17. * s), fg);
        };
        let symbol = |a: &str| text(ui, c, a, 19. * s, fg);

        match id {
            "Apps" => self.paint_apps(&mut child, r, fg, hover),
            "CPU" => tiles::meter(ui, r, false, m.cpu, fg, accent),
            "RAM" => tiles::meter(ui, r, true, m.ram, fg, accent),
            "System Stats" => {
                let (left, right) = r.split_left_right_at_fraction(0.5);
                tiles::meter(ui, left, false, m.cpu, fg, accent);
                tiles::meter(ui, right, true, m.ram, fg, accent);
            }
            "Top CPU" | "Top RAM" => self.process_tile(ui, r, fg, id == "Top CPU"),
            "Device Batteries" => {
                let pc = m.power.map(|b| (tr("ПК"), b.level));
                let levels = pc
                    .into_iter()
                    .chain(self.batteries.levels.iter().map(|(n, v)| (n.as_str(), *v)));
                if levels.clone().next().is_none() {
                    symbol("AC")
                }
                for (i, (name, v)) in levels.take(4).enumerate() {
                    let pt = pos2(
                        r.left() + (i as f32 + 0.5) * (self.tile_height() + 8.) * 1.1,
                        c.y - 5. * s,
                    );
                    arc(ui, pt, 16. * s, 1., fg.gamma_multiply(0.16));
                    arc(
                        ui,
                        pt,
                        16. * s,
                        v as f32 / 100.,
                        if v <= 15 { RED } else { GREEN },
                    );
                    text(ui, pt, &v.to_string(), 12. * s, fg);
                    text(ui, pt + vec2(0., 22. * s), &short(name, 9), 9. * s, fg);
                }
            }
            "Recorder" => {
                let left = r.left() + 19. * s;
                let at = pos2(left, c.y);
                let recording = self.recording.as_ref();
                p.circle_filled(at, 13. * s, RED.gamma_multiply(0.16));
                if recording.is_some() {
                    p.rect_filled(Rect::from_center_size(at, Vec2::splat(13. * s)), 3, RED);
                } else {
                    p.circle_filled(at, 8. * s, RED);
                }
                p.text(
                    pos2(left + 18. * s, c.y),
                    Align2::LEFT_CENTER,
                    recording
                        .map(|v| duration(v.elapsed()))
                        .unwrap_or_else(|| tr("Запись").into()),
                    strong(14. * s),
                    if recording.is_some() { RED } else { fg },
                );
                text(ui, pos2(r.right() - 14. * s, c.y), "•••", 10. * s, sub);
            }
            "Temperature" => system::temperature(ui, r, fg, m, self.cfg.fahrenheit),
            "Network" => system::network(ui, r, fg, m),
            "Battery" | "Battery Ring" | "Battery Core" | "Battery Gauge" | "Battery Dots" => {
                let sample = (face == Face::Preview).then_some(shell::Battery {
                    level: 67,
                    ac: true,
                    charging: true,
                });
                if let Some(b) = m.power.or(sample) {
                    system::battery(ui, r, id, fg, b, radius, self.saver);
                } else {
                    symbol("AC")
                }
            }
            "Day Progress" | "Month Progress" | "Year Progress" => {
                let i = if id == "Day Progress" {
                    0
                } else if id == "Month Progress" {
                    1
                } else {
                    2
                };
                let v = veladock::progress(now.naive_local())[i];
                dots(
                    ui,
                    r,
                    v,
                    [48, 30, 48][i],
                    fg,
                    sub,
                    &format!(
                        "{}      {:.0}%",
                        [
                            now.format("%d.%m").to_string(),
                            now.format("%m.%Y").to_string(),
                            now.year().to_string()
                        ][i],
                        v * 100.
                    ),
                );
            }
            "Audio Output" | "Brightness" => {
                let val = if id == "Brightness" {
                    self.brightness.value
                } else {
                    m.volume
                };
                let v = val.unwrap_or_default();
                let speaker = short(m.output.split(" (").next().unwrap_or_default(), 11);
                let title = if id == "Brightness" {
                    tr("Яркость")
                } else if speaker.is_empty() {
                    tr("Динамики")
                } else {
                    &speaker
                };
                let top = c.y - h * 0.22;
                if id == "Brightness" {
                    tiles::glyph(
                        ui,
                        pos2(r.left() + 17. * s, top),
                        '\u{e706}',
                        "☀",
                        14. * s,
                        sub,
                    );
                } else {
                    media::speaker(
                        p,
                        pos2(r.left() + 17. * s, top),
                        s,
                        if m.muted { RED } else { sub },
                        m.muted,
                    );
                }
                p.text(
                    pos2(r.left() + 31. * s, top),
                    Align2::LEFT_CENTER,
                    title,
                    strong(12. * s),
                    fg,
                );
                p.text(
                    pos2(r.right() - 9., top),
                    Align2::RIGHT_CENTER,
                    if val.is_some() {
                        format!("{:.0}%", 100. * v)
                    } else {
                        "—".into()
                    },
                    FontId::proportional(11. * s),
                    sub,
                );
                let bar =
                    Rect::from_center_size(c + vec2(0., h * 0.20), vec2(r.width() - 20., h * 0.30));
                let fill = if id == "Brightness" { fg } else { accent };
                let dragging = hover && ui.input(|i| i.pointer.primary_down());
                let v = effects::tween(
                    ui,
                    ui.id().with(("value", id)),
                    v,
                    if dragging { 0. } else { 0.14 },
                    veladock::motion::OUT,
                );
                tiles::level(ui, bar, v, fg.gamma_multiply(0.115), fill);
                if val.is_some() {
                    let radius = bar.height() * 0.36;
                    let at = pos2(
                        (bar.left() + bar.width() * v)
                            .clamp(bar.left() + radius + 1., bar.right() - radius - 1.),
                        bar.center().y,
                    );
                    p.circle_filled(
                        at + vec2(0., s),
                        radius + 0.6 * s,
                        Color32::from_black_alpha(42),
                    );
                    p.circle_filled(at, radius, Color32::WHITE);
                }
            }
            "Microphone" => tiles::sound(ui, r, fg, m),
            id if id.starts_with("Now Playing") => self.media_tile(ui, r, id, fg),
            "Timer" | "Stopwatch" | "Pomodoro" => {
                let ms = self.millis();
                let (timer, title, reading) = match id {
                    "Timer" => (
                        &self.timer,
                        tr("Таймер").to_owned(),
                        duration(self.timer.remaining_seconds(ms, self.cfg.timer)),
                    ),
                    "Stopwatch" => {
                        if self.watch.running() {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(45));
                        }
                        (
                            &self.watch,
                            veladock::local_format!("Круг {}", "Lap {}", self.watch.laps.len() + 1),
                            stopwatch(self.watch.elapsed(ms)),
                        )
                    }
                    _ => (
                        &self.pomo,
                        format!(
                            "{}  {}/4",
                            if self.cycle.resting() {
                                tr("Отдых")
                            } else {
                                tr("Фокус")
                            },
                            self.cycle.index()
                        ),
                        duration(
                            self.pomo
                                .remaining_seconds(ms, self.cycle.seconds(&self.cfg)),
                        ),
                    ),
                };
                let x = r.left() + 10. * s;
                p.text(
                    pos2(x, c.y - 11. * s),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(11. * s),
                    accent,
                );
                let size = if reading.len() > 8 {
                    12.
                } else if reading.len() > 5 {
                    16.
                } else {
                    22.
                };
                p.text(
                    pos2(x, c.y + 8. * s),
                    Align2::LEFT_CENTER,
                    reading,
                    strong(size * s),
                    fg,
                );
                let a = pos2(r.right() - 0.42 * h, c.y);
                if self.secondary_clock(id) {
                    let b = pos2(r.right() - 1.08 * h, c.y);
                    p.circle_filled(b, 0.24 * h, tint);
                    text(
                        ui,
                        b,
                        match id {
                            "Timer" => "↻",
                            "Stopwatch" => "⚑",
                            _ => "▶│",
                        },
                        12. * s,
                        fg,
                    );
                }
                let held = ui.input(|i| {
                    i.pointer.primary_down()
                        && i.pointer
                            .press_origin()
                            .is_some_and(|p| p.distance(a) < 0.38 * h)
                });
                let scale = effects::tween(
                    ui,
                    ui.id().with(("run", id)),
                    if held { 0.92 } else { 1. },
                    0.15,
                    veladock::motion::PRESS,
                );
                p.circle_filled(a, 0.32 * h * scale, accent);
                media::play(p, a, 10. * s * scale, timer.running(), Color32::WHITE);
            }
            "Todos" => {
                let left = self.cfg.todos.iter().filter(|t| !t.done).count();
                let total = self.cfg.todos.len();
                let a = pos2(r.left() + h * 0.46, c.y);
                let color = if total > 0 && left == 0 {
                    GREEN
                } else {
                    self.accent()
                };
                arc(ui, a, h * 0.3, 1., sub.gamma_multiply(0.20));
                if total != 0 {
                    arc(ui, a, h * 0.3, (total - left) as f32 / total as f32, color);
                }
                text(
                    ui,
                    a,
                    &if left == 0 && total > 0 {
                        "✓".into()
                    } else {
                        left.to_string()
                    },
                    14. * s,
                    if left == 0 { color } else { fg },
                );
                let x = r.left() + h * 0.95;
                if left == 0 {
                    p.text(
                        pos2(x, c.y),
                        Align2::LEFT_CENTER,
                        if total == 0 {
                            tr("+ Новая задача")
                        } else {
                            tr("Всё готово")
                        },
                        FontId::proportional(13. * s),
                        fg,
                    );
                }
                for (i, t) in self
                    .cfg
                    .todos
                    .iter()
                    .filter(|t| !t.done)
                    .take(2)
                    .enumerate()
                {
                    let y = if left == 1 {
                        c.y
                    } else {
                        c.y + (i as f32 - 0.5) * h * 0.40
                    };
                    p.circle_stroke(pos2(x, y), 4.5 * s, Stroke::new(1_f32, sub));
                    p.text(
                        pos2(x + 10. * s, y),
                        Align2::LEFT_CENTER,
                        short(&t.title, 15),
                        FontId::proportional(12. * s),
                        fg,
                    );
                }
            }
            "Notes" => tiles::note(
                ui,
                r,
                self.cfg.notebook.first().unwrap_or(&self.cfg.notes),
                fg,
            ),
            "Calendar" => {
                let remote = self.feeds.values.get("Calendar").map(|c| &c.events);
                let next = veladock::agenda::next(&self.cfg.events, remote, now.naive_local());
                tiles::calendar(ui, r, now.date_naive(), next, fg);
            }
            "Day Timeline" => {
                let n = day.map_or(0, |d| d.total());
                p.text(
                    pos2(r.left() + 8. * s, r.top() + 10. * s),
                    Align2::LEFT_CENTER,
                    now.format("%d.%m").to_string(),
                    FontId::proportional(11. * s),
                    fg,
                );
                p.text(
                    pos2(r.right() - 8. * s, r.top() + 10. * s),
                    Align2::RIGHT_CENTER,
                    veladock::local_format!(
                        "{} ч {} м   •   Фокус × {}",
                        "{} h {} m   •   Focus × {}",
                        n / 3600,
                        n / 60 % 60,
                        day.map_or(0, |d| d.rounds)
                    ),
                    FontId::proportional(11. * s),
                    sub,
                );
                self.timeline(
                    ui,
                    Rect::from_min_max(r.min + vec2(8. * s, 20. * s), r.max - vec2(8. * s, 4. * s)),
                    now.date_naive(),
                );
            }
            "Screen Time" => tiles::screen_time(ui, r, day, fg, accent),
            name if GROUPS[0].1.contains(&name) => {
                self.clock_tile(ui, r, name, fg, now, face == Face::Preview)
            }
            "Storage" => {
                if let Some((free, total)) = self.storage {
                    tiles::storage(ui, r, free, total, fg)
                } else {
                    symbol("—")
                }
            }
            "Recycle Bin" => {
                let count = self.bin.map_or(0, |(n, _)| n);
                tiles::glyph(
                    ui,
                    c,
                    '\u{e74d}',
                    "♲",
                    20. * s,
                    if count > 0 { fg } else { sub },
                );
                if count > 0 {
                    let at = c + vec2(11., -10.) * s;
                    let badge = if count > 99 {
                        "99+".into()
                    } else {
                        count.to_string()
                    };
                    p.rect_filled(
                        Rect::from_center_size(at, vec2(10. + 5. * badge.len() as f32, 15.) * s),
                        8. * s,
                        accent,
                    );
                    text(ui, at, &badge, 10. * s, Color32::WHITE);
                }
            }
            "Recently Opened" => {
                text(ui, pos2(r.left() + 16. * s, c.y), "↶", 20. * s, sub);
                for (i, (path, _)) in self.cfg.recent.iter().take(4).enumerate() {
                    if let Some(icon) = self.icons.get(ui.ctx(), path, false) {
                        let rect = Rect::from_center_size(
                            pos2(r.left() + (46. + 33. * i as f32) * s, c.y),
                            Vec2::splat(25. * s),
                        );
                        p.image(
                            icon.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                }
                if self.cfg.recent.is_empty() {
                    text(ui, c, tr("Недавние"), 13. * s, sub);
                }
            }
            "Search" | "Commands" if face == Face::Inline => text(
                ui,
                pos2(r.left() + 14., c.y),
                if id == "Search" { "⌕" } else { "›" },
                21.,
                if id == "Search" { sub } else { GREEN },
            ),
            "Search" => label(tr("Поиск"), tr("Сеть или папка")),
            "Smart Search" => label(tr("Умный поиск"), tr("⌕  Найти…")),
            "Phone" => {
                if let Some(link) = &self.phone.session {
                    if let Some((name, _)) = link.incoming() {
                        label(tr("Принять файл"), &name);
                    } else {
                        label(tr("Обмен включён"), &duration(link.left()));
                    }
                } else {
                    label(tr("Телефон"), tr("Обмен по Wi-Fi"));
                }
            }
            "Talk" => {
                let live = self.smart.listening.is_some();
                p.circle_filled(
                    pos2(r.left() + 18. * s, c.y),
                    6. * s,
                    if live { RED } else { self.accent() },
                );
                text(
                    ui,
                    c + vec2(9. * s, 0.),
                    if live {
                        tr("Слушаю")
                    } else {
                        tr("Голос")
                    },
                    13. * s,
                    fg,
                );
            }
            "Commands" => label(tr("Команды"), tr(">_   Запуск")),
            "Downloads" => self.download_tile(ui, r, fg),
            "Screenshot Capture" | "Recent Screenshots" => self.shot_tile(ui, r, fg, id, hover),
            "Tray" => self.tray_tile(ui, r, sub),
            "Language" => tiles::language(ui, c, &shell::language(self.last), s, fg),
            "Theme Toggle" => tiles::theme(ui, c, self.light_theme, s, fg),
            "Show Desktop" | "Keyboard" | "Do Not Disturb" | "Notifications" => {
                let (icon, alt) = match id {
                    "Show Desktop" => ('\u{e7fb}', "▭"),
                    "Keyboard" => ('\u{e765}', "⌨"),
                    "Do Not Disturb" => ('\u{e708}', "☾"),
                    _ => ('\u{ea8f}', "☷"),
                };
                p.circle_filled(c, h * 0.37, fg.gamma_multiply(0.065));
                tiles::glyph(ui, c, icon, alt, 17. * s, fg);
            }
            "Quick Toggles" => self.paint_switches(ui, r, fg, accent),
            "Wallpaper Gallery" => self.wallpaper_tile(ui, r),
            _ => {
                let live = self.feeds.values.get(id);
                let sample = (face == Face::Preview && live.is_none()).then(|| gallery::sample(id));
                if let Some(data) = live.or(sample.as_ref()) {
                    if matches!(id, "Stock" | "Metric") && !data.points.is_empty() {
                        online::quote_tile(ui, r, id, data, fg);
                        return;
                    }
                    if id == "DataFast" && !data.points.is_empty() {
                        label(&data.title, &data.value);
                        return;
                    }
                    if let Some(w) = &data.weather {
                        weather::draw(ui, r, id, fg, &data.title, w);
                        return;
                    }
                    if !data.meters.is_empty() {
                        online::meters(ui, r, id, fg, &data.meters);
                        return;
                    }
                    if let Some(a) = &data.activity {
                        let top = veladock::local_format!(
                            "{} за день    {} за 7 д.    {} подряд",
                            "{} today    {} in 7 d    {} streak",
                            a.days.last().copied().unwrap_or_default(),
                            a.week,
                            a.streak
                        );
                        p.text(
                            c - vec2(0., 16. * s),
                            Align2::CENTER_CENTER,
                            top,
                            strong(10. * s),
                            fg,
                        );
                        let vals = &a.days[a.days.len().saturating_sub(39)..];
                        let max = vals.iter().copied().max().unwrap_or_default().max(1) as f32;
                        let step = (r.width() - 14. * s) / 13.;
                        for (i, n) in vals.iter().enumerate() {
                            let pt = pos2(
                                r.left() + 7. * s + (i as f32 % 13. + 0.5) * step,
                                c.y + ((i / 13) as f32 * 10. - 4.) * s,
                            );
                            let color = if *n == 0 {
                                fg.gamma_multiply(0.11)
                            } else {
                                GREEN.gamma_multiply(0.3 + 0.7 * (*n as f32 / max).sqrt())
                            };
                            p.rect_filled(
                                Rect::from_center_size(pt, vec2(step - 2. * s, 8. * s)),
                                2,
                                color,
                            );
                        }
                        return;
                    }
                    if !data.stocks.is_empty() {
                        for (i, (name, price, change)) in data.stocks.iter().take(3).enumerate() {
                            let y = c.y + (i as f32 - 1.) * 15. * s;
                            p.text(
                                pos2(r.left() + 8. * s, y),
                                Align2::LEFT_CENTER,
                                short(name, 7),
                                strong(10.5 * s),
                                fg,
                            );
                            p.text(
                                pos2(c.x + 8. * s, y),
                                Align2::RIGHT_CENTER,
                                short(price, 9),
                                FontId::proportional(10.5 * s),
                                fg,
                            );
                            p.text(
                                pos2(r.right() - 8. * s, y),
                                Align2::RIGHT_CENTER,
                                tr(change),
                                strong(10.5 * s),
                                if change == "ранее" {
                                    sub
                                } else if change.starts_with('-') {
                                    RED
                                } else {
                                    GREEN
                                },
                            );
                        }
                        return;
                    }
                    if !data.rates.is_empty()
                        && let Some((a, b)) = self.cfg.pair.split_once('/')
                        && let Some(sum) = data.convert(self.cfg.amount, a, b)
                    {
                        if self.page == "widgets" {
                            label(
                                &format!("{} {a}", self.cfg.amount),
                                &format!("{sum:.2} {b}"),
                            );
                        }
                        return;
                    }
                    if matches!(id, "Polar Overview" | "DeepSeek Balance")
                        && data.rows.len() >= 3
                        && data.rows[..3].iter().all(|row| row.contains("    "))
                    {
                        let mut left = r.left() + 9. * s;
                        if id == "DeepSeek Balance" {
                            let at = r.left_center() + vec2(24., 0.) * s;
                            p.rect_filled(
                                Rect::from_center_size(at, Vec2::splat(36. * s)),
                                9. * s,
                                rgb(78, 105, 249),
                            );
                            p.text(
                                at,
                                Align2::CENTER_CENTER,
                                "D",
                                strong(23. * s),
                                Color32::WHITE,
                            );
                            left += 40. * s;
                        }
                        for (i, row) in data.rows.iter().take(3).enumerate() {
                            if let Some((caption, value)) = row.split_once("    ") {
                                let y = c.y + (i as f32 - 1.) * 15.5 * s;
                                let amount = p.text(
                                    pos2(r.right() - 9. * s, y),
                                    Align2::RIGHT_CENTER,
                                    short(value, 16),
                                    strong(12. * s),
                                    fg,
                                );
                                tiles::line(
                                    p,
                                    pos2(left, y),
                                    amount.left() - left - 3. * s,
                                    caption,
                                    FontId::proportional(11. * s),
                                    sub,
                                );
                            }
                        }
                        return;
                    }
                    if veladock::revenue::STORES.contains(&id) && !data.points.is_empty() {
                        label(&data.title, &data.value);
                        return;
                    }
                    if !data.points.is_empty() {
                        let market = matches!(id, "Stock Chart" | "Crypto");
                        let trend = market
                            || matches!(id, "DataFast Chart" | "Plausible" | "Search Console");
                        let color = if trend && data.stale {
                            sub
                        } else if trend && data.title.contains("  -") {
                            RED
                        } else {
                            GREEN
                        };
                        let x = r.left() + 8. * s;
                        let y = c.y - 14. * s;
                        let title = if id == "Search Console" {
                            "Google"
                        } else if market {
                            data.title.split_whitespace().next().unwrap_or(id)
                        } else {
                            id.trim_end_matches(" Chart")
                        };
                        p.text(
                            pos2(x, y),
                            Align2::LEFT_CENTER,
                            short(title, 12),
                            strong(11. * s),
                            fg,
                        );
                        p.text(
                            pos2(r.right() - 8. * s, y),
                            Align2::RIGHT_CENTER,
                            short(&data.value, 15),
                            strong(12. * s),
                            fg,
                        );
                        if trend && let Some((_, change)) = data.title.split_once("  ") {
                            p.text(
                                pos2(x, y + 13. * s),
                                Align2::LEFT_CENTER,
                                tr(change),
                                strong(10. * s),
                                color,
                            );
                        }
                        let rect = Rect::from_min_max(
                            pos2(x, if trend { c.y + 6. * s } else { c.y - 3. * s }),
                            r.max - vec2(8., 5.) * s,
                        );
                        chart(ui, rect, &data.points, color);
                        return;
                    }
                    label(veladock::catalog::display(&data.title), &data.value);
                } else {
                    label(veladock::catalog::display(id), tr("Подключить"))
                }
            }
        }
    }

    fn detail(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "Quick Toggles" => self.quick(ui),
            "Screenshot Capture" | "Recent Screenshots" => self.shots_panel(ui),
            "Downloads" => self.downloads(ui),
            "Phone" => self.phone.panel(ui, self.hwnd),
            "Talk" => self.speech(ui),
            "Smart Search" => self.smart_search(ui),
            "Recorder" => {
                if self.m.mic_muted == Some(true) {
                    ui.colored_label(RED, tr("Микрофон выключен в Windows."));
                }
                if ui
                    .button(if self.recording.is_some() {
                        tr("Остановить и сохранить")
                    } else {
                        tr("Начать запись")
                    })
                    .clicked()
                {
                    self.record();
                }
                if let Some(path) = &self.last_memo
                    && ui
                        .link(path.file_name().unwrap_or_default().to_string_lossy())
                        .clicked()
                {
                    shell::open(&path.to_string_lossy());
                }
                if let Ok(dir) = crate::recorder::folder() {
                    ui.weak(dir.to_string_lossy());
                    if ui.button(tr("Открыть папку записей")).clicked() {
                        match std::fs::create_dir_all(&dir) {
                            Ok(_) => {
                                shell::open(&dir.to_string_lossy());
                            }
                            Err(e) => self.err = e.to_string(),
                        }
                    }
                }
                if ui.link(tr("Доступ к микрофону")).clicked() {
                    shell::open("ms-settings:privacy-microphone");
                }
            }
            "Apps" | "Search" | "Commands" => self.files(ui, id),
            "Audio Output" | "Microphone" => self.mixer_panel(ui),
            "Brightness" => {
                if ui.button(tr("Режим экрана…")).clicked() {
                    self.go("display_mode");
                }
                if let Some(mut v) = self.brightness.value {
                    if ui
                        .add(Slider::new(&mut v, 0.0..=1.0).text(tr("Яркость")))
                        .changed()
                    {
                        self.brightness.set(v);
                    }
                    ui.horizontal(|u| {
                        for (label, setting) in
                            [(tr("День"), 0.9), (tr("Вечер"), 0.5), (tr("Ночь"), 0.2)]
                        {
                            if u.button(label).clicked() {
                                self.brightness.set(setting);
                            }
                        }
                    });
                } else {
                    ui.label(tr("Регулировка яркости через DDC/CI или WMI недоступна."));
                    if ui.button(tr("Повторить")).clicked() {
                        self.brightness.refresh();
                    }
                }
                if ui.button(tr("Настройки экрана")).clicked() {
                    shell::open("ms-settings:display");
                }
            }
            "Network" => {
                ui.label(format!(
                    "↓ {}    ↑ {}",
                    metrics::speed(self.m.down),
                    metrics::speed(self.m.up)
                ));
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 130.), Sense::hover());
                system::traffic(ui, r, &self.m);
                if ui.button(tr("Сеть и Интернет")).clicked() {
                    shell::open("ms-settings:network-status");
                }
            }
            "Device Batteries" => {
                if let Some(shell::Battery { level: n, ac, .. }) = self.m.power {
                    ui.strong(veladock::local_format!(
                        "ПК    {n}%    {}",
                        "PC    {n}%    {}",
                        if ac {
                            tr("от сети")
                        } else {
                            tr("от батареи")
                        }
                    ));
                }
                for (name, n) in &self.batteries.levels {
                    ui.label(format!("{name}    {n}%"));
                }
                if self.batteries.levels.is_empty() {
                    ui.weak(tr(
                        "Нет подключённых устройств Bluetooth LE с доступным зарядом.",
                    ));
                }
                ui.horizontal(|u| {
                    if u.button(tr("Обновить")).clicked() {
                        self.batteries.next = 0;
                    }
                    if u.button("Bluetooth").clicked() {
                        shell::open(radio::SETTINGS[1]);
                    }
                });
            }
            id if id.starts_with("Battery") => {
                ui.label(self.m.power.map_or(
                    tr("Батарея не обнаружена").into(),
                    |shell::Battery { level: v, ac, .. }| {
                        format!(
                            "{v}% • {}",
                            if ac {
                                tr("от сети")
                            } else {
                                tr("от батареи")
                            }
                        )
                    },
                ));
                if ui.button(tr("Электропитание")).clicked() {
                    shell::open("ms-settings:powersleep");
                }
            }
            id if id.starts_with("Now Playing") => self.player_panel(ui),
            "Temperature" => system::sensors(ui, &self.m, &mut self.cfg.fahrenheit),
            "Tray" => self.tray_options(ui),
            "CPU" | "RAM" | "System Stats" | "Top CPU" | "Top RAM" | "Language"
            | "Theme Toggle" | "Do Not Disturb" | "Notifications" | "Keyboard" | "Show Desktop" => {
                if ui.button(tr("Выполнить")).clicked() {
                    self.page.clear();
                    self.click(id, ui.max_rect(), ui.max_rect().center())
                }
            }
            "Timer" | "Stopwatch" | "Pomodoro" | "Notes" | "Todos" | "Day Timeline"
            | "Screen Time" | "Day Progress" | "Year Progress" | "Month Progress" => {
                self.productivity(ui, id)
            }
            _ => self.online(ui, id),
        }
    }
}
impl Drop for Dock {
    fn drop(&mut self) {
        self.save();
    }
}
mod apps;
mod calendar;
mod clocks;
mod disk;
mod effects;
mod files;
mod gallery;
mod layout;
mod media;
mod online;
mod phone;
mod preferences;
mod productivity;
mod recent;
mod reminders;
mod search;
mod shots;
mod switches;
mod system;
mod tiles;
mod tray;
mod wallpaper;
mod weather;
const BLUE: Color32 = rgb(10, 132, 255);
const GREEN: Color32 = rgb(33, 194, 102);
const RED: Color32 = rgb(245, 65, 59);
const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
fn stem(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
}
fn short(v: &str, n: usize) -> String {
    let mut chars = v.chars();
    let mut s: String = chars.by_ref().take(n).collect();
    if chars.next().is_some() {
        s.pop();
        s.push('…');
    }
    s
}
fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
fn text(ui: &Ui, at: Pos2, s: &str, size: f32, color: Color32) {
    ui.painter().text(
        at,
        Align2::CENTER_CENTER,
        s,
        FontId::proportional(size),
        color,
    );
}
fn arc(ui: &Ui, c: Pos2, r: f32, v: f32, color: Color32) {
    let pts = (0..=48)
        .map(|i| {
            c + Vec2::angled(std::f32::consts::TAU * (i as f32 / 48. * v.clamp(0., 1.) - 0.25)) * r
        })
        .collect();
    ui.painter()
        .add(Shape::line(pts, Stroke::new(r * 0.15, color)));
}
fn chart(ui: &Ui, r: Rect, data: &[f32], color: Color32) {
    let max = data.iter().copied().fold(f32::MIN, f32::max);
    let min = data.iter().copied().fold(f32::MAX, f32::min);
    plot_series(ui, r, data, color, min, max);
}
fn plot_series(ui: &Ui, r: Rect, data: &[f32], color: Color32, min: f32, max: f32) {
    if data.len() < 2 {
        return;
    }
    let pts = data
        .iter()
        .enumerate()
        .map(|(i, n)| {
            pos2(
                r.left() + r.width() * i as f32 / (data.len() - 1) as f32,
                r.bottom() - r.height() * (n - min) / (max - min).max(0.00001),
            )
        })
        .collect();
    ui.painter()
        .add(Shape::line(pts, Stroke::new(1.5_f32, color)));
}
fn dots(ui: &Ui, r: Rect, v: f32, n: usize, fg: Color32, sub: Color32, label: &str) {
    let cols = n / 3;
    let step = (r.width() - 12.) / cols as f32;
    for i in 0..n {
        let c = r.min
            + vec2(
                6. + step * (0.5 + (i % cols) as f32),
                r.height() * (0.16 + 0.175 * (i / cols) as f32),
            );
        ui.painter().circle_filled(
            c,
            (step * 0.37).min(r.height() * 0.078),
            if (i as f32) < v * n as f32 {
                fg
            } else {
                sub.gamma_multiply(0.22)
            },
        );
    }
    text(
        ui,
        r.center() + vec2(0., r.height() * 0.29),
        label,
        r.height() * 0.21,
        sub,
    );
}
fn analog(ui: &Ui, c: Pos2, r: f32, h: u32, m: u32, color: Color32) {
    let tick = |f: f32| Vec2::angled((f - 0.25) * std::f32::consts::TAU) * r;
    for i in 0..12 {
        let t = tick(i as f32 / 12.);
        ui.painter().line_segment(
            [c + t * if i % 3 == 0 { 0.77 } else { 0.87 }, c + t],
            Stroke::new(
                if i % 3 == 0 { 1.65_f32 } else { 1_f32 },
                color.gamma_multiply(0.8),
            ),
        );
    }
    for (f, l) in [
        ((h as f32 + m as f32 / 60.) / 12., 0.55),
        (m as f32 / 60., 0.85),
    ] {
        ui.painter()
            .line_segment([c, c + tick(f) * l], Stroke::new(1.7_f32, color));
    }
    ui.painter().circle_filled(c, 1.7, RED);
}
