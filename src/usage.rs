//! Adapters for selected, local usage reports. Never include chat content in a card.
use crate::feeds::{Card, number};
use crate::i18n::tr;
use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};

pub const SOURCES: [&str; 9] = [
    "ChatGPT Usage",
    "Claude Usage",
    "Claude Plan Usage",
    "Gemini Usage",
    "Grok Usage",
    "GLM Usage",
    "OpenCode Usage",
    "OpenCode Plan Usage",
    "Cursor Usage",
];
const EMPTY: &str = "Нет данных об использовании";
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug)]
pub struct Meter {
    pub label: String,
    pub value: String,
    pub percent: Option<f32>,
    pub at: Option<DateTime<Utc>>,
}
impl Meter {
    pub fn remaining(&self, now: DateTime<Utc>) -> String {
        let Some(end) = self.at else {
            return String::new();
        };
        let secs = (end - now).num_seconds();
        if secs <= 0 {
            return tr("истёк").into();
        }
        let minutes = (secs + 59) / 60;
        if minutes >= 1440 {
            crate::local_format!("{}д {}ч", "{}d {}h", minutes / 1440, minutes % 1440 / 60)
        } else if minutes >= 60 {
            crate::local_format!("{}ч {:02}м", "{}h {:02}m", minutes / 60, minutes % 60)
        } else {
            crate::local_format!("{minutes}м", "{minutes}m")
        }
    }
}
pub fn combined(card: &mut Card, name: &str, result: Card) {
    let mut item = result.meters.into_iter().next().unwrap_or_else(|| Meter {
        label: String::new(),
        value: result.value.clone(),
        percent: None,
        at: None,
    });
    item.label = name.into();
    let text = format!("{name}   {}", result.value);
    if card.meters.is_empty() {
        card.title = text.clone();
    } else {
        card.value = text.clone();
    }
    card.meters.push(item);
    card.rows.push(text);
    card.rows.extend(result.rows);
}
fn reset(v: &Value) -> Option<DateTime<Utc>> {
    let t = if let Some(n) = v.as_i64() {
        DateTime::from_timestamp(if n > 10_000_000_000 { n / 1000 } else { n }, 0)?
    } else {
        DateTime::parse_from_rfc3339(v.as_str()?).ok()?.to_utc()
    };
    Some(t)
}
fn meter(c: &mut Card, label: &str, percent: f64, at: &Value) {
    if !percent.is_finite() || percent < 0.0 {
        return;
    }
    let pct = format!("{percent:.0}%");
    let at = reset(at);
    c.meters.push(Meter {
        label: label.into(),
        value: pct.clone(),
        percent: Some(percent.clamp(0., 100.) as f32),
        at,
    });
    let suffix = at
        .map(|t| {
            crate::local_format!(
                " • сброс {}",
                " • resets {}",
                t.with_timezone(&Local).format("%d.%m %H:%M")
            )
        })
        .unwrap_or_default();
    c.rows.push(format!("{label}   {pct}{suffix}"));
    if c.value.is_empty() {
        c.value = pct;
    } else if c.rows.len() == 2 {
        c.value.push_str(&format!(" / {pct}"));
    }
}

pub const CLAUDE_REPORT: &str = "claude-usage.json";

// Only numeric counters may leave stdin. A status line may also contain private paths and names.
pub fn claude_status(input: impl Read, dir: &std::path::Path) -> std::io::Result<String> {
    use std::{
        fs,
        io::{self, Write},
    };
    let mut data = Vec::new();
    input.take(65537).read_to_end(&mut data)?;
    if data.len() > 65536 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let raw: Value = serde_json::from_slice(&data)?;
    let mut report = serde_json::json!({});
    let mut line = String::from("Claude");
    for (key, label) in [("five_hour", "5h"), ("seven_day", "7d")] {
        let window = &raw["rate_limits"][key];
        if let Some(p) = window["used_percentage"]
            .as_f64()
            .filter(|p| (0.0..=100.).contains(p))
        {
            report["rate_limits"][key]["used_percentage"] = window["used_percentage"].clone();
            if let Some(t) = window["resets_at"]
                .as_i64()
                .filter(|&t| t > 0 && DateTime::from_timestamp(t, 0).is_some())
            {
                report["rate_limits"][key]["resets_at"] = t.into();
            }
            line.push_str(&format!("  {label} {p:.0}%"));
        }
    }
    if report.get("rate_limits").is_none() {
        return Ok(line);
    }
    for key in ["total_input_tokens", "total_output_tokens"] {
        if let Some(n) = raw["context_window"][key].as_u64() {
            report["context_window"][key] = n.into();
        }
    }
    report["updated_at"] = Utc::now().timestamp().into();
    fs::create_dir_all(dir)?;
    let path = dir.join(CLAUDE_REPORT);
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let write = file.write_all(&serde_json::to_vec(&report)?);
    drop(file);
    if let Err(e) = write.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    Ok(line)
}

pub fn parse(id: &str, v: &Value) -> Result<Card> {
    let mut c = Card::new(id, "");
    match id {
        "ChatGPT Usage" => {
            let v = v.get("result").or_else(|| v.get("payload")).unwrap_or(v);
            let limits = v
                .get("rate_limits")
                .or_else(|| v.get("rateLimits"))
                .unwrap_or(v);
            for (name, label) in [("primary", tr("Основной")), ("secondary", tr("Недельный"))]
            {
                let w = &limits[name];
                if let Some(p) = number(&w["used_percent"]).or_else(|| number(&w["usedPercent"])) {
                    meter(
                        &mut c,
                        label,
                        p,
                        w.get("resets_at").unwrap_or(&w["resetsAt"]),
                    );
                }
            }
            if let Some(p) = number(&limits["individualLimit"]["remainingPercent"]) {
                meter(
                    &mut c,
                    tr("Месяц"),
                    100. - p,
                    &limits["individualLimit"]["resetsAt"],
                );
            }
        }
        "Claude Usage" | "Claude Plan Usage" => {
            let limits = v.get("rate_limits").unwrap_or(v);
            for (name, label) in [("five_hour", tr("5 часов")), ("seven_day", tr("7 дней"))]
            {
                let w = &limits[name];
                if let Some(p) = number(&w["used_percentage"]).or_else(|| number(&w["utilization"]))
                {
                    meter(&mut c, label, p, &w["resets_at"]);
                }
                if id == "Claude Usage" && !c.meters.is_empty() {
                    break;
                }
            }
            if let Some(t) = reset(&v["updated_at"]) {
                let time = t.with_timezone(&Local).format("%d.%m %H:%M");
                c.rows.push(crate::local_format!(
                    "Обновлено   {time}",
                    "Updated   {time}"
                ));
            }
            if id == "Claude Usage" {
                let ctx = &v["context_window"];
                if let (Some(i), Some(o)) = (
                    ctx["total_input_tokens"].as_u64(),
                    ctx["total_output_tokens"].as_u64(),
                ) {
                    c.rows.push(crate::local_format!(
                        "Токены в контексте   {i} на входе, {o} на выходе",
                        "Context tokens   {i} input, {o} output"
                    ));
                }
            }
            if let Some(model) = v["model"]["display_name"].as_str() {
                c.rows
                    .push(crate::local_format!("Модель   {model}", "Model   {model}"));
            }
        }
        "GLM Usage" => {
            let limits = v.get("data").unwrap_or(v)["limits"]
                .as_array()
                .ok_or(tr(EMPTY))?;
            for it in limits.iter().take(12) {
                if let Some(p) = number(&it["percentage"]) {
                    let label = match it["unit"].as_u64() {
                        Some(3) => {
                            if crate::i18n::english() {
                                "Hours"
                            } else {
                                "Часы"
                            }
                        }
                        Some(6) => tr("Неделя"),
                        _ => tr("Лимит"),
                    };
                    meter(&mut c, label, p, &it["nextResetTime"]);
                }
            }
        }
        "Gemini Usage" => {
            for b in v["buckets"].as_array().ok_or(tr(EMPTY))?.iter().take(40) {
                if let (Some(name), Some(f)) =
                    (b["modelId"].as_str(), number(&b["remainingFraction"]))
                    && (0.0..=1.0).contains(&f)
                {
                    meter(&mut c, name, (1. - f) * 100., &b["resetTime"]);
                }
            }
        }
        "Grok Usage" => {
            for (left, cap, label) in [
                ("remainingQueries", "maxQueries", tr("Запросы")),
                ("remainingTokens", "maxTokens", tr("Токены")),
            ] {
                if let (Some(left), Some(cap)) = (number(&v[left]), number(&v[cap]))
                    && cap > 0.
                    && (0.0..=cap).contains(&left)
                {
                    meter(&mut c, label, (1. - left / cap) * 100., &v["resetTime"]);
                }
            }
        }
        _ => return Err(tr(EMPTY).into()),
    }
    if c.value.is_empty() {
        return Err(tr(EMPTY).into());
    }
    Ok(c)
}

pub fn codex_folder(dir: &std::path::Path) -> Result<Card> {
    use std::fs;
    fn list(
        path: &std::path::Path,
        depth: u8,
        candidates: &mut Vec<(std::time::SystemTime, std::path::PathBuf)>,
        budget: &mut usize,
    ) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for e in entries.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let Ok(kind) = e.file_type() else { continue };
            #[cfg(windows)]
            if e.metadata().map_or(true, |m| {
                std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0
            }) {
                continue;
            }
            let name = e.file_name();
            let name = name.to_string_lossy();
            if kind.is_dir()
                && depth < 3
                && (name.len() == 4 || name.len() == 2)
                && name.bytes().all(|b| b.is_ascii_digit())
            {
                list(&e.path(), depth + 1, candidates, budget);
            } else if kind.is_file()
                && name.starts_with("rollout-")
                && name.ends_with(".jsonl")
                && let Ok(stamp) = e.metadata().and_then(|m| m.modified())
            {
                candidates.push((stamp, e.path()));
                candidates.sort_unstable_by(|a, b| b.cmp(a));
                candidates.truncate(5);
            }
        }
    }
    let mut candidates = Vec::new();
    let mut budget = 15000;
    list(dir, 0, &mut candidates, &mut budget);
    if budget == 0 {
        return Err(tr("Слишком много сессий. Укажите папку за месяц.").into());
    }
    for (_, file) in candidates {
        if let Ok(f) = fs::File::open(file)
            && let Ok(card) = codex(f)
        {
            return Ok(card);
        }
    }
    Err(tr(EMPTY).into())
}

pub fn codex(mut file: impl Read + Seek) -> Result<Card> {
    const SCAN_CAP: u64 = 4 << 20;
    const CHUNK: usize = 32 << 10;
    const MAX_LINE: usize = 65536;

    fn parse_line(reversed: &mut [u8]) -> Option<Card> {
        reversed.reverse();
        if reversed.windows(13).any(|w| w == b"\"token_count\"") {
            serde_json::from_slice::<Value>(reversed)
                .ok()
                .filter(|v| v["type"] == "event_msg" && v["payload"]["type"] == "token_count")
                .and_then(|v| parse("ChatGPT Usage", &v).ok())
        } else {
            None
        }
    }

    let end = file.seek(SeekFrom::End(0)).map_err(|_| tr(EMPTY))?;
    let start = end.saturating_sub(SCAN_CAP);
    let mut position = end;
    let mut chunk = [0u8; CHUNK];
    let mut line = Vec::with_capacity(MAX_LINE);
    let mut oversized = false;
    while position > start {
        let count = ((position - start) as usize).min(CHUNK);
        position -= count as u64;
        file.seek(SeekFrom::Start(position))
            .map_err(|_| tr(EMPTY))?;
        file.read_exact(&mut chunk[..count])
            .map_err(|_| tr(EMPTY))?;
        for &byte in chunk[..count].iter().rev() {
            if byte == b'\n' {
                if !oversized && let Some(card) = parse_line(&mut line) {
                    return Ok(card);
                }
                line.clear();
                oversized = false;
            } else if !oversized {
                if line.len() == MAX_LINE {
                    line.clear();
                    oversized = true;
                } else {
                    line.push(byte);
                }
            }
        }
    }
    if start == 0
        && !oversized
        && let Some(card) = parse_line(&mut line)
    {
        return Ok(card);
    }
    Err(tr(EMPTY).into())
}

pub fn cursor_export(bytes: &[u8]) -> Result<Card> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(bytes);
    let header = reader.headers().map_err(|_| tr(EMPTY))?;
    let field = |name: &str| header.iter().position(|s| s.eq_ignore_ascii_case(name));
    let tokens = field("Total Tokens").ok_or(tr("Нет столбца Total Tokens"))?;
    let cost = field("Cost");
    let (mut total, mut count, mut priced) = (0u64, 0usize, 0usize);
    let mut amount = 0.0;
    for row in reader.records() {
        let row = row.map_err(|_| tr("Некорректный CSV"))?;
        let n = row
            .get(tokens)
            .ok_or(tr(EMPTY))?
            .replace(',', "")
            .parse::<u64>()
            .map_err(|_| tr("Ошибка в числе токенов"))?;
        total = total.checked_add(n).ok_or(tr(EMPTY))?;
        count += 1;
        if let Some(x) = cost
            .and_then(|i| row.get(i))
            .and_then(|s| s.trim_start_matches('$').parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n >= 0.)
        {
            amount += x;
            priced += 1;
        }
    }
    let mut c = Card::new(
        "Cursor • CSV",
        crate::local_format!("{total} ток.", "{total} tokens"),
    );
    c.rows.push(crate::local_format!(
        "Строк в выгрузке   {count}",
        "Rows in export   {count}"
    ));
    if priced > 0 && amount.is_finite() {
        c.rows.push(crate::local_format!(
            "По {priced} строкам со стоимостью   ${amount:.2}",
            "{priced} priced rows   ${amount:.2}"
        ));
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn session_picker_only_reads_rollout_counters() {
        use std::fs;
        let folder = std::env::temp_dir().join(format!("velasessions-{}", std::process::id()));
        let day = folder.join("2026/01/02");
        fs::create_dir_all(&day).unwrap();
        let input =
            r#"{"type":"event_msg","payload":{"type":"token_count","primary":{"used_percent":4}}}"#;
        fs::write(day.join("misc.jsonl"), input).unwrap();
        assert!(codex_folder(&folder).is_err());
        fs::write(day.join("rollout-a.jsonl"), input).unwrap();
        assert_eq!(codex_folder(&folder).unwrap().value, "4%");
        fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn newest_five_only_and_no_unrelated_json() {
        let folder = std::env::temp_dir().join(format!("vela-codex-recent-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let event = br#"{"type":"event_msg","payload":{"type":"token_count","primary":{"used_percent":15}}}"#;
        for i in 0..6 {
            let f = std::fs::File::create(folder.join(format!("rollout-{i}.jsonl"))).unwrap();
            use std::io::Write;
            (&f).write_all(if i == 0 { event } else { b"{}" }).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1700000000 + i))
                .unwrap();
        }
        assert!(codex_folder(&folder).is_err());
        std::fs::write(folder.join("rollout-6.jsonl"), event).unwrap();
        assert_eq!(codex_folder(&folder).unwrap().value, "15%");
        std::fs::remove_dir_all(folder).unwrap();
    }
    #[test]
    fn combined_meter_resets() {
        let t = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        let codex = parse(
            "ChatGPT Usage",
            &json!({"primary":{"used_percent":25,"resets_at":1800007500}}),
        )
        .unwrap();
        let mut card = Card::default();
        combined(&mut card, "ChatGPT", codex);
        combined(&mut card, "OpenCode", Card::new("OpenCode", "120 ток."));
        assert_eq!(card.meters[0].remaining(t), "2ч 05м");
        assert_eq!(
            card.meters[0].remaining(t + chrono::Duration::days(1)),
            "истёк"
        );
        assert_eq!(card.meters[1].percent, None);
    }
    #[test]
    fn codex_scans_backwards_in_bounded_chunks() {
        struct Tracked(std::io::Cursor<Vec<u8>>, usize);
        impl Read for Tracked {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.1 = self.1.max(buf.len());
                self.0.read(buf)
            }
        }
        impl Seek for Tracked {
            fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
                self.0.seek(pos)
            }
        }

        // This valid event is longer than a read chunk, so its line crosses a chunk boundary.
        let split = format!(
            "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"primary\":{{\"used_percent\":11}},\"padding\":\"{}\"}}}}\n",
            "x".repeat(40000)
        );
        let older =
            r#"{"type":"event_msg","payload":{"type":"token_count","primary":{"used_percent":4}}}"#;
        let latest = r#"{"type":"event_msg","payload":{"type":"token_count","primary":{"used_percent":27}}}"#;
        let input = format!("{split}{older}\n{latest}\n{}", "z".repeat(70000));
        let mut reader = Tracked(std::io::Cursor::new(input.into_bytes()), 0);
        assert_eq!(codex(&mut reader).unwrap().value, "27%");
        assert!(reader.1 <= 32768, "read request was {} bytes", reader.1);

        assert_eq!(codex(std::io::Cursor::new(split)).unwrap().value, "11%");
        let outside = format!("{older}\n{}", "x".repeat(4 << 20));
        assert!(codex(std::io::Cursor::new(outside)).is_err());
    }

    #[test]
    fn codex_reads_only_usage() {
        let data = concat!(
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"primary\":{\"used_percent\":15},\"secondary\":{\"used_percent\":7}}}}\n",
            "{\"type\":\"user_message\",\"payload\":{\"type\":\"token_count\",\"primary\":{\"used_percent\":99}}}\n",
            "{\"truncated\":"
        );
        assert_eq!(codex(std::io::Cursor::new(data)).unwrap().value, "15% / 7%");
        assert_eq!(
            parse(
                "ChatGPT Usage",
                &json!({"result":{"rateLimits":{"primary":{"usedPercent":21}}}})
            )
            .unwrap()
            .value,
            "21%"
        );
    }
    #[test]
    fn status_line_keeps_only_counters_and_protects_last_good_report() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("vela-limits-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join(CLAUDE_REPORT);
        let send = |s: &str| claude_status(s.as_bytes(), &dir);
        assert_eq!(send(r#"{"session_id":"private"}"#).unwrap(), "Claude");
        assert!(!path.exists());
        assert_eq!(send(r#"{"session_id":"private","rate_limits":{"five_hour":{"used_percentage":14.51,"sample":"private","resets_at":2000000000},"seven_day":{"used_percentage":0,"resets_at":"private"}},"context_window":{"total_input_tokens":321,"total_output_tokens":46,"contents":"private"}}"#).unwrap(), "Claude  5h 15%  7d 0%");
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("private"));
        let report = serde_json::from_str(&raw).unwrap();
        let card = parse("Claude Usage", &report).unwrap();
        assert_eq!(card.meters[0].at.unwrap().timestamp(), 2000000000);
        assert!(
            card.rows
                .iter()
                .any(|s| s.contains("321") && s.contains("46"))
        );
        assert_eq!(
            parse("Claude Plan Usage", &report).unwrap().value,
            "15% / 0%"
        );
        assert!(send("{").is_err());
        assert!(send(&format!("{{}}{}", " ".repeat(65535))).is_err());
        assert_eq!(send(r#"{"rate_limits":{"five_hour":{"used_percentage":-5},"seven_day":{"used_percentage":105}}}"#).unwrap(), "Claude");
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        assert_eq!(
            send(r#"{"rate_limits":{"seven_day":{"used_percentage":76}}}"#).unwrap(),
            "Claude  7d 76%"
        );
        let last = fs::read_to_string(&path).unwrap();
        assert!(!last.contains("context_window"));
        assert_eq!(
            parse("Claude Usage", &serde_json::from_str(&last).unwrap())
                .unwrap()
                .value,
            "76%"
        );
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn reports() {
        let raw = json!({"rate_limits":{"five_hour":{"used_percentage":20},"seven_day":{"used_percentage":8}}});
        assert_eq!(parse("Claude Plan Usage", &raw).unwrap().value, "20% / 8%");
        assert_eq!(parse("Claude Usage", &raw).unwrap().value, "20%");
        assert_eq!(
            parse("GLM Usage", &json!({"data":{"limits":[{"percentage":89}]}}))
                .unwrap()
                .value,
            "89%"
        );
        assert_eq!(
            parse(
                "Gemini Usage",
                &json!({"buckets":[{"modelId":"flash","remainingFraction":0.63}]})
            )
            .unwrap()
            .value,
            "37%"
        );
        assert_eq!(
            parse("Grok Usage", &json!({"maxQueries":10,"remainingQueries":4}))
                .unwrap()
                .value,
            "60%"
        );
        assert!(parse("Grok Usage", &json!({"maxQueries":0,"remainingQueries":0})).is_err());
    }
    #[test]
    fn cursor_csv() {
        let c = cursor_export(
            b"Total Tokens,Cost,Model\n\"1,500\",$1.20,\"one,two\"\n250,Included,x\n",
        )
        .unwrap();
        assert_eq!(c.value, "1750 ток.");
        assert!(c.rows[1].contains("$1.20"));
        assert!(cursor_export(b"a,b,c").is_err());
    }
}
