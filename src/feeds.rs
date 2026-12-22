use crate::i18n::tr;
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Default, Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Card {
    pub title: String,
    pub value: String,
    pub points: Vec<f32>,
    pub rows: Vec<String>,
    #[serde(skip)]
    pub events: crate::agenda::Events,
    #[serde(skip)]
    pub weather: Option<Weather>,
    #[serde(skip)]
    pub activity: Option<crate::activity::Activity>,
    #[serde(skip)]
    pub meters: Vec<crate::usage::Meter>,
    #[serde(skip)]
    pub rates: BTreeMap<String, f64>,
    #[serde(skip)]
    pub stocks: Vec<(String, String, String)>,
    #[serde(skip)]
    pub stale: bool,
}
impl Card {
    pub fn new(title: &str, value: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            value: value.into(),
            ..Default::default()
        }
    }
    pub fn parse(bytes: &[u8]) -> Result<Card, String> {
        let c: Self = serde_json::from_slice(bytes).map_err(|_| tr("Некорректный JSON"))?;
        if c.title.len() > 256
            || c.value.is_empty()
            || c.value.len() > 1024
            || c.rows.len() > 500
            || c.points.len() > 4096
            || c.points.iter().any(|x| !x.is_finite())
        {
            return Err(tr("Неверный формат карточки").into());
        }
        Ok(c)
    }
}
/// Only the numeric version is used. Links always point to the project's release page.
pub fn newer_release(doc: &Value, arch: &str, installed: &str) -> Result<Option<String>, String> {
    fn version(s: &str) -> Option<[u32; 3]> {
        let mut parts = s.split('.');
        let mut n = [0; 3];
        for value in &mut n {
            let part = parts.next()?;
            if !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *value = part.parse().ok()?;
        }
        parts.next().is_none().then_some(n)
    }
    let invalid = tr("Некорректный ответ");
    let current = version(installed).ok_or(invalid)?;
    let packages = [
        format!("VelaDock-{arch}.exe"),
        format!("VelaDock-{arch}.msi"),
        "SHA256SUMS".into(),
    ];
    let latest = doc
        .as_array()
        .ok_or(invalid)?
        .iter()
        .filter_map(|r| {
            let v = version(r["tag_name"].as_str()?.strip_prefix('v')?)?;
            if v <= current || r["draft"] != false || (r["prerelease"] != false && current[0] > 0) {
                return None;
            }
            let files = r["assets"].as_array()?;
            packages
                .iter()
                .all(|name| {
                    files
                        .iter()
                        .any(|a| a["name"] == *name && a["state"] == "uploaded")
                })
                .then_some(v)
        })
        .max();
    Ok(latest.map(|[a, b, c]| format!("v{a}.{b}.{c}")))
}

pub fn ticker(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 16
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'^' | b'='))
}
pub fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}
pub fn quote(ticker: &str, json: &Value) -> Option<Card> {
    let q = &json["chart"]["result"][0];
    let meta = &q["meta"];
    let price = number(&meta["regularMarketPrice"])?;
    let prev = number(&meta["chartPreviousClose"])?;
    if prev <= 0. {
        return None;
    }
    let mut c = Card::new(
        &format!("{ticker}  {:+.2}%", (price / prev - 1.) * 100.),
        format!("{price:.2}"),
    );
    if let Some(name) = meta["shortName"]
        .as_str()
        .or_else(|| meta["longName"].as_str())
    {
        c.rows.push(name.chars().take(80).collect());
    }
    c.points = q["indicators"]["quote"][0]["close"]
        .as_array()?
        .iter()
        .filter_map(number)
        .map(|v| v as f32)
        .collect();
    Some(c)
}
pub fn air_quality(doc: &Value, city: &str) -> Option<Card> {
    let now = &doc["current"];
    let aqi = number(&now["us_aqi"]).filter(|v| *v >= 0.)?;
    let uv = number(&now["uv_index"]).filter(|v| *v >= 0.)?;
    let mut c = Card::new(city, format!("UV {uv:.1}    AQI {aqi:.0}"));
    for (key, label) in [("pm2_5", "PM2.5"), ("pm10", "PM10")] {
        if let Some(n) = number(&now[key]).filter(|v| *v >= 0.) {
            c.rows.push(crate::local_format!(
                "{label}    {n:.1} мкг/м³",
                "{label}    {n:.1} µg/m³"
            ));
        }
    }
    if let Some(time) = now["time"].as_str() {
        c.rows.push(crate::local_format!(
            "Местное время    {}",
            "Local time    {}",
            time.replace('T', " ")
        ));
    }
    Some(c)
}
pub fn crypto(symbol: &str, data: &Value) -> Option<Card> {
    let candles = if let Some(rows) = data.as_array() {
        rows
    } else {
        data["result"]
            .as_object()?
            .values()
            .find_map(|v| v.as_array())?
    };
    let day = candles.get(candles.len().checked_sub(24)?..)?;
    let first = number(&day.first()?[1])?;
    let last = number(&day.last()?[4])?;
    if first <= 0. || last <= 0. {
        return None;
    }
    let decimals = if last < 1. {
        8
    } else if last < 100. {
        4
    } else {
        2
    };
    let mut c = Card::new(
        &format!("{symbol}  {:+.2}%", (last / first - 1.) * 100.),
        format!("{last:.decimals$}"),
    );
    c.points = day
        .iter()
        .map(|c| Some(number(&c[4])? as f32))
        .collect::<Option<_>>()?;
    Some(c)
}

#[derive(Clone, Debug)]
pub struct Weather {
    pub temp: f64,
    pub code: u8,
    pub day: bool,
    pub wind: f64,
    pub rain: f64,
    pub offset: i32,
    pub sun: Option<[u16; 2]>,
    pub hours: Vec<(u32, f64, u8, bool)>,
    pub days: Vec<(NaiveDate, f64, f64, u8)>,
}
fn local_time(v: &Value) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(v.as_str()?, "%Y-%m-%dT%H:%M").ok()
}
fn minute(v: &Value) -> Option<u16> {
    let t = local_time(v)?;
    Some((t.hour() * 60 + t.minute()) as u16)
}
fn temperature(v: &Value) -> Option<f64> {
    let t = number(v)?;
    (-150.0..=100.0).contains(&t).then_some(t.round() + 0.)
}
fn code(v: &Value) -> Option<u8> {
    u8::try_from(v.as_u64()?).ok().filter(|n| *n <= 99)
}
pub fn condition(code: u8) -> &'static str {
    match code {
        0 => tr("Ясно"),
        1 => tr("Малооблачно"),
        2..=3 => tr("Облачно"),
        45 | 48 => tr("Туман"),
        51..=57 => tr("Морось"),
        71..=77 | 85 | 86 => tr("Снег"),
        95.. => tr("Гроза"),
        _ => tr("Дождь"),
    }
}
pub fn hm(n: u16) -> String {
    format!("{:02}:{:02}", n / 60, n % 60)
}
impl Weather {
    pub fn parse(v: &Value) -> Option<Self> {
        let d = &v["daily"];
        let t = &v["current"];
        let h = &v["hourly"];
        let mut days = Vec::new();
        let count = d["time"].as_array()?.len().clamp(4, 5);
        for i in 0..count {
            let date = d["time"][i].as_str()?.parse().ok()?;
            days.push((
                date,
                temperature(&d["temperature_2m_min"][i])?,
                temperature(&d["temperature_2m_max"][i])?,
                code(&d["weather_code"][i])?,
            ));
        }
        let start = local_time(&t["time"])?;
        let mut hours = Vec::new();
        for (i, time) in h["time"].as_array()?.iter().enumerate() {
            let at = local_time(time)?;
            if at < start.with_minute(0)? {
                continue;
            }
            hours.push((
                at.hour(),
                temperature(&h["temperature_2m"][i])?,
                code(&h["weather_code"][i])?,
                h["is_day"][i].as_u64()? == 1,
            ));
            if hours.len() == 6 {
                break;
            }
        }
        if hours.len() != 6 {
            return None;
        }
        let sun = minute(&d["sunrise"][0])
            .zip(minute(&d["sunset"][0]))
            .map(|(a, b)| [a, b]);
        let offset = i32::try_from(v["utc_offset_seconds"].as_i64()?).ok()?;
        chrono::FixedOffset::east_opt(offset)?;
        Some(Self {
            temp: temperature(&t["temperature_2m"])?,
            code: code(&t["weather_code"])?,
            day: t["is_day"].as_u64()? == 1,
            wind: number(&t["wind_speed_10m"])?,
            rain: number(&t["precipitation"])?,
            offset,
            sun,
            hours,
            days,
        })
    }
    pub fn sun_position(&self, seconds: i64) -> Option<f32> {
        let [rise, set] = self.sun?;
        if rise >= set {
            return None;
        }
        let local = (seconds + i64::from(self.offset)).rem_euclid(86400) as f32 / 60.;
        Some(((local - rise as f32) / (set - rise) as f32).clamp(0., 1.))
    }
    pub fn card(&self, city: &str, id: &str) -> Card {
        let mut c = Card::new(city, format!("{:.0}°  {}", self.temp, condition(self.code)));
        c.weather = Some(self.clone());
        for (date, lo, hi, cond) in &self.days {
            c.rows.push(format!(
                "{:02}.{:02}     {lo:.0}° … {hi:.0}°     {}",
                date.day(),
                date.month(),
                condition(*cond)
            ));
        }
        match id {
            "Weather Details" => {
                c.value = crate::local_format!(
                    "{:.1} км/ч  {:.1} мм",
                    "{:.1} km/h  {:.1} mm",
                    self.wind,
                    self.rain
                )
            }
            "Sunrise & Sunset" => {
                c.value = self
                    .sun
                    .map(|[a, b]| format!("{}   {}", hm(a), hm(b)))
                    .unwrap_or_else(|| tr("Нет данных о восходе").into())
            }
            "Hourly" => {
                c.rows.clear();
                for (hour, n, code, _) in &self.hours {
                    c.points.push(*n as f32);
                    c.rows
                        .push(format!("{hour:02}:00    {n:.0}°    {}", condition(*code)));
                }
            }
            "Today" | "Clock & Weather" | "7 Days" => c.value = format!("{:.0}°", self.temp),
            _ => {}
        }
        c
    }
}
pub fn github_pages(
    mut fetch: impl FnMut(usize) -> Result<Value, String>,
    size: usize,
    mut visit: impl FnMut(&Value),
) -> Result<String, String> {
    let mut seen = std::collections::HashSet::new();
    for page in 1..=10 {
        let data = fetch(page)?;
        let rows = data.as_array().ok_or(tr("Нет списка GitHub"))?;
        let previous = seen.len();
        for item in rows {
            if item["id"].is_null() {
                return Err(tr("Нет идентификатора GitHub").into());
            }
            if seen.insert(item["id"].to_string()) {
                visit(item);
            }
        }
        if rows.len() < size {
            return Ok(String::new());
        }
        if seen.len() == previous {
            break;
        }
    }
    Ok("+".into())
}

pub fn supabase_count(v: &Value) -> Option<u64> {
    if !v["error"].is_null() {
        return None;
    }
    v["result"].as_array()?.first()?["count"].as_u64()
}

pub fn resend(
    today: NaiveDate,
    mut fetch: impl FnMut(&str) -> Result<Value, String>,
) -> Result<Card, String> {
    let invalid = tr("Нет списка писем Resend");
    let mut sent = 0;
    let mut delivered = 0;
    let mut cursor = String::new();
    let mut seen = std::collections::HashSet::new();
    let mut partial = true;
    'pages: for _ in 0..10 {
        let v = fetch(&cursor)?;
        let list = v["data"].as_array().ok_or(invalid)?;
        for item in list {
            let date = item["created_at"]
                .as_str()
                .and_then(|s| s.get(..10))
                .and_then(|s| s.parse::<NaiveDate>().ok())
                .ok_or(invalid)?;
            if (today - date).num_days() > 6 {
                partial = false;
                break 'pages;
            }
            let id = item["id"].as_str().ok_or(invalid)?;
            if date > today || !seen.insert(id.to_owned()) {
                continue;
            }
            match item["last_event"].as_str().ok_or(invalid)? {
                "scheduled" | "canceled" | "cancelled" | "failed" | "suppressed" => continue,
                "delivered" | "opened" | "clicked" => delivered += 1,
                _ => {}
            }
            sent += 1;
        }
        if v["has_more"] != true {
            partial = false;
            break;
        }
        let next = list.last().and_then(|x| x["id"].as_str()).ok_or(invalid)?;
        if cursor == next {
            break;
        }
        cursor = next.into();
    }
    let mut c = Card::new(
        "Resend",
        format!("{delivered} / {sent}{}", if partial { "*" } else { "" }),
    );
    c.rows.push(crate::local_format!(
        "7 дней по UTC    доставлено {delivered}    отправлено {sent}",
        "7 days UTC    delivered {delivered}    sent {sent}"
    ));
    if partial {
        c.rows
            .push(tr("* Показана часть писем, до 1000 последних.").into());
    }
    Ok(c)
}

pub fn linear(
    mut fetch: impl FnMut(Option<&str>) -> Result<Value, String>,
) -> Result<Card, String> {
    let invalid = tr("Нет списка задач Linear");
    let mut c = Card::new("Linear", "");
    let mut cursor = None::<String>;
    let mut active = 0;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..10 {
        let v = fetch(cursor.as_deref())?;
        let issues = &v["data"]["viewer"]["assignedIssues"];
        for item in issues["nodes"].as_array().ok_or(invalid)? {
            if !seen.insert(item["id"].as_str().ok_or(invalid)?.to_owned()) {
                continue;
            }
            match item["state"]["type"].as_str().ok_or(invalid)? {
                "started" => active += 1,
                "canceled" | "completed" => continue,
                _ => {}
            }
            c.rows.push(
                item["title"]
                    .as_str()
                    .ok_or(invalid)?
                    .chars()
                    .take(160)
                    .collect(),
            );
        }
        let info = &issues["pageInfo"];
        if info["hasNextPage"] != true {
            cursor = None;
            break;
        }
        let next = info["endCursor"].as_str().ok_or(invalid)?;
        if cursor.as_deref() == Some(next) {
            break;
        }
        cursor = Some(next.into());
    }
    c.value = crate::local_format!(
        "{active} / {} в работе{}",
        "{active} / {} in progress{}",
        c.rows.len(),
        if cursor.is_some() { "*" } else { "" }
    );
    if cursor.is_some() {
        c.rows
            .insert(0, tr("* Показана часть задач, до 500 последних.").into());
    }
    Ok(c)
}

fn percent_change(old: u64, new: u64) -> String {
    match (old, new) {
        (0, 0) => "0%".into(),
        (0, _) => tr("с нуля").into(),
        _ => format!("{:+.1}%", (new as f64 / old as f64 - 1.) * 100.),
    }
}

pub fn search_clicks(data: &Value, end: NaiveDate) -> Option<Card> {
    let mut days = [0u64; 56];
    for row in data["rows"].as_array()? {
        let date = row["keys"][0].as_str()?.parse::<NaiveDate>().ok()?;
        let idx = usize::try_from(55 - (end - date).num_days()).ok()?;
        let n = row["clicks"].as_f64()?;
        if n < 0. || n.fract() != 0. || n >= u64::MAX as f64 {
            return None;
        }
        *days.get_mut(idx)? = n as u64;
    }
    let sum = |slice: &[u64]| slice.iter().copied().try_fold(0u64, u64::checked_add);
    let (old, new) = (sum(&days[..28])?, sum(&days[28..])?);
    let change = percent_change(old, new);
    let mut c = Card::new(&format!("Search Console  {change}"), new.to_string());
    c.points = days[28..].iter().map(|v| *v as f32).collect();
    c.rows.push(crate::local_format!(
        "Клики за 28 дней    {new}    {change}",
        "Clicks in 28 days    {new}    {change}"
    ));
    c.rows.push(crate::local_format!(
        "Предыдущие 28 дней    {old}",
        "Previous 28 days    {old}"
    ));
    c.rows.push(crate::local_format!(
        "По {end}, тихоокеанское время США",
        "Through {end}, US Pacific time"
    ));
    Some(c)
}

// Weekly totals count unique visitors. A person can appear on several days.
pub fn visitors(
    id: &str,
    end: NaiveDate,
    previous: &Value,
    current: &Value,
    days: Option<&Value>,
) -> Option<Card> {
    let total = |v: &Value| {
        if days.is_some() {
            v["results"][0]["metrics"][0].as_u64()
        } else {
            v["totals"]["visitors"].as_u64()
        }
    };
    let (old, new) = (total(previous)?, total(current)?);
    let change = percent_change(old, new);
    let mut c = Card::new(
        &format!("{}  {change}", id.trim_end_matches(" Chart")),
        new.to_string(),
    );
    c.rows.push(crate::local_format!(
        "Посетители за 7 дней    {new}    {change}",
        "Visitors in 7 days    {new}    {change}"
    ));
    c.rows.push(crate::local_format!(
        "Прошлые 7 дней    {old}",
        "Previous 7 days    {old}"
    ));
    c.points = vec![0.; 14];
    let mut insert = |when: &Value, n: &Value| {
        let day = when.as_str()?.get(..10)?.parse::<NaiveDate>().ok()?;
        let slot = usize::try_from(13 - (end - day).num_days()).ok()?;
        *c.points.get_mut(slot)? = n.as_u64()? as f32;
        Some(())
    };
    if let Some(v) = days {
        for item in v["results"].as_array()? {
            insert(&item["dimensions"][0], &item["metrics"][0])?;
        }
    } else {
        for v in [previous, current] {
            for item in v["data"].as_array()? {
                insert(&item["timestamp"], &item["visitors"])?;
            }
        }
    }
    Some(c)
}
pub fn rates(v: &Value) -> Option<Card> {
    let mut c = Card::new(
        tr("Курсы"),
        v["time_last_update_utc"].as_str().unwrap_or(""),
    );
    for (name, n) in v["rates"].as_object()? {
        if name.len() == 3
            && name.bytes().all(|b| b.is_ascii_uppercase())
            && let Some(n) = number(n).filter(|n| *n > 0. && *n < 1e15)
        {
            c.rates.insert(name.clone(), n);
        }
    }
    (!c.rates.is_empty()).then_some(c)
}
impl Card {
    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        let sum = amount * (self.rates.get(to)? / self.rates.get(from)?);
        (sum.is_finite() && sum >= 0.).then_some(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn updates_compare_numbers_and_require_complete_architecture() {
        let release = |tag: &str, draft: bool, preview: bool| {
            json!({
                "tag_name":tag,"draft":draft,"prerelease":preview,
                "assets":(["VelaDock-x64.exe","VelaDock-x64.msi","SHA256SUMS"].map(|name|json!({"name":name,"state":"uploaded"})))
            })
        };
        let mut partial = release("v8.0.0", false, false);
        partial["assets"][0]["state"] = json!("open");
        let data = json!([
            partial,
            release("v7.0.0", true, false),
            release("v9.9.9/unknown", false, false),
            release("v0.10.0", false, true),
            release("v0.9.8", false, false)
        ]);
        assert_eq!(
            newer_release(&data, "x64", "0.9.9").unwrap().as_deref(),
            Some("v0.10.0")
        );
        assert_eq!(newer_release(&data, "x86", "0.9.9").unwrap(), None);
        assert_eq!(newer_release(&data, "x64", "0.10.0").unwrap(), None);
        assert_eq!(
            newer_release(&json!([release("v1.1.0", false, true)]), "x64", "1.0.0").unwrap(),
            None
        );
        assert!(newer_release(&json!({"error":"offline"}), "x64", "0.1.0").is_err());
    }
    #[test]
    fn mail_stops_at_the_week_boundary_and_skips_scheduled_and_duplicates() {
        let mail = |id: i32, date: &str, state: &str| json!({"id":id.to_string(),"created_at":format!("{date} 01:00:00+00"),"last_event":state});
        let sent = mail(3, "2026-12-21", "opened");
        let result=resend("2026-12-21".parse().unwrap(),|cursor|Ok(match cursor {
            ""=>json!({"data":[mail(4,"2026-12-21","scheduled"),sent],"has_more":true}),
            "3"=>json!({"data":[sent,mail(2,"2026-12-15","bounced"),mail(1,"2026-12-14","delivered")],"has_more":true}),
            _=>panic!("unexpected page")
        })).unwrap();
        assert_eq!(result.value, "1 / 2");
    }
    #[test]
    fn github_deduplicates_and_flags_truncated_pages() {
        let mut names = vec![];
        let marker = github_pages(
            |page| {
                Ok(if page == 1 {
                    json!([{"id":3},{"id":2}])
                } else {
                    json!([{"id":2},{"id":1}])
                })
            },
            2,
            |item| names.push(item["id"].as_u64().unwrap()),
        )
        .unwrap();
        assert_eq!(marker, "+");
        assert_eq!(names, [3, 2, 1]);
        assert_eq!(
            github_pages(|_| Ok(json!([])), 50, |_| unreachable!()).unwrap(),
            ""
        );
    }
    #[test]
    fn supabase_missing_count_is_not_zero() {
        assert_eq!(
            supabase_count(&json!({"result":[{"count":42}],"error":null})),
            Some(42)
        );
        assert_eq!(supabase_count(&json!({"result":[],"error":null})), None);
        assert_eq!(
            supabase_count(&json!({"result":[{"count":0}],"error":"denied"})),
            None
        );
    }
    #[test]
    fn linear_counts_open_assignments_across_pages() {
        let task = |id: &str, state: &str| json!({"id":id,"title":id,"state":{"type":state}});
        let card=linear(|cursor| {
            let nodes=if cursor.is_none() {vec![task("A","started"),task("B","completed")]}else {
                assert_eq!(cursor,Some("more"));
                vec![task("A","started"),task("C","unstarted")]
            };
            Ok(json!({"data":{"viewer":{"assignedIssues":{"nodes":nodes,"pageInfo":{"hasNextPage":cursor.is_none(),"endCursor":"more"}}}}}))
        }).unwrap();
        assert_eq!(card.rows, ["A", "C"]);
        assert_eq!(card.value, "1 / 2 в работе");
    }
    #[test]
    fn search_console_handles_missing_days_and_zero_prior_clicks() {
        let end = "2026-12-01".parse().unwrap();
        let v = json!({"rows":[{"keys":["2026-12-01"],"clicks":7.0},{"keys":["2026-11-29"],"clicks":8},{"keys":["2026-11-03"],"clicks":20}]});
        let c = search_clicks(&v, end).unwrap();
        assert_eq!(c.title, "Search Console  -25.0%");
        assert_eq!(&c.points[25..], &[8., 0., 7.]);
        assert_eq!(c.value, "15");
        assert!(
            search_clicks(&json!({"rows":[{"keys":["2026-12-02"],"clicks":2}]}), end).is_none()
        );
        assert_eq!(percent_change(0, 0), "0%");
    }
    #[test]
    fn weekly_visitors_are_distinct_and_points_keep_their_dates() {
        let end = "2026-12-21".parse().unwrap();
        let a = json!({"totals":{"visitors": 4}, "data":[{"timestamp":"2026-12-08T00:00:00Z","visitors":4}]});
        let b = json!({"totals":{"visitors": 6}, "data":[{"timestamp":"2026-12-21T00:00:00Z","visitors":6},{"timestamp":"2026-12-20T00:00:00Z","visitors":5}]});
        let c = visitors("DataFast Chart", end, &a, &b, None).unwrap();
        assert_eq!(c.value, "6");
        assert_eq!(c.title, "DataFast  +50.0%");
        assert_eq!(c.points[0], 4.);
        assert_eq!(c.points[11..], [0., 5., 6.]);
        let curr = json!({"results":[{"metrics":[6]}]});
        let prev = json!({"results":[{"metrics":[0]}]});
        let days = json!({"results":[{"dimensions":["2026-12-21"],"metrics":[6]}]});
        let c = visitors("Plausible", end, &prev, &curr, Some(&days)).unwrap();
        assert_eq!(c.points[13], 6.);
        assert!(c.title.ends_with("с нуля"));
        assert!(visitors("DataFast", end, &b, &curr, None).is_none());
    }
    #[test]
    fn reject_invalid() {
        for name in ["", "?a=b", "../../x", "a#b", "foo bar"] {
            assert!(!ticker(name))
        }
        assert!(ticker("BRK-B"));
        assert!(Card::parse(b"{}").is_err());
        assert!(Card::parse(br#"{"value":"10%","points":[1,2]}"#).is_ok());
    }
    #[test]
    fn crypto_day() {
        let mut candles = vec![json!([1, "5", "7", "1", "6"]); 25];
        candles[0][1] = Value::Null;
        for data in [
            json!(candles),
            json!({"result":{"XBTUSDT":candles,"last":1}}),
        ] {
            let c = crypto("BTCUSDT", &data).unwrap();
            assert_eq!(c.title, "BTCUSDT  +20.00%");
            assert_eq!(c.points.len(), 24);
        }
        assert!(crypto("BTC", &json!([])).is_none());
    }
    #[test]
    fn stock() {
        let c=quote("X",&json!({"chart":{"result":[{"meta":{"regularMarketPrice":9,"chartPreviousClose":10},"indicators":{"quote":[{"close":[11,null,9]}]}}]}})).unwrap();
        assert_eq!(c.value, "9.00");
        assert!(c.title.contains("-10.00%"));
        assert_eq!(c.points, [11., 9.]);
    }
    #[test]
    fn air() {
        let a = air_quality(
            &json!({"current":{"us_aqi":41,"uv_index":0.2,"pm2_5":6.3,"pm10":null}}),
            "Tokyo",
        )
        .unwrap();
        assert_eq!(a.title, "Tokyo");
        assert_eq!(a.value, "UV 0.2    AQI 41");
        assert_eq!(a.rows, ["PM2.5    6.3 мкг/м³"]);
        assert!(air_quality(&json!({"current":{"uv_index":2}}), "Tokyo").is_none());
    }
    #[test]
    fn forecast() {
        let mut data = json!({
            "utc_offset_seconds":10800,
            "daily":{"time":["2026-01-01","2026-01-02","2026-01-03","2026-01-04"],
                "temperature_2m_max":[12,10,9,8],"temperature_2m_min":[1,3,2,0],
                "weather_code":[1,2,3,4],"sunrise":["2026-01-01T06:00"],"sunset":["2026-01-01T18:00"]},
            "current":{"temperature_2m":9,"weather_code":3,"time":"2026-01-01T23:45","wind_speed_10m":1,"precipitation":5,"is_day":0},
            "hourly":{"time":["2026-01-01T22:00","2026-01-01T23:00","2026-01-02T00:00","2026-01-02T01:00","2026-01-02T02:00","2026-01-02T03:00","2026-01-02T04:00"],
            "temperature_2m":[9,8,7,6,5,4,3],"weather_code":[1,2,3,4,5,6,7],"is_day":[0,0,0,0,0,0,0]}
        });
        assert_eq!(temperature(&json!(-0.3)).unwrap().to_string(), "0");
        let w = Weather::parse(&data).unwrap();
        assert_eq!(w.card("City", "Sunrise & Sunset").value, "06:00   18:00");
        assert_eq!(w.sun_position(9 * 3600), Some(0.5));
        assert_eq!(w.card("City", "Hourly").points, [8., 7., 6., 5., 4., 3.]);
        assert_eq!(w.hours[1].0, 0);
        assert_eq!(w.days.len(), 4);
        for (key, item) in [
            ("time", json!("2026-01-05")),
            ("temperature_2m_max", json!(13)),
            ("temperature_2m_min", json!(2)),
            ("weather_code", json!(3)),
        ] {
            data["daily"][key].as_array_mut().unwrap().push(item);
        }
        assert_eq!(Weather::parse(&data).unwrap().days.len(), 5);
        data["daily"]["sunrise"][0] = Value::Null;
        assert!(Weather::parse(&data).unwrap().sun.is_none());
        data["hourly"]["weather_code"][2] = Value::Null;
        assert!(Weather::parse(&data).is_none());
    }
    #[test]
    fn two_way_rates() {
        let rates =
            rates(&json!({"rates":{"USD":1.0,"EUR":0.75,"JPY":150,"BAD":0,"WORSE":100}})).unwrap();
        assert_eq!(rates.convert(2., "EUR", "JPY"), Some(400.));
        assert_eq!(rates.convert(400., "JPY", "EUR"), Some(2.));
        assert!(rates.convert(1., "BAD", "USD").is_none());
        assert!(rates.convert(f64::INFINITY, "EUR", "USD").is_none());
    }
}
