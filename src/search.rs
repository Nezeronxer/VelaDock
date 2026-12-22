#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Action {
    Volume(u8),
    Resize(bool),
    Top(bool),
    Page(&'static str),
    Theme(usize),
    Run(&'static str, bool),
    Timer(u64),
    VolumeStep(i8),
    BrightnessStep(i8),
    Mute { mic: bool, mute: bool },
    Brightness(u8),
    Track(bool),
    Display(usize),
    Desktop,
    Notifications,
    Start,
    Shot(usize),
    Widget(&'static str, bool),
    Profile(usize),
    App(usize),
    Toggle(Switch, bool),
    Set(Level, u16),
    Taskbar(usize),
    IconSize(usize),
    Speed(usize),
    Indicator(usize),
    Accent([u8; 3]),
    Clipboard,
    Settings(&'static str),
    Media,
}
use Action::*;

impl Action {
    pub fn confirm_speech(self) -> bool {
        matches!(
            self,
            App(_)
                | Timer(_)
                | Widget(_, false)
                | Shot(_)
                | Mute {
                    mic: true,
                    mute: false
                }
                | Toggle(
                    Switch::Startup
                        | Switch::Hotspot
                        | Switch::Flight
                        | Switch::Wifi
                        | Switch::Bluetooth
                        | Switch::Icons
                        | Switch::Recordings,
                    _
                )
        )
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Switch {
    Zoom,
    AutoHide,
    DesktopBar,
    Locked,
    Full,
    Previews,
    Group,
    Cards,
    Alerts,
    Clock24,
    Names,
    Badges,
    ProfileSwitcher,
    Recordings,
    Startup,
    Awake,
    Icons,
    Night,
    StartButton,
    Clean,
    Wifi,
    Bluetooth,
    Hotspot,
    Quiet,
    Flight,
    Saver,
}

const SWITCHES: &[(&str, &str, Switch)] = &[
    ("names on hover", "названия при наведении", Switch::Names),
    ("app badges", "счётчики приложений", Switch::Badges),
    (
        "profile switcher",
        "кнопку профилей",
        Switch::ProfileSwitcher,
    ),
    ("magnification", "увеличение значков", Switch::Zoom),
    ("auto hide", "автоскрытие", Switch::AutoHide),
    (
        "show on desktop",
        "показ на рабочем столе",
        Switch::DesktopBar,
    ),
    ("dock lock", "блокировку панели", Switch::Locked),
    ("full width", "панель во всю ширину", Switch::Full),
    ("window previews", "миниатюры окон", Switch::Previews),
    ("window grouping", "группировку окон", Switch::Group),
    ("app cards", "подложки приложений", Switch::Cards),
    ("alert sounds", "звуковые сигналы", Switch::Alerts),
    ("24 hour clock", "24 часовой формат", Switch::Clock24),
    ("keep in recordings", "показ в записях", Switch::Recordings),
    ("launch at startup", "автозапуск", Switch::Startup),
    ("keep awake", "режим без сна", Switch::Awake),
    ("desktop icons", "значки рабочего стола", Switch::Icons),
    ("night light", "ночной режим", Switch::Night),
    ("start button", "кнопку пуск", Switch::StartButton),
    ("clean style", "чистый стиль", Switch::Clean),
    ("wi-fi", "вайфай", Switch::Wifi),
    ("bluetooth", "блютуз", Switch::Bluetooth),
    ("mobile hotspot", "точку доступа", Switch::Hotspot),
    ("do not disturb", "режим не беспокоить", Switch::Quiet),
    ("airplane mode", "режим полёта", Switch::Flight),
    ("energy saver", "экономию энергии", Switch::Saver),
];

#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Level {
    Height,
    Zoom,
    Spacing,
    Padding,
    Radius,
    Lift,
    Opacity,
}
const LEVELS: &[(&str, &str, Level, u16, u16)] = &[
    ("dock size", "размер панели", Level::Height, 40, 112),
    ("magnification", "увеличение", Level::Zoom, 0, 200),
    ("spacing", "интервал", Level::Spacing, 0, 24),
    ("padding", "внутренний отступ", Level::Padding, 0, 100),
    ("corner radius", "скругление", Level::Radius, 0, 50),
    ("edge distance", "отступ от края", Level::Lift, 0, 100),
    ("opacity", "непрозрачность", Level::Opacity, 35, 100),
];

pub const PHRASES: &[(&str, &str, Action)] = &[
    ("dock to the top", "панель наверх", Top(true)),
    ("dock to the bottom", "панель вниз", Top(false)),
    ("make the dock bigger", "увеличить панель", Resize(true)),
    ("make the dock smaller", "уменьшить панель", Resize(false)),
    ("light theme", "светлая тема", Theme(3)),
    ("dark theme", "тёмная тема", Theme(2)),
    ("glass theme", "стеклянная тема", Theme(0)),
    ("open notes", "открой заметки", Page("Notes")),
    ("open calendar", "открой календарь", Page("Calendar")),
    ("open tasks", "открой задачи", Page("Todos")),
    ("open widgets", "открой виджеты", Page("widgets")),
    ("dock settings", "настройки панели", Page("settings")),
    ("open timer", "открой таймер", Page("Timer")),
    ("start focus", "начать фокус", Run("Pomodoro", true)),
    ("start pomodoro", "запусти помодоро", Run("Pomodoro", true)),
    ("stop pomodoro", "останови помодоро", Run("Pomodoro", false)),
    (
        "start stopwatch",
        "запусти секундомер",
        Run("Stopwatch", true),
    ),
    (
        "stop stopwatch",
        "останови секундомер",
        Run("Stopwatch", false),
    ),
    ("start timer", "запусти таймер", Run("Timer", true)),
    ("stop timer", "останови таймер", Run("Timer", false)),
    ("open weather", "открой погоду", Page("Weather")),
    ("open search", "открой поиск", Page("Smart Search")),
    ("open downloads", "открой загрузки", Page("Downloads")),
    ("open storage", "открой хранилище", Page("Storage")),
    (
        "open calculator",
        "открой калькулятор",
        Settings("calculator:"),
    ),
    ("open sound mixer", "открой микшер", Page("Audio Output")),
    (
        "open quick toggles",
        "открой переключатели",
        Page("Quick Toggles"),
    ),
    ("midnight theme", "тема полночь", Theme(4)),
    ("ios glass theme", "тема стекло айос", Theme(1)),
    ("dark mode", "тёмный режим", Display(1)),
    ("light mode", "светлый режим", Display(0)),
    ("night mode", "ночной режим", Display(2)),
    ("volume up", "увеличь громкость", VolumeStep(10)),
    ("volume down", "уменьши громкость", VolumeStep(-10)),
    ("brightness up", "увеличь яркость", BrightnessStep(10)),
    ("brightness down", "уменьши яркость", BrightnessStep(-10)),
    (
        "mute",
        "выключи звук",
        Mute {
            mic: false,
            mute: true,
        },
    ),
    (
        "unmute",
        "включи звук",
        Mute {
            mic: false,
            mute: false,
        },
    ),
    (
        "mute microphone",
        "выключи микрофон",
        Mute {
            mic: true,
            mute: true,
        },
    ),
    (
        "unmute microphone",
        "включи микрофон",
        Mute {
            mic: true,
            mute: false,
        },
    ),
    ("next track", "следующий трек", Track(true)),
    ("previous track", "предыдущий трек", Track(false)),
    ("show desktop", "покажи рабочий стол", Desktop),
    ("open notifications", "открой уведомления", Notifications),
    ("open start", "открой пуск", Start),
    ("take a screenshot", "снимок экрана", Shot(0)),
    ("capture window", "снимок окна", Shot(1)),
    ("capture area", "снимок области", Shot(2)),
    ("lock dock", "закрепи панель", Toggle(Switch::Locked, true)),
    (
        "unlock dock",
        "открепи панель",
        Toggle(Switch::Locked, false),
    ),
    ("hide taskbar", "скрой панель задач", Taskbar(2)),
    ("auto hide taskbar", "автоскрытие панели задач", Taskbar(1)),
    ("show taskbar", "покажи панель задач", Taskbar(0)),
    ("small icons", "маленькие значки", IconSize(0)),
    ("medium icons", "средние значки", IconSize(1)),
    ("large icons", "большие значки", IconSize(2)),
    ("slow magnification", "медленное увеличение", Speed(0)),
    ("normal magnification", "обычное увеличение", Speed(1)),
    ("fast magnification", "быстрое увеличение", Speed(2)),
    ("dot indicator", "индикатор точка", Indicator(0)),
    (
        "large dot indicator",
        "индикатор крупная точка",
        Indicator(1),
    ),
    ("line indicator", "индикатор линия", Indicator(2)),
    ("blue accent", "синий акцент", Accent([34, 128, 255])),
    ("green accent", "зелёный акцент", Accent([31, 174, 103])),
    ("red accent", "красный акцент", Accent([236, 69, 68])),
    ("purple accent", "фиолетовый акцент", Accent([135, 87, 247])),
    ("play or pause", "музыка пауза", Media),
    ("clipboard history", "история буфера обмена", Clipboard),
    (
        "windows settings",
        "параметры windows",
        Settings("ms-settings:"),
    ),
    (
        "sound settings",
        "настройки звука",
        Settings("ms-settings:sound"),
    ),
    (
        "display settings",
        "настройки экрана",
        Settings("ms-settings:display"),
    ),
    (
        "network settings",
        "настройки сети",
        Settings("ms-settings:network-status"),
    ),
    (
        "bluetooth settings",
        "настройки блютуз",
        Settings("ms-settings:bluetooth"),
    ),
    (
        "windows update",
        "обновления windows",
        Settings("ms-settings:windowsupdate"),
    ),
];

fn number(s: &str) -> Option<u16> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn timer(raw: &str) -> Option<Action> {
    let phrase = [
        "set a timer for ",
        "set timer ",
        "timer ",
        "таймер на ",
        "таймер ",
    ]
    .iter()
    .find_map(|prefix| raw.strip_prefix(prefix))?;
    let (v, unit) = phrase.split_once(' ').unwrap_or((phrase, ""));
    let multiplier = match unit {
        "сек" | "секунду" | "секунды" | "секунд" | "seconds" | "second" | "sec" => {
            1
        }
        "" | "мин" | "минуту" | "минуты" | "минут" | "minutes" | "minute" | "min" => {
            60
        }
        "час" | "часа" | "часов" | "hour" | "hours" => 3600,
        _ => return None,
    };
    let sec = u64::from(number(v)?) * multiplier;
    (1..=86400).contains(&sec).then_some(Timer(sec))
}

fn matches(name: &str, label: &str) -> bool {
    name == label || name == label.to_lowercase()
}

pub fn named(
    raw: &str,
    programs: &[String],
    profiles: &[crate::layout::Profile],
) -> Option<Action> {
    let norm = raw.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let q = norm.as_str();
    // Require an exact, unambiguous local name. Never run arbitrary recognized text.
    if let Some(name) = q
        .strip_prefix("open ")
        .or_else(|| q.strip_prefix("открой "))
    {
        let mut hits = programs
            .iter()
            .enumerate()
            .filter(|(_, path)| app_name(path).is_some_and(|s| matches(name, s)));
        let index = hits.next()?.0;
        return hits.next().is_none().then_some(App(index));
    }
    if let Some(name) = q
        .strip_prefix("switch profile ")
        .or_else(|| q.strip_prefix("профиль "))
    {
        let mut hits = profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| matches(name, &p.name));
        let index = hits.next()?.0;
        return hits.next().is_none().then_some(Profile(index));
    }
    None
}

fn app_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['\\', '/']).next()?;
    let (name, ext) = name.rsplit_once('.')?;
    (ext.eq_ignore_ascii_case("lnk") && !name.trim().is_empty()).then_some(name)
}

pub fn parse(raw: &str) -> Option<Action> {
    let norm = raw.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let q = norm.as_str();
    if let Some((_, _, a)) = PHRASES.iter().find(|(en, ru, _)| q == *en || q == *ru) {
        return Some(*a);
    }
    for (prefix, on) in [
        ("turn on ", true),
        ("turn off ", false),
        ("enable ", true),
        ("disable ", false),
        ("включи ", true),
        ("выключи ", false),
        ("отключи ", false),
    ] {
        if let Some(label) = q.strip_prefix(prefix) {
            let label = match label {
                "wifi" | "wi fi" | "вай фай" => "wi-fi",
                "auto-hide" => "auto hide",
                "режим полета" => "режим полёта",
                _ => label,
            };
            let (_, _, id) = SWITCHES
                .iter()
                .find(|(en, ru, _)| *en == label || *ru == label)?;
            return Some(Toggle(*id, on));
        }
    }
    for (prefix, add) in [
        ("add widget ", true),
        ("remove widget ", false),
        ("добавь виджет ", true),
        ("убери виджет ", false),
        ("удали виджет ", false),
    ] {
        if let Some(name) = q.strip_prefix(prefix) {
            let mut hits = crate::GROUPS
                .iter()
                .flat_map(|(_, ids)| ids.iter().copied())
                .filter(|id| matches(name, id) || matches(name, crate::catalog::title(id)));
            let id = hits.next()?;
            return hits.all(|other| other == id).then_some(Widget(id, add));
        }
    }
    match q {
        "dock top" | "панель вверх" => Some(Top(true)),
        "dock bottom" | "панель внизу" => Some(Top(false)),
        "темная тема" => Some(Theme(2)),
        "темный режим" => Some(Display(1)),
        "clipboard" | "буфер обмена" => Some(Clipboard),
        "календарь" | "calendar" => Some(Page("Calendar")),
        "задачи" | "todos" => Some(Page("Todos")),
        "заметки" | "notes" => Some(Page("Notes")),
        "settings" | "настройки" => Some(Page("settings")),
        "sound to half" | "громкость наполовину" => Some(Volume(50)),
        _ => {
            if let Some(action) = timer(q) {
                return Some(action);
            }
            let q = q
                .strip_prefix("set ")
                .or_else(|| q.strip_prefix("установи "))
                .unwrap_or(q);
            let (kind, n) = q
                .strip_suffix('%')
                .unwrap_or(q)
                .trim_end()
                .rsplit_once(' ')?;
            let n = number(n)?;
            let kind = kind
                .trim_end()
                .strip_suffix(" to")
                .unwrap_or(kind.trim_end());
            match kind {
                "volume" | "громкость" if n <= 100 => Some(Volume(n as u8)),
                "brightness" | "яркость" if n <= 100 => Some(Brightness(n as u8)),
                _ => LEVELS
                    .iter()
                    .find(|(en, ru, _, lo, hi)| {
                        (*en == kind || *ru == kind) && (*lo..=*hi).contains(&n)
                    })
                    .map(|(_, _, key, _, _)| Set(*key, n)),
            }
        }
    }
}

pub fn grammar(
    russian: bool,
    programs: &[String],
    profiles: &[crate::layout::Profile],
) -> Vec<String> {
    let mut words = PHRASES
        .iter()
        .map(|(en, ru, _)| {
            if russian {
                ru.to_string()
            } else {
                en.to_string()
            }
        })
        .collect::<Vec<_>>();
    for (en, ru, _) in SWITCHES {
        let (verbs, label) = if russian {
            (["включи", "выключи"], ru)
        } else {
            (["turn on", "turn off"], en)
        };
        words.extend(verbs.map(|verb| format!("{verb} {label}")));
    }
    for (en, ru, _, min, max) in LEVELS {
        let label = if russian { ru } else { en };
        words.extend(
            (*min..=*max)
                .filter(|n| n % 5 == 0 || n == min || n == max)
                .map(|n| format!("{label} {n}")),
        );
    }
    for n in (0..=100).step_by(5) {
        for name in if russian {
            ["громкость", "яркость"]
        } else {
            ["volume", "brightness"]
        } {
            words.push(format!("{name} {n}"));
        }
    }
    for n in [1, 2, 3, 4, 5, 10, 15, 20, 25, 30, 40, 45, 50, 60, 90, 120] {
        words.push(if russian {
            format!("таймер на {n}")
        } else {
            format!("timer {n}")
        });
    }
    let spoken = |s: &str| {
        (1..=50).contains(&s.chars().count())
            && s.chars().all(|c| c.is_alphanumeric() || " -.".contains(c))
    };
    for (_, ids) in crate::GROUPS {
        for id in *ids {
            let (verbs, label) = if russian {
                (["добавь виджет", "убери виджет"], crate::catalog::title(id))
            } else {
                (["add widget", "remove widget"], *id)
            };
            if spoken(label) {
                words.extend(verbs.map(|verb| format!("{verb} {label}")));
            }
        }
    }
    for p in profiles.iter().filter(|p| spoken(&p.name)) {
        words.push(format!(
            "{} {}",
            if russian {
                "профиль"
            } else {
                "switch profile"
            },
            p.name
        ));
    }
    for name in programs
        .iter()
        .filter_map(|p| app_name(p))
        .filter(|s| spoken(s))
        .take(250)
    {
        words.push(format!(
            "{} {name}",
            if russian { "открой" } else { "open" }
        ));
    }
    words.sort_unstable();
    words.dedup();
    words
}

// Small arithmetic grammar for the local search field. No evaluation via the OS.
pub fn calculate(input: &str) -> Option<f64> {
    fn expr(q: &mut &str, min: u8, depth: u8) -> Option<f64> {
        if depth > 20 {
            return None;
        }
        *q = q.trim_start();
        let neg = q.starts_with('-');
        if neg || q.starts_with('+') {
            *q = q[1..].trim_start();
        }
        let mut x = if let Some(rest) = q.strip_prefix('(') {
            *q = rest;
            let n = expr(q, 0, depth + 1)?;
            *q = q.trim_start().strip_prefix(')')?;
            n
        } else {
            let end = q
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'.')
                .count();
            let n = q[..end].parse::<f64>().ok()?;
            *q = &q[end..];
            n
        };
        if neg {
            x = -x;
        }
        loop {
            *q = q.trim_start();
            let (rank, op) = match q.as_bytes().first().copied() {
                Some(c @ (b'+' | b'-')) => (1, c),
                Some(c @ (b'*' | b'/')) => (2, c),
                _ => break,
            };
            if rank < min {
                break;
            }
            *q = &q[1..];
            let y = expr(q, rank + 1, depth + 1)?;
            x = match op {
                b'+' => x + y,
                b'-' => x - y,
                b'*' => x * y,
                _ => x / y,
            };
        }
        x.is_finite().then_some(x)
    }
    if input.len() > 160 || !input.contains(['+', '-', '*', '/', '×', '÷']) {
        return None;
    }
    let s = input.replace(',', ".").replace('×', "*").replace('÷', "/");
    let mut q = s.as_str();
    let n = expr(&mut q, 0, 0)?;
    q.is_empty().then_some(n)
}

#[test]
fn exact_commands() {
    for (en, ru, act) in PHRASES {
        assert_eq!(parse(en), Some(*act));
        assert_eq!(parse(ru), Some(*act));
    }
    assert_eq!(parse(" Volume 30% "), Some(Volume(30)));
    assert_eq!(parse("Громкость 0"), Some(Volume(0)));
    for q in [
        "volume 101",
        "volume -2",
        "volume 30 & x",
        "delete file",
        "open cmd",
    ] {
        assert_eq!(parse(q), None);
    }
}
#[test]
fn spoken_and_written_commands_share_limits_and_names() {
    let apps = [
        r"C:\Test\Notepad.lnk".to_string(),
        r"C:\Test\file.exe".to_string(),
    ];
    let profiles = [crate::layout::Profile {
        name: "Work".into(),
        ..Default::default()
    }];
    for ru in [false, true] {
        for phrase in grammar(ru, &apps, &profiles) {
            assert!(
                parse(&phrase)
                    .or_else(|| named(&phrase, &apps, &profiles))
                    .is_some(),
                "{phrase}"
            );
        }
    }
    assert_eq!(parse("таймер на 20 секунд"), Some(Timer(20)));
    assert_eq!(parse("set a timer for 3 minutes"), Some(Timer(180)));
    assert_eq!(
        parse("включи Bluetooth"),
        Some(Toggle(Switch::Bluetooth, true))
    );
    assert_eq!(parse("turn off wifi"), Some(Toggle(Switch::Wifi, false)));
    assert_eq!(parse("set brightness to 48%"), Some(Brightness(48)));
    assert_eq!(parse("corner radius 27"), Some(Set(Level::Radius, 27)));
    assert_eq!(parse("добавь виджет Таймер"), Some(Widget("Timer", true)));
    assert_eq!(named("open Notepad", &apps, &profiles), Some(App(0)));
    assert_eq!(named("профиль work", &apps, &profiles), Some(Profile(0)));
    assert_eq!(
        named(
            "open Notepad",
            &[apps[0].clone(), apps[0].clone()],
            &profiles
        ),
        None
    );
    for input in [
        "turn on",
        "timer 0",
        "таймер на 25 часов",
        "volume +4",
        "brightness 101",
        "spacing 25",
        "opacity 1",
        "add widget test",
        "volume 8%%",
        "sudo",
        "open file",
        "open Notepad & cmd",
        "open c:\\Test\\file.exe",
    ] {
        assert_eq!(
            parse(input).or_else(|| named(input, &apps, &profiles)),
            None,
            "{input}"
        );
    }
}
#[test]
fn arithmetic() {
    assert_eq!(calculate("2+3×(10-5) ÷ 2"), Some(9.5));
    assert_eq!(calculate("5 - 4 - 3"), Some(-2.));
    assert_eq!(calculate(" -2,5 * (-2)"), Some(5.));
    for bad in ["2/0", "3 +", "1-2junk", "(1+2", "2+3)", "3..2+0", "4-++2"] {
        assert!(calculate(bad).is_none());
    }
}
