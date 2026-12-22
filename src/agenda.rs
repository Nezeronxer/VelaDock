use crate::i18n::tr;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use serde_json::Value;
use std::collections::BTreeMap;
pub type Events = BTreeMap<String, String>;

pub fn add(events: &mut Events, date: NaiveDate, time: Option<NaiveTime>, title: &str) {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return;
    }
    let cell = events.entry(date.to_string()).or_default();
    let line = if let Some(t) = time {
        format!("{} {title}", t.format("%H:%M"))
    } else {
        title
    };
    if !cell.lines().any(|s| s == line) {
        if !cell.is_empty() {
            cell.push('\n');
        }
        cell.push_str(&line)
    }
}
pub fn remove(events: &mut Events, date: NaiveDate, row: usize) {
    let key = date.to_string();
    if let Some(value) = events.get_mut(&key) {
        let mut lines: Vec<_> = value.lines().collect();
        if row < lines.len() {
            lines.remove(row);
            *value = lines.join("\n");
            if value.trim().is_empty() {
                events.remove(&key);
            }
        }
    }
}

pub fn grid(selected: NaiveDate) -> [NaiveDate; 42] {
    use chrono::Datelike;
    let first = selected.with_day(1).unwrap();
    let offset = first.weekday().num_days_from_monday();
    std::array::from_fn(|i| first + chrono::Duration::days(i as i64 - i64::from(offset)))
}

pub fn period_hour(hour: u32, pm: bool) -> u32 {
    hour % 12 + 12 * u32::from(pm)
}

fn split(line: &str) -> (Option<NaiveTime>, &str) {
    line.split_once(' ')
        .and_then(|(t, title)| {
            Some((
                Some(NaiveTime::parse_from_str(t, "%H:%M").ok()?),
                title.trim_start(),
            ))
        })
        .unwrap_or((None, line))
}

pub fn day<'a>(
    local: Option<&'a String>,
    external: Option<&'a String>,
) -> Vec<(Option<NaiveTime>, &'a str, Option<usize>)> {
    let mut events = Vec::new();
    for (source, rows) in [local, external].into_iter().enumerate() {
        for (i, line) in rows
            .into_iter()
            .flat_map(|v| v.lines())
            .map(str::trim)
            .enumerate()
        {
            if !line.is_empty() {
                let (time, title) = split(line);
                events.push((time, title, (source == 0).then_some(i)));
            }
        }
    }
    events.sort_by_key(|v| v.0);
    events
}

pub fn next<'a>(
    local: &'a Events,
    external: Option<&'a Events>,
    now: NaiveDateTime,
) -> Option<(String, &'a str)> {
    let now = now.with_second(0)?.with_nanosecond(0)?;
    let mut first = None;
    for list in [Some(local), external].into_iter().flatten() {
        for (day, items) in list.range(now.date().to_string()..) {
            let Ok(day) = day.parse::<NaiveDate>() else {
                continue;
            };
            if first.is_some_and(|(t, _, _): (NaiveDateTime, _, _)| day > t.date()) {
                break;
            }
            for item in items.lines().map(str::trim).filter(|s| !s.is_empty()) {
                let (time, label) = split(item);
                let when = day.and_time(time.unwrap_or(NaiveTime::from_hms_opt(23, 59, 0)?));
                if when >= now && first.is_none_or(|(old, _, _)| when < old) {
                    first = Some((when, time.is_some(), label));
                }
            }
        }
    }
    let (when, timed, name) = first?;
    let diff = (when - now).num_minutes();
    let label = if !timed && when.date() == now.date() {
        tr("Сегодня").into()
    } else if !timed {
        when.format("%d.%m").to_string()
    } else if diff == 0 {
        tr("Сейчас").into()
    } else if diff < 60 {
        crate::local_format!("Через {diff} мин", "In {diff} min")
    } else if when.date() == now.date() {
        crate::local_format!(
            "{}   •   {} ч {} м",
            "{}   •   {} h {} m",
            when.format("%H:%M"),
            diff / 60,
            diff % 60
        )
    } else {
        when.format("%d.%m   %H:%M").to_string()
    };
    Some((label, name))
}

fn local_time(raw: &str, tz: &str) -> Option<NaiveDateTime> {
    if let Ok(t) = DateTime::parse_from_rfc3339(raw) {
        return Some(t.with_timezone(&Local).naive_local());
    }
    let stamp = raw.trim_end_matches('Z');
    let time = NaiveDateTime::parse_from_str(stamp, "%Y%m%dT%H%M%S")
        .or_else(|_| NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%S%.f"))
        .ok()?;
    if raw.ends_with('Z') || tz == "UTC" {
        return Some(
            Utc.from_utc_datetime(&time)
                .with_timezone(&Local)
                .naive_local(),
        );
    }
    if tz.is_empty() {
        return Some(time);
    }
    Some(
        tz.parse::<chrono_tz::Tz>()
            .ok()?
            .from_local_datetime(&time)
            .single()?
            .with_timezone(&Local)
            .naive_local(),
    )
}

pub fn api(events: &mut Events, google: bool, doc: &Value) -> Result<usize, String> {
    let items = doc[if google { "items" } else { "value" }]
        .as_array()
        .ok_or(tr("Нет списка событий"))?;
    let mut skipped = 0;
    for v in items {
        if v["status"] == "cancelled" || v["isCancelled"] == true {
            continue;
        }
        let title = v[if google { "summary" } else { "subject" }]
            .as_str()
            .unwrap_or(tr("Занято"));
        let start = &v["start"];
        let raw = start["dateTime"].as_str().unwrap_or("");
        if let Some(d) = start["date"]
            .as_str()
            .or_else(|| {
                if v["isAllDay"] == true {
                    raw.get(..10)
                } else {
                    None
                }
            })
            .and_then(|s| s.parse().ok())
        {
            add(events, d, None, title);
        } else if let Some(t) = local_time(raw, start["timeZone"].as_str().unwrap_or("")) {
            add(events, t.date(), Some(t.time()), title);
        } else {
            skipped += 1;
        }
    }
    Ok(skipped)
}

pub fn icloud_link(link: &str) -> Option<(&str, &str)> {
    let raw = link
        .strip_prefix("webcal://")
        .or_else(|| link.strip_prefix("https://"))?;
    let (host, rest) = raw.split_once('/')?;
    let shard = host.strip_prefix('p')?.strip_suffix("-caldav.icloud.com")?;
    let (version, token) = rest.strip_prefix("published/")?.split_once('/')?;
    let digits = |s: &str| (1..=4).contains(&s.len()) && s.bytes().all(|n| n.is_ascii_digit());
    (digits(shard)
        && digits(version)
        && (12..=2000).contains(&token.len())
        && token
            .bytes()
            .all(|n| n.is_ascii_alphanumeric() || matches!(n, b'-' | b'_' | b'=')))
    .then_some((host, &raw[host.len()..]))
}

type Start = (NaiveDate, Option<NaiveTime>);

fn ical_time(line: &str) -> Option<Start> {
    let (key, value) = line.split_once(':')?;
    let tz = key
        .split(';')
        .find_map(|s| s.strip_prefix("TZID="))
        .unwrap_or("")
        .trim_matches('"');
    if value.len() == 8 {
        NaiveDate::parse_from_str(value, "%Y%m%d")
            .ok()
            .map(|d| (d, None))
    } else {
        local_time(value, tz).map(|t| (t.date(), Some(t.time())))
    }
}

#[derive(Default)]
struct Entry<'a> {
    id: &'a str,
    title: &'a str,
    start: &'a str,
    repeat: Vec<&'a str>,
    original: Option<Start>,
    cancelled: bool,
}

fn expand(event: &Entry<'_>, today: NaiveDate, all_day: bool) -> Option<Vec<Start>> {
    use rrule::{RRuleSet, Tz};
    // Bound recurrence work, including calendars imported from a shared URL.
    if event.start.len() > 256 || event.repeat.len() > 128 {
        return None;
    }
    let mut spec = event.start.to_owned();
    let mut rule = false;
    for line in &event.repeat {
        if line.len() > 2048 {
            return None;
        }
        if let Some(value) = line.strip_prefix("RRULE:") {
            if rule
                || !value.split(';').any(|v| {
                    matches!(
                        v,
                        "FREQ=DAILY" | "FREQ=WEEKLY" | "FREQ=MONTHLY" | "FREQ=YEARLY"
                    )
                })
                || value.split(';').any(|s| {
                    s.strip_prefix("INTERVAL=")
                        .is_some_and(|n| !n.parse::<u16>().is_ok_and(|i| (1..=366).contains(&i)))
                        || (s.starts_with("BYHOUR=")
                            || s.starts_with("BYMINUTE=")
                            || s.starts_with("BYSECOND="))
                            && s.contains(',')
                })
            {
                return None;
            }
            rule = true;
        }
        spec.push('\n');
        spec.push_str(line);
    }
    if !rule {
        spec.push_str("\nRRULE:FREQ=DAILY;COUNT=1");
    }
    let midnight = |d: NaiveDate| {
        Tz::LOCAL
            .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
            .earliest()
    };
    let set = spec.replace('"', "").parse::<RRuleSet>().ok()?;
    let result = set
        .after(midnight(today - chrono::Duration::days(31))?)
        .before(midnight(today + chrono::Duration::days(367))?)
        .all(512);
    if result.limited {
        return None;
    }
    Some(
        result
            .dates
            .into_iter()
            .map(|v| {
                let d = v.with_timezone(&Local);
                (d.date_naive(), (!all_day).then_some(d.time()))
            })
            .collect(),
    )
}

pub fn ics(events: &mut Events, text: &str) -> Result<usize, String> {
    ics_at(events, text, Local::now().date_naive())
}

fn ics_at(events: &mut Events, text: &str, today: NaiveDate) -> Result<usize, String> {
    if !text.contains("BEGIN:VCALENDAR") || !text.contains("END:VCALENDAR") {
        return Err(tr("Не календарь iCalendar").into());
    }
    let expanded = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut entries = Vec::new();
    let mut overrides = std::collections::BTreeSet::new();
    let mut active: Option<Entry<'_>> = None;
    let mut inside_alarm = false;
    for line in expanded.lines() {
        if line == "BEGIN:VEVENT" {
            active = Some(Entry::default());
            inside_alarm = false;
        }
        let Some(event) = active.as_mut() else {
            continue;
        };
        if line == "END:VEVENT" {
            if entries.len() >= 8192 {
                return Err(tr("В календаре больше 8192 событий").into());
            }
            if !event.id.is_empty()
                && let Some(t) = event.original
            {
                overrides.insert((event.id, t));
            }
            entries.push(active.take().unwrap());
            continue;
        }
        if line == "BEGIN:VALARM" {
            inside_alarm = true;
        }
        if line == "END:VALARM" {
            inside_alarm = false;
        }
        if inside_alarm {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.split(';').next().unwrap_or("") {
            "UID" => event.id = value,
            "STATUS" => event.cancelled = value == "CANCELLED",
            "DTSTART" => event.start = line,
            "SUMMARY" => event.title = value,
            "RECURRENCE-ID" => event.original = ical_time(line),
            "RRULE" | "RDATE" | "EXDATE" => event.repeat.push(line),
            _ => {}
        }
    }
    let mut skipped = usize::from(active.is_some());
    let mut remaining = 8192usize;
    let mut series = 0;
    let mut counts = BTreeMap::new();
    for event in entries.into_iter().filter(|e| !e.cancelled) {
        let Some(start) = ical_time(event.start) else {
            skipped += 1;
            continue;
        };
        let mut dates = if event.repeat.is_empty() {
            vec![start]
        } else {
            series += 1;
            if series > 512 {
                skipped += 1;
                continue;
            }
            let Some(v) = expand(&event, today, start.1.is_none()) else {
                skipped += 1;
                continue;
            };
            v
        };
        if event.original.is_none() && !event.id.is_empty() {
            dates.retain(|t| !overrides.contains(&(event.id, *t)));
        }
        let title = if event.title.is_empty() {
            tr("Занято").into()
        } else {
            event
                .title
                .chars()
                .take(512)
                .collect::<String>()
                .replace("\\,", ",")
                .replace("\\;", ";")
                .replace("\\n", " ")
        };
        for (date, time) in dates {
            let n = counts.entry(date).or_insert(0);
            if *n >= 128 || remaining == 0 {
                skipped += 1;
                break;
            }
            *n += 1;
            remaining -= 1;
            add(events, date, time, &title);
        }
    }
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn six_weeks_and_removing_one_event() {
        let day = "2026-10-01".parse().unwrap();
        let weeks = grid(day);
        assert_eq!(weeks[0].to_string(), "2026-09-28");
        assert_eq!(weeks[41].to_string(), "2026-11-08");
        let mut events = Events::new();
        add(&mut events, day, None, "Встреча");
        add(&mut events, day, None, "Обед");
        remove(&mut events, day, 0);
        assert_eq!(events[&day.to_string()], "Обед");
        remove(&mut events, day, 0);
        assert!(events.is_empty());
        assert_eq!(period_hour(12, false), 0);
        assert_eq!(period_hour(12, true), 12);
        assert_eq!(period_hour(3, true), 15);
    }
    #[test]
    fn daily_list_keeps_local_row_numbers_after_sorting() {
        let local = " 21:44 Встреча\n\nСобытие\n14:30  Обед".into();
        let remote = "11:30 Планёрка".into();
        let entries = day(Some(&local), Some(&remote));
        assert_eq!(
            entries
                .iter()
                .map(|&(_, title, i)| (title, i))
                .collect::<Vec<_>>(),
            [
                ("Событие", Some(2)),
                ("Планёрка", None),
                ("Обед", Some(3)),
                ("Встреча", Some(0))
            ]
        );
    }
    #[test]
    fn upcoming() {
        let now = NaiveDate::from_ymd_opt(2026, 2, 3)
            .unwrap()
            .and_hms_opt(10, 4, 33)
            .unwrap();
        let mut a = Events::new();
        a.insert(
            "2026-02-03".into(),
            "12:00 Потом\n10:00 Было\nВесь день".into(),
        );
        let mut b = Events::new();
        b.insert("2026-02-03".into(), "10:11 Звонок".into());
        assert_eq!(
            next(&a, Some(&b), now),
            Some(("Через 7 мин".into(), "Звонок"))
        );
        assert!(next(&a, None, now + chrono::Duration::days(1)).is_none());
    }
    #[test]
    fn subscriptions_require_an_apple_published_calendar() {
        let host = "p42-caldav.icloud.com";
        let path = "/published/2/Private_fake-12345";
        for scheme in ["webcal", "https"] {
            assert_eq!(
                icloud_link(&format!("{scheme}://{host}{path}")),
                Some((host, path))
            );
        }
        for wrong in [
            "http://p42-caldav.icloud.com",
            "https://p42-caldav.icloud.com.attacker.test",
            "https://someone@p42-caldav.icloud.com",
            "https://localhost",
            "https://p12-caldav.icloud.com:8443",
        ] {
            assert_eq!(icloud_link(&format!("{wrong}{path}")), None);
        }
        for bad in ["?redirect=x", "/..", "#bad", "\r\n"] {
            assert!(icloud_link(&format!("https://{host}{path}{bad}")).is_none());
        }
    }
    #[test]
    fn recurring_appointments_handle_exceptions_and_moves() {
        let data = "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:series
DTSTART:20261102T103000
RRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=6
EXDATE:20261104T103000
SUMMARY:Прогулка
BEGIN:VALARM
SUMMARY:Напоминание
END:VALARM
END:VEVENT
BEGIN:VEVENT
UID:series
RECURRENCE-ID:20261109T103000
DTSTART:20261110T144500
SUMMARY:Перенос
END:VEVENT
BEGIN:VEVENT
UID:series
RECURRENCE-ID:20261111T103000
STATUS:CANCELLED
END:VEVENT
BEGIN:VEVENT
DTSTART;VALUE=DATE:20251020
RRULE:FREQ=MONTHLY;INTERVAL=2;UNTIL=20261231
SUMMARY:Отчёт
END:VEVENT
BEGIN:VEVENT
DTSTART:20261103T000000
RRULE:FREQ=SECONDLY
END:VEVENT
END:VCALENDAR";
        let mut events = Events::new();
        assert_eq!(
            ics_at(&mut events, data, "2026-11-01".parse().unwrap()),
            Ok(1)
        );
        assert_eq!(events["2026-11-10"], "14:45 Перенос");
        assert_eq!(events["2026-11-16"], "10:30 Прогулка");
        for day in ["2026-11-04", "2026-11-09", "2026-11-11"] {
            assert!(!events.contains_key(day));
        }
        assert_eq!(events["2026-12-20"], "Отчёт");
        assert_eq!(events.len(), 6);
    }
    #[test]
    fn calendars() {
        let mut events = Events::new();
        let doc = json!({"items":[{"start":{"date":"2026-06-01"},"summary":"Test"},{"status":"cancelled"}]});
        assert_eq!(api(&mut events, true, &doc), Ok(0));
        let doc = json!({"value":[{"start":{"dateTime":"2026-06-02T09:00:00.0000000","timeZone":"UTC"},"subject":"Skype"}]});
        assert_eq!(api(&mut events, false, &doc), Ok(0));
        let raw = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260604\r\nSUMMARY:Local\\, thing\r\n s\r\nEND:VEVENT\r\nEND:VCALENDAR";
        assert_eq!(ics(&mut events, raw), Ok(0));
        assert_eq!(events["2026-06-04"], "Local, things");
        assert_eq!(events.len(), 3);
        assert_eq!(
            local_time("20260701T090000", "Europe/Berlin"),
            local_time("20260701T070000Z", "")
        );
        assert!(local_time("20260329T023000", "Europe/Berlin").is_none());
    }
}
