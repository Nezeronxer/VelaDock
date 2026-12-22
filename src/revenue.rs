use crate::feeds::Card;
use crate::i18n::tr;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use std::collections::BTreeMap;

fn amount(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn decimal(raw: &str, currency: &str) -> Option<i64> {
    fixed(raw, exponent(currency))
}
fn fixed(raw: &str, digits: usize) -> Option<i64> {
    let (whole, fraction) = raw.split_once(['.', ',']).unwrap_or((raw, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|c| c.is_ascii_digit())
        || fraction.as_bytes().iter().skip(digits).any(|&c| c != b'0')
    {
        return None;
    }
    let f = &fraction[..fraction.len().min(digits)];
    format!("{whole}{f:0<digits$}").parse().ok()
}
fn date(v: &Value) -> Option<NaiveDate> {
    if let Some(ts) = v.as_i64() {
        return Some(DateTime::from_timestamp(ts, 0)?.date_naive());
    }
    Some(
        DateTime::parse_from_rfc3339(v.as_str()?)
            .ok()?
            .with_timezone(&Utc)
            .date_naive(),
    )
}
fn exponent(cur: &str) -> usize {
    if matches!(
        cur,
        "JPY"
            | "KRW"
            | "VND"
            | "CLP"
            | "ISK"
            | "UGX"
            | "VUV"
            | "XPF"
            | "XOF"
            | "XAF"
            | "RWF"
            | "PYG"
            | "KMF"
            | "GNF"
            | "DJF"
            | "BIF"
    ) {
        0
    } else if matches!(cur, "BHD" | "KWD" | "OMR" | "JOD" | "TND" | "IQD" | "LYD") {
        3
    } else {
        2
    }
}
fn money(n: i64, cur: &str) -> String {
    let sign = if n < 0 { "−" } else { "" };
    let n = n.unsigned_abs();
    let precision = exponent(cur);
    let unit = 10u64.pow(precision as u32);
    if precision == 0 {
        format!("{sign}{n} {cur}")
    } else {
        format!("{sign}{}.{:0precision$} {cur}", n / unit, n % unit)
    }
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Spending(BTreeMap<String, Balance>);

#[derive(serde::Serialize, serde::Deserialize)]
struct Balance {
    day: NaiveDate,
    last: i64,
    days: [Option<i64>; 7],
}

impl Spending {
    pub fn observe(&mut self, doc: &Value, day: NaiveDate) -> Result<Card, String> {
        let invalid = tr("Некорректный баланс DeepSeek");
        let balances = doc["balance_infos"].as_array().ok_or(invalid)?;
        if !(1..=2).contains(&balances.len()) {
            return Err(invalid.into());
        }
        let mut card = Card::new("DeepSeek", "");
        let mut first = "";
        for info in balances {
            let cur = info["currency"].as_str().ok_or(invalid)?;
            let unit = match cur {
                "USD" => "$",
                "CNY" => "¥",
                _ => return Err(invalid.into()),
            };
            if cur == first {
                return Err(invalid.into());
            }
            let raw = info["total_balance"].as_str().ok_or(invalid)?;
            let n = if let Some(v) = raw.strip_prefix('-') {
                -fixed(v, 6).ok_or(invalid)?
            } else {
                fixed(raw, 6).ok_or(invalid)?
            };
            let observed = self.0.contains_key(cur);
            let b = self.0.entry(cur.into()).or_insert(Balance {
                day,
                last: n,
                days: [None; 7],
            });
            let gap = (day - b.day).num_days();
            // Only compare balances sampled on the same local day.
            if gap == 0 && observed {
                let drop = b.last.checked_sub(n).ok_or(invalid)?.max(0);
                b.days[6] = Some(b.days[6].unwrap_or(0).checked_add(drop).ok_or(invalid)?);
            } else if (1..7).contains(&gap) {
                b.days.rotate_left(gap as usize);
                b.days[(7 - gap as usize)..].fill(None);
            } else {
                b.days = [None; 7];
            }
            b.day = day;
            b.last = n;
            let display = |n: i64| {
                let sign = if n < 0 { "−" } else { "" };
                let n = n.unsigned_abs();
                let mut f = format!("{:06}", n % 1_000_000);
                while f.len() > 2 && f.ends_with('0') {
                    f.pop();
                }
                format!("{sign}{unit}{}.{f}", n / 1_000_000)
            };
            let estimate = |amount: Option<i64>| {
                amount.map_or_else(|| "—".into(), |x| format!("≈{}", display(x)))
            };
            let week = b
                .days
                .iter()
                .flatten()
                .copied()
                .try_fold(0i64, i64::checked_add)
                .ok_or(invalid)?;
            if first.is_empty() {
                card.value = format!("{} {cur}", display(n));
                first = cur;
            }
            card.rows.push(crate::local_format!(
                "Баланс    {}",
                "Balance    {}",
                display(n)
            ));
            card.rows.push(crate::local_format!(
                "Сегодня    {}",
                "Today    {}",
                estimate(b.days[6])
            ));
            card.rows.push(crate::local_format!(
                "7 дней    {}",
                "7 days    {}",
                estimate(b.days.iter().any(Option::is_some).then_some(week))
            ));
        }
        card.rows.push(tr("≈ Снижение баланса между замерами в пределах дня. Пополнения, перерывы и сгорание бонусов влияют на оценку.").into());
        Ok(card)
    }
}

pub const STORES: [&str; 7] = [
    "Stripe",
    "Polar",
    "Paddle",
    "Lemon Squeezy",
    "Dodo Payments",
    "Shopify",
    "Gumroad",
];
pub fn store(id: &str) -> Option<&'static str> {
    let name = if id == "Dodo Chart" {
        "Dodo Payments"
    } else {
        id.trim_end_matches(" Chart").trim_end_matches(" Overview")
    };
    STORES.into_iter().find(|s| *s == name)
}
#[derive(Default)]
pub struct Sales {
    days: BTreeMap<String, [i64; 30]>,
    incomplete: bool,
    notes: Vec<String>,
}
fn sum(days: &[i64]) -> Result<i64, String> {
    days.iter()
        .try_fold(0i64, |a, b| a.checked_add(*b))
        .ok_or_else(|| tr("Сумма за пределами диапазона").into())
}
pub fn parse(provider: &str, doc: &Value, today: NaiveDate) -> Result<Sales, String> {
    let service = store(provider).ok_or(tr("Нет обработчика"))?;
    let (list_key, time_key, cur_key) = match service {
        "Stripe" => ("data", "created", "currency"),
        "Polar" => ("items", "created_at", "currency"),
        "Dodo" | "Dodo Payments" => ("items", "created_at", "currency"),
        "Paddle" => ("data", "created_at", "currency_code"),
        "Shopify" => ("orders", "created_at", "currency"),
        "Lemon Squeezy" => ("data", "created_at", "currency"),
        "Gumroad" => ("sales", "created_at", "currency"),
        _ => return Err(tr("Нет обработчика").into()),
    };
    let invalid = tr("Неполные данные");
    let list = doc[list_key].as_array().ok_or(invalid)?;
    let mut totals = BTreeMap::<String, [i64; 30]>::new();
    for row in list {
        let r = if service == "Lemon Squeezy" {
            &row["attributes"]
        } else {
            row
        };
        let age = (today - date(&r[time_key]).ok_or(invalid)?).num_days();
        if !(0..30).contains(&age) {
            continue;
        }
        let cur = r[cur_key].as_str().ok_or(invalid)?.to_ascii_uppercase();
        if cur.len() != 3 || !cur.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(invalid.into());
        }
        let status = r["status"].as_str().unwrap_or("");
        let n = match service {
            "Stripe" => {
                if !matches!(
                    r["reporting_category"].as_str(),
                    Some("charge" | "refund" | "dispute" | "dispute_reversal" | "fee")
                ) {
                    continue;
                }
                amount(&r["net"])
            }
            "Polar" => {
                if r["paid"] != true
                    && !matches!(status, "paid" | "partially_refunded" | "refunded")
                {
                    continue;
                }
                amount(&r["net_amount"])
                    .and_then(|n| n.checked_sub(amount(&r["refunded_amount"]).unwrap_or_default()))
            }
            "Dodo" | "Dodo Payments" => {
                if status != "succeeded" {
                    continue;
                }
                amount(&r["total_amount"])
            }
            "Paddle" => {
                if status != "completed" {
                    continue;
                }
                amount(&r["details"]["totals"]["earnings"])
            }
            "Lemon Squeezy" => {
                if !matches!(status, "paid" | "partial_refund" | "refunded") {
                    continue;
                }
                amount(&r["subtotal"])
                    .and_then(|n| n.checked_sub(amount(&r["discount_total"]).unwrap_or(0)))
                    .and_then(|n| n.checked_sub(amount(&r["refunded_amount"]).unwrap_or(0)))
            }
            "Shopify" => {
                if !matches!(
                    r["financial_status"].as_str(),
                    Some("paid" | "partially_refunded")
                ) {
                    continue;
                }
                decimal(r["current_subtotal_price"].as_str().ok_or(invalid)?, &cur)
            }
            "Gumroad" => {
                if r["refunded"] == true || r["test"] == true {
                    continue;
                }
                amount(&r["price"])
                    .and_then(|v| v.checked_sub(amount(&r["gumroad_fee"]).unwrap_or(0)))
            }
            _ => None,
        }
        .ok_or(invalid)?;
        let a = &mut totals.entry(cur).or_insert([0; 30])[29 - age as usize];
        *a = a.checked_add(n).ok_or(tr("Сумма за пределами диапазона"))?;
    }
    let more = match service {
        "Stripe" => doc["has_more"].as_bool().unwrap_or(list.len() == 100),
        "Paddle" => doc["meta"]["pagination"]["has_more"]
            .as_bool()
            .unwrap_or(list.len() == 30),
        "Polar" => doc["pagination"]["max_page"].as_u64().unwrap_or(1) > 1,
        "Lemon Squeezy" => doc["links"]["next"].is_string(),
        "Gumroad" => doc["next_page_url"].is_string() || doc["next_page_key"].is_string(),
        _ => list.len() >= 100,
    };
    let mut notes = vec![];
    if service == "Dodo Payments" {
        notes.push(tr("Dodo • платежи до возвратов и комиссий.").into());
    }

    Ok(Sales {
        days: totals,
        incomplete: more,
        notes,
    })
}
pub fn pages(
    service: &str,
    date: NaiveDate,
    mut read: impl FnMut(u8, &str) -> Result<Value, String>,
) -> Result<Sales, String> {
    let key = match service {
        "Polar" | "Dodo Payments" => "items",
        "Shopify" => "orders",
        "Gumroad" => "sales",
        _ => "data",
    };
    let mut seen = std::collections::HashSet::new();
    let mut totals = Sales::default();
    let mut cursor = String::new();
    for page in 1..=10 {
        let mut doc = read(page, &cursor)?;
        let rows = doc[key].as_array_mut().ok_or(tr("Неполные данные"))?;
        let count = rows.len();
        let id = |item: &Value| {
            item["id"]
                .as_str()
                .or_else(|| item["payment_id"].as_str())
                .map(str::to_owned)
                .or_else(|| item["id"].as_u64().map(|n| n.to_string()))
        };
        let last = rows.last().and_then(id);
        rows.retain(|item| id(item).is_none_or(|i| seen.insert(i)));
        let repeat = count != rows.len();
        let batch = parse(service, &doc, date)?;
        totals.incomplete = false;
        totals.merge(batch)?;
        if repeat {
            totals.incomplete = true;
            break;
        }
        if !totals.incomplete || count == 0 {
            break;
        }
        cursor = match service {
            "Stripe" | "Paddle" => last.unwrap_or_default(),
            "Gumroad" => doc["next_page_key"].as_str().unwrap_or_default().into(),
            "Polar" if doc["pagination"]["max_page"].as_u64().unwrap_or(0) <= u64::from(page) => {
                totals.incomplete = false;
                break;
            }
            "Polar" | "Dodo Payments" | "Lemon Squeezy" => continue,
            _ => break,
        };
        if cursor.is_empty() {
            break;
        }
    }
    totals.notes.dedup();
    Ok(totals)
}
impl Sales {
    fn merge(&mut self, other: Self) -> Result<(), String> {
        self.incomplete |= other.incomplete;
        self.notes.extend(other.notes);
        for (currency, days) in other.days {
            for (total, n) in self
                .days
                .entry(currency)
                .or_insert([0; 30])
                .iter_mut()
                .zip(days)
            {
                *total = total
                    .checked_add(n)
                    .ok_or(tr("Сумма за пределами диапазона"))?;
            }
        }
        Ok(())
    }
    pub fn card(self, id: &str, goal: &str, currency: &str) -> Result<Card, String> {
        let service = store(id).unwrap_or(id);
        let week = id.ends_with(" Chart")
            && matches!(service, "Shopify" | "Lemon Squeezy" | "Gumroad" | "Paddle");
        let label = if self.incomplete {
            tr("часть данных")
        } else if week {
            tr("7 дн.")
        } else {
            tr("30 дн.")
        };
        let mut card = Card::new(&format!("{service} • {label}"), tr("Нет продаж"));
        let preferred = currency.trim().to_ascii_uppercase();
        let mut totals: Vec<_> = self.days.iter().collect();
        totals.sort_by_key(|(cur, _)| **cur != preferred);
        for (i, (cur, days)) in totals.into_iter().enumerate() {
            let value = money(sum(&days[if week { 23 } else { 0 }..])?, cur);
            if id == "Polar Overview" {
                card.rows.push(crate::local_format!(
                    "Сегодня    {}",
                    "Today    {}",
                    money(days[29], cur)
                ));
                card.rows.push(crate::local_format!(
                    "7 дн.    {}",
                    "7 d    {}",
                    money(sum(&days[23..])?, cur)
                ));
            }
            card.rows.push(format!("{label}    {value}"));
            if i == 0 {
                card.value = value;
                card.points = days[16..].iter().map(|v| *v as f32).collect();
            }
        }
        if !goal.trim().is_empty() && !self.incomplete {
            if let Some(target) = decimal(goal.trim(), &preferred).filter(|n| *n > 0)
                && preferred.len() == 3
                && preferred.bytes().all(|b| b.is_ascii_uppercase())
            {
                let days = self.days.get(&preferred).unwrap_or(&[0; 30]);
                let total = sum(days)?;
                let pct = 100. * total as f64 / target as f64;
                let pace = (sum(&days[23..])? as f64 / 7.).round() as i64;
                card.rows.push(crate::local_format!(
                    "Цель на 30 дней    {}    {pct:.1} %",
                    "30-day goal    {}    {pct:.1} %",
                    money(target, &preferred)
                ));
                card.rows.push(crate::local_format!(
                    "В среднем за последнюю неделю    {} в день",
                    "Last week’s average    {} per day",
                    money(pace, &preferred)
                ));
            } else {
                card.rows
                    .push(tr("Проверьте сумму цели и код валюты.").into());
            }
        }
        if self.incomplete && id != "Total Revenue" {
            card.rows.push(tr("Получены не все страницы.").into());
        }
        card.rows.extend(self.notes);
        Ok(card)
    }
}
pub fn total(
    cfg: &crate::Settings,
    mut read: impl FnMut(&str) -> Result<Sales, String>,
) -> Result<Card, String> {
    let mut combined = Sales::default();
    let mut loaded = 0;
    for name in STORES {
        if !cfg.stores.iter().any(|s| s == name) {
            continue;
        }
        match read(name) {
            Ok(sales) => {
                let mut detail = vec![];
                for (cur, days) in &sales.days {
                    detail.push(money(sum(days)?, cur));
                }
                if detail.is_empty() {
                    detail.push(tr("Нет продаж").into());
                }
                combined
                    .notes
                    .push(format!("{name}    {}", detail.join(" • ")));
                if sales.incomplete {
                    combined.notes.push(crate::local_format!(
                        "{name} • получены не все страницы.",
                        "{name} • some pages are missing."
                    ));
                }
                combined.merge(sales)?;
                loaded += 1;
            }
            Err(e) => {
                combined.notes.push(format!("{name} • {e}"));
                combined.incomplete = true;
            }
        }
    }
    if loaded == 0 && combined.notes.is_empty() {
        return Err(tr("Выберите магазины").into());
    }
    let mut card = combined.card("Total Revenue", &cfg.revenue_goal, &cfg.goal_currency)?;
    if loaded == 0 {
        card.value = tr("Нет данных").into();
    }
    Ok(card)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spending_uses_per_currency_observations_not_topups_or_overnight_gaps() {
        let mut s = Spending::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let doc = |usd: &str, cny: &str| {
            serde_json::json!({"balance_infos":[
                {"currency":"USD", "total_balance":usd},
                {"currency":"CNY", "total_balance":cny}
            ]})
        };
        let initial = s.observe(&doc("1", "5"), day).unwrap();
        assert_eq!(initial.rows[1], "Сегодня    —");
        let mut s: Spending = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        let c = s.observe(&doc("0.994999", "6"), day).unwrap();
        assert_eq!(c.rows[1], "Сегодня    ≈$0.005001");
        assert_eq!(c.rows[4], "Сегодня    ≈¥0.00");
        let tomorrow = day.succ_opt().unwrap();
        let c = s.observe(&doc("0", "5"), tomorrow).unwrap();
        assert_eq!(c.rows[1], "Сегодня    —");
        assert_eq!(c.rows[2], "7 дней    ≈$0.005001");
        let c = s.observe(&doc("-0.12", "4"), tomorrow).unwrap();
        assert_eq!(c.rows[0], "Баланс    −$0.12");
        assert_eq!(c.rows[2], "7 дней    ≈$0.125001");
        assert_eq!(c.rows[5], "7 дней    ≈¥1.00");
        let c = s
            .observe(&doc("34", "4"), tomorrow + chrono::Duration::days(7))
            .unwrap();
        assert_eq!(c.rows[2], "7 дней    —");
        for raw in ["--42", "NaN", "123.0000001", "99999999999999"] {
            assert!(s.observe(&doc(raw, "2"), day).is_err());
        }
    }

    use serde_json::json;
    #[test]
    fn accounts() {
        let d = "2026-12-01".parse().unwrap();
        let row = |n: i64, c: &str, t: &str, at: &str| json!({"net":n,"currency":c,"reporting_category":t,"created":at});
        let now = "2026-12-01T00:00:00Z";
        let r=parse("Stripe Chart",&json!({"data":[row(1250,"usd","charge",now),row(-101,"usd","refund",now),row(-1200,"usd","payout",now),row(45,"jpy","charge",now),row(55,"usd","charge","2026-11-01T12:00:00Z")]}),d).unwrap().card("Stripe Chart","","").unwrap();
        assert_eq!(r.rows, ["30 дн.    45 JPY", "30 дн.    11.49 USD"]);
        assert_eq!(r.points.len(), 14);
    }
    #[test]
    fn overview() {
        let data = json!({"items":[
            {"paid":true,"currency":"usd","created_at":"2026-12-07T13:00:00Z","net_amount":500},
            {"paid":true,"currency":"usd","created_at":"2026-12-05T13:00:00Z","net_amount":250},
            {"paid":true,"currency":"usd","created_at":"2026-11-30T13:00:00Z","net_amount":100}
        ]});
        let card = parse("Polar Overview", &data, "2026-12-07".parse().unwrap())
            .unwrap()
            .card("Polar Overview", "", "")
            .unwrap();
        assert_eq!(
            card.rows,
            [
                "Сегодня    5.00 USD",
                "7 дн.    7.50 USD",
                "30 дн.    8.50 USD"
            ]
        );
    }
    #[test]
    fn exact_decimals() {
        assert_eq!(decimal("2.05", "USD"), Some(205));
        assert_eq!(decimal("0.005", "USD"), None);
        assert_eq!(money(-7, "USD"), "−0.07 USD");
    }
    #[test]
    fn multiple_pages() {
        let date = "2026-12-01".parse().unwrap();
        let page = |id: &str, more| json!({"has_more":more,"data":[{"id":id,"currency":"usd","reporting_category":"charge","net":2500,"created":"2026-12-01T12:00:00Z"}]});
        let data = pages("Stripe", date, |i, cursor| match i {
            1 => Ok(page("1", true)),
            2 => {
                assert_eq!(cursor, "1");
                Ok(page("2", false))
            }
            _ => unreachable!(),
        })
        .unwrap();
        assert!(!data.incomplete);
        assert_eq!(data.days["USD"][29], 5000);
        let duplicate = pages("Stripe", date, |_, _| Ok(page("1", true))).unwrap();
        assert!(duplicate.incomplete);
        assert_eq!(duplicate.days["USD"][29], 2500);
    }
    #[test]
    fn rollup() {
        let d = "2026-12-01".parse().unwrap();
        let mut cfg = crate::Settings {
            stores: vec!["Stripe".into(), "Stripe".into(), "Shopify".into()],
            revenue_goal: "100".into(),
            ..Default::default()
        };
        let stripe = json!({"data":[{"created":"2026-12-01T12:00:00Z","currency":"usd","reporting_category":"charge","net":2500}]});
        let order = |c: &str, v: &str| json!({"created_at":"2026-11-02T18:00:00Z","currency":c,"financial_status":"paid","current_subtotal_price":v});
        let shop = json!({"orders":[order("USD","10.05"),order("JPY","600.00")]});
        let read = |s: &str| match s {
            "Stripe" => parse(s, &stripe, d),
            "Shopify" => parse(s, &shop, d),
            _ => Err("Offline".into()),
        };
        let card = total(&cfg, read).unwrap();
        assert_eq!(card.value, "35.05 USD");
        assert_eq!(card.points[13], 2500.);
        assert!(card.rows.iter().any(|s| s.ends_with("600 JPY")));
        assert!(card.rows.iter().any(|s| s.contains("Цель")));
        cfg.stores.push("Polar".into());
        let card = total(&cfg, read).unwrap();
        assert!(card.title.contains("часть данных"));
        assert!(!card.rows.iter().any(|s| s.contains("Цель")));
        assert!(card.rows.iter().any(|s| s.contains("Offline")));
        assert_eq!(decimal("0.005", "KWD"), Some(5));
        assert_eq!(decimal("123.1", "JPY"), None);
        assert_eq!(decimal("2,7", "EUR"), Some(270));
        assert_eq!(decimal("12345445678901234567890", "USD"), None);
        assert_eq!(store("Dodo Chart"), Some("Dodo Payments"));
        assert!(sum(&[i64::MAX, 1]).is_err());
    }
    #[test]
    fn provider_examples() {
        let now = "2026-12-01T12:30:00Z";
        let today = "2026-12-01".parse().unwrap();
        let values = [
            (
                "Polar",
                json!({"items":[{"paid":true,"created_at":now,"currency":"USD","net_amount":900,"refunded_amount":150}]}),
                "7.50 USD",
            ),
            (
                "Paddle",
                json!({"data":[{"status":"completed","created_at":now,"currency_code":"USD","details":{"totals":{"earnings":"500"}}}]}),
                "5.00 USD",
            ),
            (
                "Dodo Chart",
                json!({"items":[{"status":"succeeded","created_at":now,"currency":"EUR","total_amount":1999}]}),
                "19.99 EUR",
            ),
            (
                "Gumroad",
                json!({"sales":[{"price":350,"gumroad_fee":98,"currency":"gbp","created_at":now}]}),
                "2.52 GBP",
            ),
            (
                "Lemon Squeezy",
                json!({"data":[{"attributes":{"status":"paid","created_at":now,"currency":"USD","subtotal":495,"discount_total":95}}]}),
                "4.00 USD",
            ),
        ];
        for (id, doc, value) in values {
            assert_eq!(
                parse(id, &doc, today)
                    .unwrap()
                    .card(id, "", "")
                    .unwrap()
                    .value,
                value
            );
        }
    }
    #[test]
    fn reject_missing() {
        assert!(parse("Stripe", &json!({"data":[{}]}), Utc::now().date_naive()).is_err());
    }
}
