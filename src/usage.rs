//! Adapters for selected, local usage reports. Never include chat content in a card.
use crate::feeds::{Card, number};
use chrono::{DateTime, Local};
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

fn reset(v: &Value) -> Option<String> {
    let t = if let Some(n) = v.as_i64() {
        DateTime::from_timestamp(if n > 10_000_000_000 { n / 1000 } else { n }, 0)?
    } else {
        DateTime::parse_from_rfc3339(v.as_str()?).ok()?.to_utc()
    };
    Some(t.with_timezone(&Local).format("%d.%m %H:%M").to_string())
}
fn meter(c: &mut Card, label: &str, percent: f64, at: &Value) {
    if !percent.is_finite() || percent < 0.0 {
        return;
    }
    let pct = format!("{percent:.0}%");
    let suffix = reset(at)
        .map(|t| format!(" • сброс {t}"))
        .unwrap_or_default();
    c.rows.push(format!("{label}   {pct}{suffix}"));
    if c.value.is_empty() {
        c.value = pct;
    } else if c.rows.len() == 2 {
        c.value.push_str(&format!(" / {pct}"));
    }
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
            for (name, label) in [("primary", "Основной"), ("secondary", "Недельный")]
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
                    "Месяц",
                    100. - p,
                    &limits["individualLimit"]["resetsAt"],
                );
            }
        }
        "Claude Usage" | "Claude Plan Usage" => {
            let limits = v.get("rate_limits").unwrap_or(v);
            for (name, label) in [("five_hour", "5 часов"), ("seven_day", "7 дней")] {
                let w = &limits[name];
                if let Some(p) = number(&w["used_percentage"]).or_else(|| number(&w["utilization"]))
                {
                    meter(&mut c, label, p, &w["resets_at"]);
                }
                if id == "Claude Usage" {
                    break;
                }
            }
            if let Some(model) = v["model"]["display_name"].as_str() {
                c.rows.push(format!("Модель   {model}"));
            }
        }
        "GLM Usage" => {
            let limits = v.get("data").unwrap_or(v)["limits"]
                .as_array()
                .ok_or(EMPTY)?;
            for it in limits.iter().take(12) {
                if let Some(p) = number(&it["percentage"]) {
                    let label = match it["unit"].as_u64() {
                        Some(3) => "Часы",
                        Some(6) => "Неделя",
                        _ => "Лимит",
                    };
                    meter(&mut c, label, p, &it["nextResetTime"]);
                }
            }
        }
        "Gemini Usage" => {
            for b in v["buckets"].as_array().ok_or(EMPTY)?.iter().take(40) {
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
                ("remainingQueries", "maxQueries", "Запросы"),
                ("remainingTokens", "maxTokens", "Токены"),
            ] {
                if let (Some(left), Some(cap)) = (number(&v[left]), number(&v[cap]))
                    && cap > 0.
                    && (0.0..=cap).contains(&left)
                {
                    meter(&mut c, label, (1. - left / cap) * 100., &v["resetTime"]);
                }
            }
        }
        _ => return Err(EMPTY.into()),
    }
    if c.value.is_empty() {
        return Err(EMPTY.into());
    }
    Ok(c)
}

pub fn codex(mut file: impl Read + Seek) -> Result<Card> {
    // Bound reads even for long sessions. Only token_count events are deserialized.
    let end = file.seek(SeekFrom::End(0)).map_err(|_| EMPTY)?;
    file.seek(SeekFrom::Start(end.saturating_sub(4 << 20)))
        .map_err(|_| EMPTY)?;
    let mut bytes = Vec::new();
    file.take(4 << 20)
        .read_to_end(&mut bytes)
        .map_err(|_| EMPTY)?;
    for b in bytes.rsplit(|b| *b == b'\n') {
        if b.len() > 65536 || !b.windows(13).any(|w| w == b"\"token_count\"") {
            continue;
        }
        if let Ok(v) = serde_json::from_slice::<Value>(b)
            && v["type"] == "event_msg"
            && v["payload"]["type"] == "token_count"
            && let Ok(card) = parse("ChatGPT Usage", &v)
        {
            return Ok(card);
        }
    }
    Err(EMPTY.into())
}

pub fn cursor_export(bytes: &[u8]) -> Result<Card> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(bytes);
    let header = reader.headers().map_err(|_| EMPTY)?;
    let field = |name: &str| header.iter().position(|s| s.eq_ignore_ascii_case(name));
    let tokens = field("Total Tokens").ok_or("Нет столбца Total Tokens")?;
    let cost = field("Cost");
    let (mut total, mut count, mut priced) = (0u64, 0usize, 0usize);
    let mut amount = 0.0;
    for row in reader.records() {
        let row = row.map_err(|_| "Некорректный CSV")?;
        let n = row
            .get(tokens)
            .ok_or(EMPTY)?
            .replace(',', "")
            .parse::<u64>()
            .map_err(|_| "Ошибка в числе токенов")?;
        total = total.checked_add(n).ok_or(EMPTY)?;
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
    let mut c = Card::new("Cursor • CSV", format!("{total} ток."));
    c.rows.push(format!("Строк в выгрузке   {count}"));
    if priced > 0 && amount.is_finite() {
        c.rows
            .push(format!("По {priced} строкам со стоимостью   ${amount:.2}"));
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
