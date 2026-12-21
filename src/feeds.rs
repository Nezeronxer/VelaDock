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
        let c: Self = serde_json::from_slice(bytes).map_err(|_| "Некорректный JSON")?;
        if c.title.len() > 256
            || c.value.is_empty()
            || c.value.len() > 1024
            || c.rows.len() > 500
            || c.points.len() > 4096
            || c.points.iter().any(|x| !x.is_finite())
        {
            return Err("Неверный формат карточки".into());
        }
        Ok(c)
    }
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
            c.rows.push(format!("{label}    {n:.1} мкг/м³"));
        }
    }
    if let Some(time) = now["time"].as_str() {
        c.rows
            .push(format!("Местное время    {}", time.replace('T', " ")));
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
        0 => "Ясно",
        1 => "Малооблачно",
        2..=3 => "Облачно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        71..=77 | 85 | 86 => "Снег",
        95.. => "Гроза",
        _ => "Дождь",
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
            "Weather Details" => c.value = format!("{:.1} км/ч  {:.1} мм", self.wind, self.rain),
            "Sunrise & Sunset" => {
                c.value = self
                    .sun
                    .map(|[a, b]| format!("{}   {}", hm(a), hm(b)))
                    .unwrap_or_else(|| "Нет данных о восходе".into())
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
pub fn rates(v: &Value) -> Option<Card> {
    let mut c = Card::new("Курсы", v["time_last_update_utc"].as_str().unwrap_or(""));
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
