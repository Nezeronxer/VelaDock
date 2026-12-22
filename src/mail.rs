//! Gmail metadata only. A page and its search terms live for the duration of the open card.
use crate::i18n::tr;
use chrono::{DateTime, Local};
use serde_json::Value;

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Folder {
    #[default]
    Inbox,
    Unread,
    Starred,
}

#[derive(Default)]
pub struct Page {
    pub items: Vec<Letter>,
    pub next: Option<String>,
}
pub struct Letter {
    pub id: String,
    pub sender: String,
    pub title: String,
    pub when: String,
    pub unread: bool,
    pub starred: bool,
}

const SIZE: usize = 8;

pub fn count(unread: u64) -> String {
    match unread {
        0..=9999 => unread.to_string(),
        10000..=999999 => format!("{}k", unread / 1000),
        _ => format!("{}M", unread / 1_000_000),
    }
}

fn header(doc: &Value, name: &str) -> String {
    let value = doc["payload"]["headers"]
        .as_array()
        .and_then(|items| {
            items.iter().find(|item| {
                item["name"]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
            })
        })
        .and_then(|h| h["value"].as_str())
        .unwrap_or("");
    let raw = format!("{name}: {}", value.chars().take(4096).collect::<String>());
    let text = mailparse::parse_header(raw.as_bytes())
        .map(|(h, _)| h.get_value())
        .unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn page(
    folder: Folder,
    query: &str,
    cursor: Option<&str>,
    mut get: impl FnMut(&str) -> Result<Value, String>,
) -> Result<Page, String> {
    let mut args = url::form_urlencoded::Serializer::new(String::new());
    args.append_pair("maxResults", &SIZE.to_string());
    args.append_pair("fields", "nextPageToken,messages(id)");
    args.append_pair(
        "labelIds",
        if folder == Folder::Starred {
            "STARRED"
        } else {
            "INBOX"
        },
    );
    if folder == Folder::Unread {
        args.append_pair("labelIds", "UNREAD");
    }
    if let Some(v) = cursor {
        args.append_pair("pageToken", v);
    }
    if !query.trim().is_empty() {
        args.append_pair("q", query.trim());
    }
    let doc = get(&format!("messages?{}", args.finish()))?;
    if !doc.is_object() || doc.get("messages").is_some_and(|v| !v.is_array()) {
        return Err(tr("Нет списка писем").into());
    }
    let mut result = Page {
        next: doc["nextPageToken"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 2048)
            .map(String::from),
        items: Vec::new(),
    };
    for row in doc["messages"].as_array().into_iter().flatten().take(SIZE) {
        let id = row["id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or(tr("Некорректный ID письма"))?;
        let data = get(&format!(
            "messages/{id}?format=metadata&metadataHeaders=Subject&metadataHeaders=From&fields=id,internalDate,labelIds,payload(headers)"
        ))?;
        if data["id"] != id {
            return Err(tr("Ответ не совпал с выбранным письмом").into());
        }
        let labels = |key: &str| {
            data["labelIds"]
                .as_array()
                .is_some_and(|v| v.iter().any(|l| l == key))
        };
        let when = data["internalDate"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .and_then(DateTime::from_timestamp_millis)
            .map(|d| d.with_timezone(&Local).format("%d.%m %H:%M").to_string())
            .unwrap_or_default();
        result.items.push(Letter {
            id: id.into(),
            sender: header(&data, "From"),
            title: header(&data, "Subject"),
            when,
            unread: labels("UNREAD"),
            starred: labels("STARRED"),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn read_page_uses_only_selected_headers() {
        let page = page(Folder::Unread, "a+b &xyz", Some("p+1"), |path| {
            if path.starts_with("messages?") {
                assert!(path.contains("labelIds=INBOX&labelIds=UNREAD"));
                assert!(path.contains("q=a%2Bb+%26xyz"));
                assert!(path.contains("pageToken=p%2B1"));
                return Ok(json!({"messages":[{"id":"aa12"}],"nextPageToken":"next"}));
            }
            assert!(path.starts_with(
                "messages/aa12?format=metadata&metadataHeaders=Subject&metadataHeaders=From"
            ));
            Ok(
                json!({"id":"aa12","labelIds":["UNREAD","STARRED"],"internalDate":"1767225600000",
                "payload":{"headers":[{"name":"FROM","value":"Test <example@example.com>"},
                {"name":"subject","value":"=?UTF-8?B?0J/RgNC40LLQtdGC?="}]}}),
            )
        })
        .unwrap();
        let row = &page.items[0];
        assert!(row.unread && row.starred && !row.when.is_empty());
        assert_eq!(row.title, "Привет");
        assert!(row.sender.contains("example@example.com"));
        assert_eq!(page.next.as_deref(), Some("next"));
        assert_eq!(count(12323), "12k");
        assert_eq!(count(99), "99");
    }

    #[test]
    fn reject_bad_paths_and_allow_empty_mailbox() {
        assert!(
            page(Folder::Inbox, "", None, |_| Ok(
                json!({"messages":[{"id":"../other"}]})
            ))
            .is_err()
        );
        let result = page(Folder::Starred, "", None, |s| {
            assert!(s.contains("labelIds=STARRED") && !s.contains("q="));
            Ok(json!({"resultSizeEstimate":0}))
        })
        .unwrap();
        assert!(result.items.is_empty() && result.next.is_none());
    }
}
