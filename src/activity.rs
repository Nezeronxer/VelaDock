//! GitHub calendars. A public event feed cannot measure contributions or streaks.
use crate::feeds::Card;
use chrono::NaiveDate;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug)]
pub struct Activity {
    pub days: Vec<u32>,
    pub week: u64,
    pub streak: usize,
}

fn calendar(name: &str, counts: BTreeMap<NaiveDate, u32>) -> Option<Card> {
    let (&first, _) = counts.first_key_value()?;
    let (&last, &today) = counts.last_key_value()?;
    if (last - first).num_days() + 1 != counts.len() as i64 || counts.len() > 370 {
        return None;
    }
    let week = counts.values().rev().take(7).map(|v| u64::from(*v)).sum();
    let streak = counts
        .values()
        .rev()
        .skip(usize::from(today == 0))
        .take_while(|v| **v > 0)
        .count();
    let mut card = Card::new(
        name,
        crate::local_format!(
            "{today} за день • {week} за 7 дней",
            "{today} today • {week} in 7 days"
        ),
    );
    card.rows.push(crate::local_format!(
        "Серия   {streak} дн.    •    {last}",
        "Streak   {streak} d    •    {last}"
    ));
    for (date, n) in counts.iter().rev().take(7) {
        card.rows.push(format!("{date}    {n}"));
    }
    card.activity = Some(Activity {
        days: counts.into_values().collect(),
        week,
        streak,
    });
    Some(card)
}

pub fn graphql(name: &str, doc: &Value) -> Option<Card> {
    let mut counts = BTreeMap::new();
    let calendar = &doc["data"]["user"]["contributionsCollection"]["contributionCalendar"];
    for week in calendar["weeks"].as_array()? {
        for day in week["contributionDays"].as_array()? {
            counts.insert(
                day["date"].as_str()?.parse().ok()?,
                u32::try_from(day["contributionCount"].as_u64()?).ok()?,
            );
        }
    }
    self::calendar(name, counts)
}

pub fn public(name: &str, html: &str) -> Option<Card> {
    // shortcut: GitHub's public calendar HTML can change. Reject incomplete data and offer the GraphQL connection.
    fn attr<'a>(s: &'a str, key: &str) -> Option<&'a str> {
        Some(s.split_once(key)?.1.split_once('"')?.0)
    }
    let mut cells = HashMap::new();
    for cell in html.split("<td").skip(1) {
        let tag = cell.split_once('>')?.0;
        if let Some(date) = attr(tag, " data-date=\"") {
            let id = attr(tag, " id=\"")?;
            cells.insert(id, date.parse::<NaiveDate>().ok()?);
            if cells.len() > 370 {
                return None;
            }
        }
    }
    let mut counts = BTreeMap::new();
    for tooltip in html.split("<tool-tip").skip(1) {
        let (tag, label) = tooltip.split_once('>')?;
        let Some(date) = attr(tag, " for=\"").and_then(|id| cells.remove(id)) else {
            continue;
        };
        let n = match label.split_whitespace().next()? {
            "No" => 0,
            n => n.replace(',', "").parse().ok()?,
        };
        counts.insert(date, n);
    }
    if !cells.is_empty() {
        return None;
    }
    calendar(name, counts)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_handles_unordered_columns_and_unfinished_today() {
        let html = r#"<td data-date="2026-05-01" id="one"></td><td data-date="2026-05-02" id="two"></td><tool-tip for="two">No contributions on May 2nd.</tool-tip><tool-tip for="one">3 contributions on May 1st.</tool-tip>"#;
        let a = public("test", html).unwrap().activity.unwrap();
        assert_eq!((a.days, a.week, a.streak), (vec![3, 0], 3, 1));
        assert!(public("test", &html.replace("for=\"two\"", "for=\"missing\"")).is_none());
        let json = serde_json::json!({"data":{"user":{"contributionsCollection":{"contributionCalendar":{"weeks":[{"contributionDays":[{"date":"2026-05-01","contributionCount":0},{"date":"2026-05-02","contributionCount":2},{"date":"2026-05-03","contributionCount":1}]}]}}}}});
        let b = graphql("test", &json).unwrap().activity.unwrap();
        assert_eq!((b.week, b.streak), (3, 2));
    }
}
