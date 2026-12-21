use serde::Deserialize;
use serde_json::Value;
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
    pub sun: Option<[u16; 2]>,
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
    c.points = q["indicators"]["quote"][0]["close"]
        .as_array()?
        .iter()
        .filter_map(number)
        .map(|v| v as f32)
        .collect();
    Some(c)
}
pub fn weather(city: &str, id: &str, v: &Value) -> Option<Card> {
    let d = &v["daily"];
    let t = &v["current"];
    let temp = number(&t["temperature_2m"])?;
    let code = t["weather_code"].as_i64()?;
    let condition = match code {
        0 => "Ясно",
        1..=3 => "Облачно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        71..=77 | 85 | 86 => "Снег",
        95.. => "Гроза",
        _ => "Дождь",
    };
    let mut c = Card::new(city, format!("{temp:.0}°  {condition}"));
    let minutes = |v: &Value| {
        let t = v.as_str()?.get(11..16)?;
        let (h, m) = t.split_once(':')?;
        Some(h.parse::<u16>().ok()?.min(23) * 60 + m.parse::<u16>().ok()?.min(59))
    };
    c.sun = minutes(&d["sunrise"][0])
        .zip(minutes(&d["sunset"][0]))
        .map(|(a, b)| [a, b]);
    for i in 0..4 {
        let hi = number(&d["temperature_2m_max"][i])?;
        let lo = number(&d["temperature_2m_min"][i])?;
        c.rows.push(format!(
            "{}     {lo:.0}° … {hi:.0}°",
            d["time"][i].as_str()?
        ));
    }
    match id {
        "Weather Details" => {
            c.value = format!(
                "{:.1} км/ч  {:.1} мм",
                number(&t["wind_speed_10m"])?,
                number(&t["precipitation"])?
            );
        }
        "Sunrise & Sunset" => {
            c.value = format!(
                "{}   {}",
                d["sunrise"][0].as_str()?.get(11..16)?,
                d["sunset"][0].as_str()?.get(11..16)?
            );
        }
        "Today & Forecast" => {
            c.value = (0..4)
                .map(|i| Some(format!("{:.0}°", number(&d["temperature_2m_max"][i])?)))
                .collect::<Option<Vec<_>>>()?
                .join("  ");
        }
        "Hourly" => {
            c.rows.clear();
            let hour: usize = t["time"].as_str()?.get(11..13)?.parse().ok()?;
            for i in hour..hour + 6 {
                let n = number(&v["hourly"]["temperature_2m"][i])?;
                c.points.push(n as _);
                c.rows.push(format!(
                    "{}    {n:.0}°",
                    v["hourly"]["time"][i].as_str()?.get(11..16)?
                ));
            }
            c.value = c
                .points
                .iter()
                .map(|t| format!("{t:.0}°"))
                .collect::<Vec<_>>()
                .join(" ");
        }
        "Today" | "Clock & Weather" | "7 Days" => {
            c.value = format!("{temp:.0}°");
        }
        _ => {}
    }
    Some(c)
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
    fn stock() {
        let c=quote("X",&json!({"chart":{"result":[{"meta":{"regularMarketPrice":9,"chartPreviousClose":10},"indicators":{"quote":[{"close":[11,null,9]}]}}]}})).unwrap();
        assert_eq!(c.value, "9.00");
        assert!(c.title.contains("-10.00%"));
        assert_eq!(c.points, [11., 9.]);
    }
    #[test]
    fn forecast() {
        let data = json!({"daily":{"time":["a","b","c","d"],"temperature_2m_max":[12,10,9,8],"temperature_2m_min":[1,3,2,0],"sunrise":["2026-01-01T06:05"],"sunset":["2026-01-01T19:50"]},"current":{"temperature_2m":9,"weather_code":3}});
        assert_eq!(
            weather("City", "Sunrise & Sunset", &data).unwrap().value,
            "06:05   19:50"
        );
        assert!(weather("City", "Hourly", &data).is_none());
    }
}
