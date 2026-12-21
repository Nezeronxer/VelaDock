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
                let time = item.split_once(' ').and_then(|(t, text)| {
                    Some((NaiveTime::parse_from_str(t, "%H:%M").ok()?, text))
                });
                let (at, label) = time.unwrap_or((NaiveTime::from_hms_opt(23, 59, 0)?, item));
                let when = day.and_time(at);
                if when >= now && first.is_none_or(|(old, _, _)| when < old) {
                    first = Some((when, time.is_some(), label));
                }
            }
        }
    }
    let (when, timed, name) = first?;
    let diff = (when - now).num_minutes();
    let label = if !timed && when.date() == now.date() {
        "Сегодня".into()
    } else if !timed {
        when.format("%d.%m").to_string()
    } else if diff == 0 {
        "Сейчас".into()
    } else if diff < 60 {
        format!("Через {diff} мин")
    } else if when.date() == now.date() {
        format!(
            "{}   •   {} ч {} м",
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
        .ok_or("Нет списка событий")?;
    let mut skipped = 0;
    for v in items {
        if v["status"] == "cancelled" || v["isCancelled"] == true {
            continue;
        }
        let title = v[if google { "summary" } else { "subject" }]
            .as_str()
            .unwrap_or("Занято");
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

pub fn ics(events: &mut Events, text: &str) -> Result<usize, String> {
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("Не календарь iCalendar".into());
    }
    let mut date = None;
    let mut title = String::new();
    let mut skipped = 0;
    let mut active = false;
    let mut cancelled = false;
    let expanded = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    for line in expanded.lines() {
        if line == "BEGIN:VEVENT" {
            active = true;
            date = None;
            title.clear();
            cancelled = false;
            continue;
        }
        if !active {
            continue;
        }
        if line == "END:VEVENT" {
            active = false;
            if !cancelled {
                if let Some((d, t)) = date {
                    add(
                        events,
                        d,
                        t,
                        if title.is_empty() {
                            "Занято"
                        } else {
                            &title
                        },
                    );
                } else {
                    skipped += 1
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.split(';').next().unwrap_or("") {
            "STATUS" => cancelled = value == "CANCELLED",
            "DTSTART" => {
                let tz = key
                    .split(';')
                    .find_map(|s| s.strip_prefix("TZID="))
                    .unwrap_or("")
                    .trim_matches('"');
                date = if value.len() == 8 {
                    NaiveDate::parse_from_str(value, "%Y%m%d")
                        .ok()
                        .map(|d| (d, None))
                } else {
                    local_time(value, tz).map(|t| (t.date(), Some(t.time())))
                };
            }
            "SUMMARY" => {
                title = value
                    .replace("\\,", ",")
                    .replace("\\;", ";")
                    .replace("\\n", " ")
            }
            _ => {}
        }
    }
    Ok(skipped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
