use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const COLLECTIONS: &[(&str, &str)] = &[
    ("Новые", ""),
    ("Природа", "nature"),
    ("Пейзажи", "landscape"),
    ("Уют", "cozy"),
    ("Тёмные", "dark"),
    ("Градиенты", "gradient"),
    ("Авто", "cars"),
    ("macOS", "macos"),
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rotation {
    pub days: u8,
    pub last: Option<NaiveDate>,
    pub current: String,
    pub collection: Option<usize>,
    pub all: bool,
    pub folder: String,
}

impl Rotation {
    pub fn source(&self, today: NaiveDate) -> Option<usize> {
        self.collection.map(|i| {
            if self.all {
                let day = today.signed_duration_since(NaiveDate::default()).num_days();
                day.div_euclid(i64::from(self.days.max(1)))
                    .rem_euclid(COLLECTIONS.len() as i64) as usize
            } else {
                i
            }
        })
    }

    pub fn due(&self, today: NaiveDate) -> bool {
        matches!(self.days, 1 | 7)
            && self
                .last
                .is_some_and(|day| (today - day).num_days() >= i64::from(self.days))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Local(String),
    Web { id: String, extension: &'static str },
}

impl Item {
    pub fn file(&self, cache: &Path) -> PathBuf {
        match self {
            Self::Web { id, extension } => cache.join(format!("wallhaven-{id}.{extension}")),
            Self::Local(path) => path.into(),
        }
    }
}

pub fn query(index: usize, page: u16) -> Option<String> {
    let tag = COLLECTIONS.get(index)?.1;
    let sorting = if tag.is_empty() {
        "date_added"
    } else {
        "relevance"
    };
    Some(format!(
        "/api/v1/search?q={tag}&categories=100&purity=100&atleast=1920x1080&ratios=landscape&sorting={sorting}&page={}",
        page.clamp(1, 100)
    ))
}

pub fn pictures(doc: &Value) -> Vec<Item> {
    doc["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row["id"].as_str()?;
            if !(5..=12).contains(&id.len())
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                || row["purity"] != "sfw"
                || row["dimension_x"].as_u64()? <= row["dimension_y"].as_u64()?
                || row["file_size"].as_u64().unwrap_or(0) > 24 << 20
            {
                return None;
            }
            let extension = match row["file_type"].as_str()? {
                "image/jpeg" => "jpg",
                "image/png" => "png",
                _ => return None,
            };
            Some(Item::Web {
                id: id.to_owned(),
                extension,
            })
        })
        .take(24)
        .collect()
}

// Windows stores each stock collection one directory below Web\Wallpaper.
pub fn local(root: &Path, stock: bool) -> io::Result<Vec<Item>> {
    let mut files = vec![];
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if dir == root => return Err(e),
            Err(_) => continue,
        };
        for entry in entries.take(4096).flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if crate::storage::linked(&meta) {
                continue;
            }
            let path = entry.path();
            if stock && dir == root && meta.is_dir() && dirs.len() < 64 {
                dirs.push(path);
                continue;
            }
            if meta.is_file()
                && meta.len() <= 64 << 20
                && let Some(extension) = path.extension().and_then(|s| s.to_str())
                && matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "jpg" | "jpeg" | "png" | "bmp"
                )
                && let Some(name) = path.to_str()
            {
                files.push(name.to_owned());
                if files.len() == 256 {
                    break;
                }
            }
        }
        if files.len() == 256 {
            break;
        }
    }
    files.sort_unstable();
    Ok(files.into_iter().map(Item::Local).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn checked_landscape_ids_only() {
        let good = json!({"id":"zyxf21","dimension_x":1920,"dimension_y":1080,"file_type":"image/png","purity":"sfw","path":"https://example.invalid/not-trusted"});
        let mut doc = json!({"data":[good]});
        for (k, value) in [
            ("id", json!("../../x")),
            ("dimension_y", json!(1920)),
            ("purity", json!("unknown")),
            ("file_size", json!(99999999)),
            ("file_type", json!("image/svg+xml")),
        ] {
            let mut bad = good.clone();
            bad[k] = value;
            doc["data"].as_array_mut().unwrap().push(bad);
        }
        let all = pictures(&doc);
        assert_eq!(all.len(), 1);
        assert_eq!(
            all[0].file(Path::new("cache")),
            Path::new("cache").join("wallhaven-zyxf21.png")
        );
        assert!(query(100, 1).is_none());
        assert!(query(5, 0).unwrap().ends_with("page=1"));
    }
    #[test]
    fn rotation_uses_calendar_days_and_needs_opt_in() {
        let date = NaiveDate::from_ymd_opt(2024, 2, 28).unwrap();
        let mut cfg = Rotation {
            last: Some(date),
            ..Default::default()
        };
        assert!(!cfg.due(date + chrono::Duration::days(80)));
        cfg.days = 1;
        assert!(!cfg.due(date));
        assert!(cfg.due(date.succ_opt().unwrap()));
        cfg.days = 7;
        assert!(!cfg.due(date + chrono::Duration::days(6)));
        assert!(cfg.due(date + chrono::Duration::days(7)));
        cfg.all = true;
        assert_eq!(cfg.source(date), None);
        cfg.collection = Some(2);
        assert_ne!(
            cfg.source(date),
            cfg.source(date + chrono::Duration::days(7))
        );
        cfg.all = false;
        assert_eq!(cfg.source(date), Some(2));
    }
    #[test]
    fn only_windows_collections_descend_into_theme_folders() {
        let dir = std::env::temp_dir().join(format!("vela-wall-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("theme")).unwrap();
        for name in ["a.JPG", "b.mp3", "theme/p.png", "theme/x.exe"] {
            fs::write(dir.join(name), b"").unwrap();
        }
        assert_eq!(local(&dir, false).unwrap().len(), 1);
        assert_eq!(local(&dir, true).unwrap().len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }
}
