use crate::i18n::tr;
use chrono::{DateTime, Local};

// "|" cannot occur in a Windows path.
pub const START: &str = "|start|";

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub path: String,
    pub pinned: bool,
    pub windows: Vec<usize>,
    pub ordinal: usize,
    pub members: Vec<Item>,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
#[serde(default)]
pub struct Options {
    pub keys: usize,
    pub windows_pins: bool,
    pub grouped: bool,
    pub cards: bool,
    pub icon_size: usize,
    pub indicator: usize,
    pub zoom: u8,
    pub speed: usize,
    pub order: Vec<String>,
    pub groups: Vec<Folder>,
    pub icons: std::collections::BTreeMap<String, String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            keys: 0,
            windows_pins: true,
            grouped: true,
            cards: true,
            icon_size: 1,
            indicator: 0,
            zoom: 75,
            speed: 1,
            order: vec![],
            groups: vec![],
            icons: Default::default(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Folder {
    pub name: String,
    pub paths: Vec<String>,
}
impl Item {
    pub fn key(&self) -> String {
        if self.path.is_empty() {
            format!(
                "|window:{}",
                self.windows.first().copied().unwrap_or_default()
            )
        } else if self.ordinal > 1 {
            format!("{}|{}", self.path, self.ordinal)
        } else {
            self.path.clone()
        }
    }
}
impl Options {
    pub fn arrange(&self, mut items: Vec<Item>) -> Vec<Item> {
        for folder in &self.groups {
            let mut members = vec![];
            for path in &folder.paths {
                if let Some(i) = items
                    .iter()
                    .position(|a| a.path == *path && a.members.is_empty())
                {
                    members.push(items.remove(i));
                }
            }
            if members.len() > 1 {
                items.push(Item {
                    path: members[0].path.clone(),
                    pinned: true,
                    members,
                    ..Default::default()
                });
            } else {
                items.append(&mut members);
            }
        }
        if !self.grouped {
            items = items
                .into_iter()
                .flat_map(|mut item| {
                    if item.windows.len() < 2 {
                        return vec![item];
                    }
                    let windows = std::mem::take(&mut item.windows);
                    windows
                        .into_iter()
                        .enumerate()
                        .map(|(i, idx)| Item {
                            path: item.path.clone(),
                            pinned: i == 0 && item.pinned,
                            ordinal: i + 1,
                            windows: vec![idx],
                            ..Default::default()
                        })
                        .collect()
                })
                .collect();
        }
        if !self.order.is_empty() {
            let order = self
                .order
                .iter()
                .enumerate()
                .map(|(i, p)| (p, i))
                .collect::<std::collections::HashMap<_, _>>();
            items.sort_by_cached_key(|a| order.get(&a.key()).copied().unwrap_or(usize::MAX));
        }
        items
    }
    pub fn start_slot(&self, items: &[Item], visible: bool) -> usize {
        if !visible {
            return usize::MAX;
        }
        let Some(pos) = self.order.iter().position(|k| k == START) else {
            return 0;
        };
        items
            .iter()
            .take_while(|item| self.order[..pos].contains(&item.key()))
            .count()
    }

    pub fn keys(&self, items: &[Item], visible: bool) -> Vec<String> {
        let mut keys = items.iter().map(Item::key).collect::<Vec<_>>();
        if visible {
            keys.insert(self.start_slot(items, visible), START.into());
        }
        keys
    }

    pub fn reorder(&mut self, mut keys: Vec<String>, from: usize, to: usize) {
        if from >= keys.len() || to >= keys.len() || from == to {
            return;
        }
        let value = keys.remove(from);
        keys.insert(to, value);
        self.order = keys;
    }
    pub fn collect(&mut self, from: &str, target: &str) {
        if from.is_empty() || target.is_empty() || from == target {
            return;
        }
        self.detach(from);
        if let Some(folder) = self
            .groups
            .iter_mut()
            .find(|g| g.paths.iter().any(|p| p == target))
        {
            folder.paths.push(from.into());
        } else {
            self.groups.push(Folder {
                name: tr("Приложения").into(),
                paths: vec![target.into(), from.into()],
            });
        }
    }
    pub fn detach(&mut self, path: &str) {
        for folder in &mut self.groups {
            folder.paths.retain(|p| p != path);
        }
        self.groups.retain(|folder| folder.paths.len() > 1);
    }
}

pub fn badge(title: &str) -> Option<&str> {
    let title = title.trim_start();
    let end = match title.as_bytes().first()? {
        b'(' => ')',
        b'[' => ']',
        _ => return None,
    };
    let (count, _) = title[1..].split_once(end)?;
    let n: u32 = count.parse().ok()?;
    (n > 0).then_some(if n > 99 { "99+" } else { count })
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
            ..Default::default()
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
                ..Default::default()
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
        assert_ne!(v[3].key(), v[4].key());
    }
    #[test]
    fn order_groups_and_badges() {
        let raw = group([("a", "a"), ("b", "b")], ["a", "b", "a", "c"]);
        let mut o = Options {
            grouped: false,
            ..Default::default()
        };
        let v = o.arrange(raw.clone());
        assert_eq!(
            v.iter().map(Item::key).collect::<Vec<_>>(),
            ["a", "a|2", "b", "c"]
        );
        o.reorder(o.keys(&v, false), 3, 0);
        let v = o.arrange(raw.clone());
        assert_eq!(v[0].path, "c");
        assert_eq!(v[2].windows, [2]);
        o.collect("b", "a");
        o.collect("c", "a");
        let v = o.arrange(raw.clone());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].members.len(), 3);
        o.detach("b");
        assert_eq!(o.arrange(raw.clone()).len(), 2);
        o.detach("a");
        assert!(o.groups.is_empty());
        assert_eq!(o.arrange(raw).len(), 4);
        assert_eq!(badge("  (300) Inbox"), Some("99+"));
        assert_eq!(badge("[17] Messenger"), Some("17"));
        assert_eq!(badge("(0) Open"), None);
        assert_eq!(badge("Document (2)"), None);
    }
    #[test]
    fn move_start_and_pin_between_apps() {
        let mut o = Options::default();
        let items = group([("a", "a"), ("b", "b")], ["c"]);
        o.reorder(o.keys(&items, true), 0, 2);
        assert_eq!(o.keys(&items, true), ["a", "b", START, "c"]);
        o.reorder(o.keys(&items, true), 3, 1);
        let v = o.arrange(items);
        assert_eq!(o.keys(&v, true), ["a", "c", "b", START]);
        assert_eq!(o.keys(&v, false), ["a", "c", "b"]);
        assert_eq!(o.keys(&v[..1], true), ["a", START]);
        o.reorder(o.keys(&v, true), 3, 2);
        assert_eq!(o.keys(&v[1..], true), ["c", START, "b"]);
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
