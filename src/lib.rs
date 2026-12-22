pub mod activity;
pub mod agenda;
pub mod catalog;
pub mod feeds;
pub mod i18n;
pub mod launcher;
pub mod layout;
pub mod mail;
pub mod markets;
pub mod motion;
pub mod oauth;
#[cfg(any(windows, test))]
pub mod opencode;
pub mod phone;
pub mod quick;
pub mod revenue;
pub mod search;
pub mod sites;
pub mod storage;
pub mod timer;
pub mod tray;
pub mod usage;
pub mod wallpaper;
pub mod wave;

#[cfg(windows)]
pub fn known_folder(id: &windows::core::GUID) -> windows::core::Result<std::path::PathBuf> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = p.to_string();
        CoTaskMemFree(Some(p.as_ptr().cast()));
        Ok(path?.into())
    }
}
use chrono::{Datelike, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

pub const GROUPS: &[(&str, &[&str])] = &[
    (
        "Часы",
        &[
            "Clock",
            "Flip Clock",
            "World Clocks",
            "Analog Classic",
            "Analog Classic Dark",
            "7 Days",
            "World Clock",
            "World Time",
            "Today",
            "Date",
            "Day Number",
            "Analog Minimal",
            "Segment Clock",
            "Clock & Weather",
        ],
    ),
    (
        "Продуктивность",
        &[
            "Day Timeline",
            "Screen Time",
            "Pomodoro",
            "Timer",
            "Stopwatch",
            "Todos",
            "Notes",
            "Calendar",
            "WhatsApp",
            "Currency",
        ],
    ),
    (
        "Система",
        &[
            "System Stats",
            "Top CPU",
            "Top RAM",
            "Tray",
            "Language",
            "Temperature",
            "CPU",
            "RAM",
            "Network",
            "Battery",
            "Battery Ring",
            "Battery Core",
            "Battery Dots",
            "Battery Gauge",
            "Device Batteries",
            "Quick Toggles",
            "Brightness",
            "Theme Toggle",
            "Do Not Disturb",
            "Notifications",
            "Show Desktop",
            "Keyboard",
            "Month Progress",
            "Day Progress",
            "Year Progress",
        ],
    ),
    (
        "Приложения",
        &[
            "Apps",
            "Recently Opened",
            "Recycle Bin",
            "Search",
            "Smart Search",
            "Talk",
            "Phone",
            "Commands",
            "Storage",
            "Downloads",
            "Screenshot Capture",
            "Recent Screenshots",
        ],
    ),
    (
        "Музыка и звук",
        &[
            "Now Playing",
            "Audio Output",
            "Microphone",
            "Recorder",
            "Now Playing (compact)",
            "Now Playing Mini",
            "Now Playing Bar",
        ],
    ),
    (
        "Погода",
        &[
            "Weather",
            "Weather Details",
            "Weather Forecast",
            "Today & Forecast",
            "Weather Status",
            "Hourly",
            "Sunrise & Sunset",
            "UV & Air",
        ],
    ),
    (
        "Рынки",
        &[
            "Stock",
            "Stock Chart",
            "Stock Watchlist",
            "Metric",
            "Crypto",
        ],
    ),
    (
        "Сеть и почта",
        &[
            "Wallpaper Gallery",
            "Gmail",
            "GitHub Activity",
            "GitHub",
            "GitHub Overview",
            "LeetCode Stats",
        ],
    ),
    ("Разработка", &["Resend", "Linear", "Supabase"]),
    (
        "ИИ",
        &[
            "AI Limits",
            "Claude Usage",
            "Claude Plan Usage",
            "ChatGPT Usage",
            "Gemini Usage",
            "Grok Usage",
            "DeepSeek Balance",
            "GLM Usage",
            "OpenCode Usage",
            "OpenCode Plan Usage",
            "Cursor Usage",
        ],
    ),
    (
        "Аналитика",
        &[
            "Search Console",
            "DataFast",
            "DataFast Chart",
            "Plausible",
            "Dub",
        ],
    ),
    ("Соцсети", &["X Profile", "TikTok", "YouTube", "Instagram"]),
    (
        "Финансы",
        &[
            "Total Revenue",
            "Polar",
            "Polar Chart",
            "Polar Overview",
            "Stripe",
            "Stripe Chart",
            "Dodo Payments",
            "Dodo Chart",
            "Shopify",
            "Shopify Chart",
            "Lemon Squeezy",
            "Lemon Squeezy Chart",
            "Paddle",
            "Paddle Chart",
            "Gumroad",
            "Gumroad Chart",
        ],
    ),
];
pub const THEMES: [&str; 5] = ["Liquid Glass", "iOS Glass", "Black", "White", "Midnight"];
pub fn known(name: &str) -> bool {
    GROUPS.iter().any(|g| g.1.contains(&name))
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
#[serde(default)]
pub struct Day {
    pub hours: [u32; 24],
    pub apps: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sites: BTreeMap<String, u32>,
    pub rounds: u32,
    pub completed: u32,
    pub rounds_at: Vec<u16>,
    pub categories: [[u16; 24]; 5],
}
pub const CATEGORIES: [&str; 5] = ["Работа", "Браузер", "Связь", "Медиа", "Другое"];
fn category(app: &str) -> usize {
    match app.to_ascii_lowercase().trim_end_matches(".exe") {
        "code" | "devenv" | "idea64" | "rustrover64" | "notepad" | "notepad++" | "excel"
        | "winword" | "powerpnt" | "soffice.bin" | "windowsterminal" | "cmd" | "powershell"
        | "obsidian" => 0,
        "chrome" | "firefox" | "msedge" | "opera" | "brave" | "vivaldi" | "browser" => 1,
        "slack" | "teams" | "ms-teams" | "whatsapp" | "telegram" | "zoom" | "discord"
        | "outlook" | "thunderbird" => 2,
        "spotify" | "vlc" | "mpv" | "wmplayer" | "music.ui" | "video.ui" | "obs64"
        | "photoshop" | "premiere pro" | "resolve" => 3,
        _ => 4,
    }
}
impl Day {
    pub fn total(&self) -> u64 {
        self.hours.iter().map(|x| *x as u64).sum()
    }
    pub fn track(&mut self, hour: usize, app: &str, seconds: u32) {
        if seconds > 5 || app.is_empty() || hour >= 24 {
            return;
        }
        self.hours[hour] = self.hours[hour].saturating_add(seconds);
        let slot = &mut self.categories[category(app)][hour];
        *slot = slot.saturating_add(seconds as u16);
        let n = self.apps.entry(app.to_owned()).or_default();
        *n = n.saturating_add(seconds);
    }
}
fn calendar_flags<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[bool; 3], D::Error> {
    let values = Vec::<bool>::deserialize(d)?;
    match values.as_slice() {
        [google, outlook] => Ok([*google, *outlook, false]),
        [google, outlook, icloud] => Ok([*google, *outlook, *icloud]),
        _ => Err(serde::de::Error::custom("Неверная настройка календарей")),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub layout: Vec<String>,
    pub profiles: Vec<layout::Profile>,
    pub active: usize,
    pub style: layout::Style,
    #[serde(deserialize_with = "quick::decode")]
    pub switches: quick::Buttons,
    pub top: bool,
    pub theme: usize,
    pub size: usize,
    pub mode: usize,
    pub monitor: usize,
    pub autohide: bool,
    pub lift: u16,
    pub opacity: u8,
    pub use12: bool,
    pub seconds: bool,
    pub fahrenheit: bool,
    pub talk_key: bool,
    pub todo_key: bool,
    pub zones: Vec<i32>,
    pub clock_count: usize,
    pub notes: String,
    pub notebook: Vec<String>,
    pub todos: Vec<timer::Todo>,
    pub reminders: [u16; 3],
    pub sounds: [String; 3],
    pub focus_music: String,
    pub timer_presets: Vec<u64>,
    pub event_lead: u16,
    pub quiet_hours: Option<[u8; 2]>,
    pub events: BTreeMap<String, String>,
    #[serde(deserialize_with = "calendar_flags")]
    pub calendars: [bool; 3],
    pub ai: [String; 2],
    pub stores: Vec<String>,
    pub revenue_goal: String,
    pub goal_currency: String,
    pub ics: String,
    pub cities: Vec<String>,
    pub timer: u64,
    pub focus: u64,
    pub rest: u64,
    pub long_rest: u64,
    pub apps: launcher::Options,
    pub pins: Vec<String>,
    pub tray: Vec<tray::Pin>,
    pub hidden_pins: Vec<String>,
    pub recent: Vec<(String, i64)>,
    pub commands: BTreeMap<String, String>,
    pub track: bool,
    pub track_sites: bool,
    pub english: bool,
    pub check_updates: bool,
    pub days: BTreeMap<String, Day>,
    pub city: String,
    pub ticker: String,
    pub stock: String,
    pub tickers: String,
    pub coin: String,
    pub metric: String,
    pub binance: bool,
    pub pair: String,
    pub amount: f64,
    pub user: String,
    pub drive: String,
    pub source: BTreeMap<String, String>,
    pub wall_dir: String,
    pub rotation: wallpaper::Rotation,
    pub default_alert: bool,
    pub whatsapp_notifications: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: [
                "Battery",
                "Audio Output",
                "Year Progress",
                "Apps",
                "CPU",
                "RAM",
                "Screen Time",
                "Clock",
            ]
            .map(str::to_owned)
            .to_vec(),
            profiles: vec![layout::Profile::default()],
            active: 0,
            style: Default::default(),
            switches: quick::DEFAULT,
            top: false,
            theme: 3,
            size: 1,
            mode: 1,
            monitor: 0,
            autohide: false,
            lift: 5,
            opacity: 88,
            use12: false,
            seconds: false,
            fahrenheit: false,
            talk_key: false,
            todo_key: false,
            zones: vec![0, 180, 540, -300, 60, 330],
            clock_count: 3,
            notes: String::new(),
            notebook: vec![],
            todos: vec![],
            reminders: [0; 3],
            sounds: Default::default(),
            focus_music: String::new(),
            timer_presets: vec![],
            event_lead: 0,
            quiet_hours: None,
            events: BTreeMap::new(),
            calendars: [false; 3],
            ai: ["ChatGPT Usage".into(), "Claude Usage".into()],
            stores: vec![],
            revenue_goal: String::new(),
            goal_currency: "USD".into(),
            ics: String::new(),
            cities: vec![String::new(); 6],
            timer: 60,
            focus: 25,
            rest: 5,
            long_rest: 15,
            apps: Default::default(),
            pins: vec![],
            tray: vec![],
            hidden_pins: vec![],
            recent: vec![],
            commands: BTreeMap::new(),
            track: true,
            track_sites: false,
            english: false,
            check_updates: false,
            days: BTreeMap::new(),
            city: "Moscow".into(),
            ticker: "AAPL".into(),
            stock: "AAPL".into(),
            tickers: "MSFT,AAPL,NVDA".into(),
            coin: "BTCUSDT".into(),
            metric: "BTCUSD".into(),
            binance: false,
            pair: "USD/EUR".into(),
            amount: 1.,
            user: String::new(),
            drive: "C:\\".into(),
            source: BTreeMap::new(),
            wall_dir: String::new(),
            rotation: Default::default(),
            default_alert: true,
            whatsapp_notifications: false,
        }
    }
}
impl Settings {
    pub fn sync_calendar(&self) -> bool {
        (self.calendars.contains(&true) || !self.ics.trim().is_empty())
            && self.layout.iter().any(|id| {
                GROUPS[0].1.contains(&id.as_str())
                    || matches!(id.as_str(), "Calendar" | "Day Timeline")
            })
    }
    pub fn week(&self, date: NaiveDate) -> ([u64; 7], BTreeMap<&str, u64>, u64) {
        let monday =
            date - chrono::Duration::days(i64::from(date.weekday().num_days_from_monday()));
        let mut apps = BTreeMap::new();
        let mut rounds = 0;
        let days = std::array::from_fn(|i| {
            let day = monday + chrono::Duration::days(i as i64);
            let Some(d) = self.days.get(&day.to_string()) else {
                return 0;
            };
            rounds += u64::from(d.rounds);
            for (app, sec) in &d.apps {
                *apps.entry(app.as_str()).or_default() += u64::from(*sec);
            }
            d.total()
        });
        (days, apps, rounds)
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let data = match fs::read(path) {
            Ok(x) => x,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut s: Self = serde_json::from_slice(&data)?;
        s.size = s.size.min(2);
        s.theme = s.theme.min(4);
        s.mode = s.mode.min(2);
        s.lift = s.lift.min(100);
        s.opacity = s.opacity.clamp(35, 100);
        s.amount = s.amount.clamp(0., 1e15);
        if !s.pair.split_once('/').is_some_and(|(a, b)| {
            [a, b]
                .iter()
                .all(|v| v.len() == 3 && v.bytes().all(|c| c.is_ascii_uppercase()))
        }) {
            s.pair = "USD/EUR".into();
        }
        s.timer = s.timer.clamp(1, 86400);
        s.timer_presets.retain(|t| (1..=86400).contains(t));
        s.timer_presets.truncate(9);
        s.event_lead = s.event_lead.min(120);
        for n in &mut s.reminders {
            *n = (*n).min(360);
        }
        s.quiet_hours = s.quiet_hours.filter(|a| a[0] < 24 && a[1] < 24);
        s.focus = s.focus.clamp(1, 180);
        s.rest = s.rest.clamp(1, 60);
        s.long_rest = s.long_rest.clamp(1, 90);
        s.clock_count = s.clock_count.clamp(1, 6);
        s.zones.resize(6, 0);
        s.cities.resize(6, String::new());
        for z in &mut s.zones {
            *z = (*z).clamp(-720, 840)
        }
        s.normalize_layout();
        tray::clean(&mut s.tray);
        s.apps.icon_size = s.apps.icon_size.min(2);
        s.apps.speed = s.apps.speed.min(2);
        s.apps.keys = s.apps.keys.min(2);
        s.apps.zoom = s.apps.zoom.min(200);
        s.apps.indicator = s.apps.indicator.min(2);
        s.apps.groups.retain(|g| g.paths.len() > 1);
        Ok(s)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        use std::io::Write;
        if let Some(p) = path.parent() {
            fs::create_dir_all(p)?;
        }
        let tmp = path.with_extension("tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, path)
    }
    pub fn insert(&mut self, id: &str, mut index: usize) {
        if !known(id) {
            return;
        }
        if let Some(i) = self.layout.iter().position(|v| v == id) {
            self.layout.remove(i);
            if i < index {
                index -= 1;
            }
        }
        self.layout.insert(index.min(self.layout.len()), id.into());
    }
}
pub fn progress(time: chrono::NaiveDateTime) -> [f32; 3] {
    let d = time.date();
    let end = NaiveDate::from_ymd_opt(d.year(), d.month(), 1)
        .unwrap()
        .checked_add_months(chrono::Months::new(1))
        .unwrap();
    let day = time.num_seconds_from_midnight() as f32 / 86400.;
    [
        day,
        (d.day0() as f32 + day) / (end - d.with_day(1).unwrap()).num_days() as f32,
        (d.ordinal0() as f32 + day) / if d.leap_year() { 366. } else { 365. },
    ]
}
pub fn same_monitor(interface: &str, instance: &str) -> bool {
    let Some((dev, _)) = interface
        .strip_prefix(r"\\?\")
        .and_then(|s| s.split_once("#{"))
    else {
        return false;
    };
    let normalized = dev.replace('#', r"\");
    if !normalized.to_ascii_uppercase().starts_with(r"DISPLAY\")
        || normalized.matches('\\').count() != 2
    {
        return false;
    }
    let base = instance
        .rsplit_once('_')
        .filter(|(_, n)| n.parse::<u32>().is_ok())
        .map_or(instance, |(s, _)| s);
    normalized.eq_ignore_ascii_case(instance) || normalized.eq_ignore_ascii_case(base)
}
pub fn full_screen(bounds: [i32; 4], window: [i32; 4]) -> bool {
    window[0] <= bounds[0]
        && window[1] <= bounds[1]
        && window[2] >= bounds[2]
        && window[3] >= bounds[3]
}
pub fn clock_digits(hour: u32, minute: u32, use12: bool) -> [usize; 4] {
    let h = if use12 { (hour + 11) % 12 + 1 } else { hour };
    [h / 10, h % 10, minute / 10, minute % 10].map(|n| n as usize)
}
pub const SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
pub fn clock(use12: bool, seconds: bool) -> &'static str {
    match (use12, seconds) {
        (true, true) => "%I:%M:%S %p",
        (true, false) => "%I:%M %p",
        (false, true) => "%H:%M:%S",
        _ => "%H:%M",
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog() {
        let all = GROUPS
            .iter()
            .flat_map(|g| g.1)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(all.len(), 126);
        assert!(Settings::default().layout.iter().all(|x| known(x)));
    }
    #[test]
    fn digits() {
        assert_eq!(clock_digits(0, 7, true), [1, 2, 0, 7]);
        assert_eq!(clock_digits(12, 0, true), [1, 2, 0, 0]);
        assert_eq!(clock_digits(23, 59, false), [2, 3, 5, 9]);
        assert_eq!(SEGMENTS.map(u8::count_ones), [6, 2, 5, 5, 4, 5, 6, 3, 7, 6]);
        assert_eq!(
            SEGMENTS
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            10
        );
    }
    #[test]
    fn date_progress() {
        let t = NaiveDate::from_ymd_opt(2024, 2, 29)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert_eq!(progress(t), [0.5, 28.5 / 29., 59.5 / 366.]);
    }
    #[test]
    fn drag() {
        let mut s = Settings::default();
        s.layout.clear();
        s.insert("Timer", 100);
        s.insert("Clock", 0);
        s.insert("Clock", 2);
        s.insert("junk", 0);
        assert_eq!(s.layout, ["Timer", "Clock"]);
    }
    #[test]
    fn settings() {
        let p = std::env::temp_dir().join(format!("vela-{}.json", std::process::id()));
        let s = Settings {
            notes: "заметка 🎧".into(),
            layout: vec!["RAM".into(), "RAM".into(), "unknown".into()],
            pair: "XX/<invalid>".into(),
            amount: -4.,
            size: 42,
            ..Default::default()
        };
        s.save(&p).unwrap();
        s.save(&p).unwrap();
        let s = Settings::load(&p).unwrap();
        assert_eq!(s.notes, "заметка 🎧");
        assert_eq!(s.size, 2);
        assert_eq!((s.pair.as_str(), s.amount), ("USD/EUR", 0.));
        assert_eq!(s.layout, ["RAM"]);
        fs::write(
            &p,
            br#"{"cities":["Asia/Tokyo","",""],"zones":[0,180,540],"clock_count":12,"calendars":[true,false],"layout":["Clock"]}"#,
        )
        .unwrap();
        let old = Settings::load(&p).unwrap();
        assert_eq!(old.clock_count, 6);
        assert_eq!(old.calendars, [true, false, false]);
        assert!(old.sync_calendar());
        assert_eq!(old.cities[0], "Asia/Tokyo");
        assert_eq!(old.cities.len(), 6);
        assert_eq!(old.zones, [0, 180, 540, 0, 0, 0]);
        fs::write(&p, b"{").unwrap();
        assert!(Settings::load(&p).is_err());
        fs::remove_file(p).unwrap();
    }
    #[test]
    fn display_matching() {
        let name = r"\\?\DISPLAY#ABC001#4&5&6#{guid}";
        assert!(same_monitor(name, r"display\abc001\4&5&6_0"));
        assert!(!same_monitor(name, r"DISPLAY\ABC001\4&5&7_0"));
        assert!(!same_monitor("", r"DISPLAY\ABC001\4&5&6_0"));
    }
    #[test]
    fn secondary_screen() {
        let b = [-1920, 0, 0, 1080];
        assert!(full_screen(b, b));
        assert!(!full_screen(b, [0, 0, 1920, 1080]));
        assert!(!full_screen(b, [-1920, 0, 0, 1040]));
    }
    #[test]
    fn week_and_legacy_day() {
        let mut cfg = Settings::default();
        for date in ["2026-12-20", "2026-12-21", "2026-12-27", "2026-12-28"] {
            let d = cfg.days.entry(date.into()).or_default();
            d.track(10, "Code.exe", 3);
            d.track(11, "Firefox.exe", 2);
            d.rounds = 1;
            assert_eq!(d.categories[0][10], 3);
            assert_eq!(d.categories[1][11], 2);
        }
        let (days, apps, rounds) = cfg.week("2026-12-22".parse().unwrap());
        assert_eq!(days, [5, 0, 0, 0, 0, 0, 5]);
        assert_eq!(apps["Code.exe"], 6);
        assert_eq!(rounds, 2);
        let old: Day = serde_json::from_str(r#"{"rounds":4}"#).unwrap();
        assert_eq!(old.categories[0][0], 0);
    }
    #[test]
    fn idle_gap() {
        let mut day = Day::default();
        day.track(12, "editor", 2);
        day.track(12, "editor", 100);
        assert_eq!(day.total(), 2);
        assert_eq!(day.apps["editor"], 2);
    }
}
