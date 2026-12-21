use crate::feeds::Card;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use std::collections::BTreeMap;

fn amount(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn decimal(v: &Value) -> Option<i64> {
    let (a, b) = v.as_str()?.split_once('.')?;
    if a.is_empty() || b.len() != 2 || !a.bytes().chain(b.bytes()).all(|x| x.is_ascii_digit()) {
        return None;
    }
    format!("{a}{b}").parse().ok()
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
fn money(n: i64, cur: &str) -> String {
    let sign = if n < 0 { "−" } else { "" };
    let n = n.unsigned_abs();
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
        format!("{sign}{n} {cur}")
    } else if matches!(cur, "BHD" | "KWD" | "OMR" | "JOD" | "TND") {
        format!("{sign}{}.{:03} {cur}", n / 1000, n % 1000)
    } else {
        format!("{sign}{}.{:02} {cur}", n / 100, n % 100)
    }
}
pub fn summarize(provider: &str, doc: &Value, today: NaiveDate) -> Result<Card, String> {
    let service = provider.trim_end_matches(" Chart");
    let (list_key, time_key, cur_key) = match service {
        "Stripe" => ("data", "created", "currency"),
        "Polar" => ("items", "created_at", "currency"),
        "Dodo" | "Dodo Payments" => ("items", "created_at", "currency"),
        "Paddle" => ("data", "created_at", "currency_code"),
        "Shopify" => ("orders", "created_at", "currency"),
        "Lemon Squeezy" => ("data", "created_at", "currency"),
        "Gumroad" => ("sales", "created_at", "currency"),
        _ => return Err("Нет обработчика".into()),
    };
    let invalid = "Неполные данные";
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
                decimal(&r["current_subtotal_price"])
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
        *a = a.checked_add(n).ok_or("Сумма за пределами диапазона")?;
    }
    let more = doc["has_more"] == true
        || doc["meta"]["pagination"]["has_more"] == true
        || doc["pagination"]["max_page"].as_u64().unwrap_or(1) > 1
        || doc["links"]["next"].is_string()
        || doc["next_page_url"].is_string()
        || list.len() >= 100;
    let label = if more {
        "часть данных"
    } else {
        "30 дн."
    };
    let mut card = Card::new(&format!("{service} • {label}"), "Нет продаж");
    for (i, (currency, days)) in totals.iter().enumerate() {
        let sum = days
            .iter()
            .try_fold(0i64, |a, b| a.checked_add(*b))
            .ok_or(invalid)?;
        let value = money(sum, currency);
        card.rows.push(format!("{label}    {value}"));
        if i == 0 {
            card.value = value;
            card.points = days[16..].iter().map(|n| *n as f32).collect();
        }
    }
    if more {
        card.rows
            .push("Показана первая страница ответа API.".into());
    }
    if matches!(service, "Dodo" | "Dodo Payments") {
        card.rows
            .push("Сумма успешных платежей до возвратов и комиссий.".into());
    }
    Ok(card)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn accounts() {
        let d = "2026-12-01".parse().unwrap();
        let row = |n: i64, c: &str, t: &str, at: &str| json!({"net":n,"currency":c,"reporting_category":t,"created":at});
        let now = "2026-12-01T00:00:00Z";
        let r=summarize("Stripe Chart",&json!({"data":[row(1250,"usd","charge",now),row(-101,"usd","refund",now),row(-1200,"usd","payout",now),row(45,"jpy","charge",now),row(55,"usd","charge","2026-11-01T12:00:00Z")]}),d).unwrap();
        assert_eq!(r.rows, ["30 дн.    45 JPY", "30 дн.    11.49 USD"]);
        assert_eq!(r.points.len(), 14);
    }
    #[test]
    fn exact_decimals() {
        assert_eq!(decimal(&json!("2.05")), Some(205));
        assert_eq!(decimal(&json!("0.005")), None);
        assert_eq!(money(-7, "USD"), "−0.07 USD");
    }
    #[test]
    fn reject_missing() {
        assert!(summarize("Stripe", &json!({"data":[{}]}), Utc::now().date_naive()).is_err());
    }
}
