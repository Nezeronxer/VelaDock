#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Action {
    Volume(u8),
    Resize(bool),
    Top(bool),
    Page(&'static str),
    Theme(usize),
    Focus,
    Clipboard,
    Settings(&'static str),
    Media,
}
use Action::*;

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
    ("start focus", "начать фокус", Focus),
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

pub fn parse(raw: &str) -> Option<Action> {
    let normalized = raw.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    let q = normalized.as_str();
    if let Some((_, _, a)) = PHRASES.iter().find(|(en, ru, _)| q == *en || q == *ru) {
        return Some(*a);
    }
    match q {
        "dock top" | "панель вверх" => Some(Top(true)),
        "dock bottom" | "панель внизу" => Some(Top(false)),
        "темная тема" => Some(Theme(2)),
        "clipboard" | "буфер обмена" => Some(Clipboard),
        "календарь" | "calendar" => Some(Page("Calendar")),
        "задачи" | "todos" => Some(Page("Todos")),
        "заметки" | "notes" => Some(Page("Notes")),
        "settings" | "настройки" => Some(Page("settings")),
        _ => {
            let n = q
                .strip_prefix("volume ")
                .or_else(|| q.strip_prefix("громкость "))?
                .trim_end_matches('%')
                .trim()
                .parse::<u8>()
                .ok()?;
            (n <= 100).then_some(Volume(n))
        }
    }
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
fn arithmetic() {
    assert_eq!(calculate("2+3×(10-5) ÷ 2"), Some(9.5));
    assert_eq!(calculate("5 - 4 - 3"), Some(-2.));
    assert_eq!(calculate(" -2,5 * (-2)"), Some(5.));
    for bad in ["2/0", "3 +", "1-2junk", "(1+2", "2+3)", "3..2+0", "4-++2"] {
        assert!(calculate(bad).is_none());
    }
}
