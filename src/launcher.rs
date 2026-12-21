use chrono::{DateTime, Local};

#[derive(Debug)]
pub struct Item {
    pub path: String,
    pub pinned: bool,
    pub windows: Vec<usize>,
}
/// Keep two different shortcuts to one executable, but give its live windows
/// to just one button. Inaccessible windows must never collapse into one.
pub fn group<'a>(
    pins: impl IntoIterator<Item = (&'a str, &'a str)>,
    apps: impl IntoIterator<Item = &'a str>,
) -> Vec<Item> {
    let mut targets = Vec::new();
    let mut items = Vec::new();
    for (path, target) in pins {
        targets.push(target);
        items.push(Item {
            path: path.to_owned(),
            pinned: true,
            windows: vec![],
        });
    }
    for (idx, path) in apps.into_iter().enumerate() {
        let hosted = path
            .rsplit('\\')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("ApplicationFrameHost.exe"));
        if !hosted
            && !path.is_empty()
            && let Some(i) = targets.iter().position(|s| s.eq_ignore_ascii_case(path))
        {
            items[i].windows.push(idx);
        } else {
            targets.push(path);
            items.push(Item {
                path: path.to_owned(),
                pinned: false,
                windows: vec![idx],
            });
        }
    }
    items
}

pub fn record(history: &mut Vec<(String, i64)>, path: Option<&str>, now: DateTime<Local>) {
    history.retain(|(app, ts)| {
        DateTime::from_timestamp(*ts, 0)
            .is_some_and(|t| t.with_timezone(&Local).date_naive() == now.date_naive())
            && !path.is_some_and(|p| p.eq_ignore_ascii_case(app))
    });
    if let Some(path) = path.filter(|p| !p.is_empty()) {
        history.insert(0, (path.into(), now.timestamp()));
    }
    history.truncate(64);
}

pub fn search_target(query: &str, is_directory: bool) -> Option<String> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    if is_directory {
        return Some(q.to_owned());
    }
    let mut url = url::Url::parse("https://www.google.com/search").ok()?;
    url.query_pairs_mut().append_pair("q", q);
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_match_pins_and_group() {
        let v = group(
            [("a.lnk", "A.exe"), ("b.lnk", "B.exe")],
            ["a.exe", "c.exe", "A.exe", "C.exe", "", ""],
        );
        assert_eq!(v.len(), 5);
        assert_eq!(v[0].windows, [0, 2]);
        assert!(v[1].windows.is_empty());
        assert_eq!(v[2].windows, [1, 3]);
        assert!(!v[2].pinned);
    }
    #[test]
    fn recent_today_only() {
        let mut v = vec![];
        let now = Local::now();
        record(&mut v, Some("a"), now - chrono::Duration::days(2));
        for s in ["B", "C", "b"] {
            record(&mut v, Some(s), now)
        }
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].0, "b");
        record(&mut v, None, now);
        assert_eq!(v.len(), 2);
    }
    #[test]
    fn query_not_command_line() {
        assert_eq!(
            search_target("a&b #", false).unwrap(),
            "https://www.google.com/search?q=a%26b+%23"
        );
        assert_eq!(search_target("  ", false), None);
        assert_eq!(
            search_target(r"C:\test folder", true).unwrap(),
            r"C:\test folder"
        );
    }
}
