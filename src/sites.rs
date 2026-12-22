//! Screen Time counts only domain names. This module never performs a request.
use crate::{Day, Settings};
use chrono::{Duration, NaiveDate};
use std::collections::BTreeMap;

/// The native Edge title can include a zero-width space in its product name.
pub fn regular_window(title: &str, suffix: &str) -> bool {
    let clean = title.replace('\u{200b}', "");
    let lower = clean.to_lowercase();
    clean.ends_with(suffix)
        && !["inprivate", "private browsing", "приватн", "инкогнито"]
            .iter()
            .any(|s| lower.contains(s))
}

#[derive(Debug, PartialEq, Eq)]
pub struct Domain(String);

pub fn domain(address: &str) -> Option<Domain> {
    use url::{Host, Url};
    if address.is_empty() || address.len() > 8192 || address.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let Host::Domain(host) = url.host()? else {
        return None;
    };
    let host = host.trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.len() > 253
        || !host.contains('.')
        || host.split('.').any(|part| {
            part.is_empty()
                || part.len() > 63
                || part.starts_with('-')
                || part.ends_with('-')
                || !part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        || matches!(
            host.rsplit('.').next()?,
            "local" | "internal" | "localhost" | "lan" | "home" | "onion" | "invalid"
        )
    {
        return None;
    }
    Some(Domain(host.to_owned()))
}

impl Day {
    /// Site seconds are a breakdown of browser seconds, not extra activity.
    pub fn track_site(&mut self, host: Domain, seconds: u32) {
        if !(1..=5).contains(&seconds) {
            return;
        }
        let entry = self.sites.entry(host.0).or_default();
        *entry = entry.saturating_add(seconds);
    }
}

impl Settings {
    pub fn clear_sites(&mut self) {
        self.track_sites = false;
        for day in self.days.values_mut() {
            day.sites.clear();
        }
    }

    pub fn sites_from(&self, first: NaiveDate, weekly: bool) -> BTreeMap<&str, u64> {
        let mut result = BTreeMap::new();
        for i in 0..if weekly { 7 } else { 1 } {
            let Some(day) = self.days.get(&(first + Duration::days(i)).to_string()) else {
                continue;
            };
            for (site, seconds) in &day.sites {
                *result.entry(site.as_str()).or_default() += u64::from(*seconds);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_windows_titles_and_excludes_private_sessions() {
        assert!(regular_window(
            "Example - Profile 1 - Microsoft\u{200b} Edge",
            "Microsoft Edge"
        ));
        assert!(!regular_window(
            "Example - In\u{200b}Private - Microsoft\u{200b} Edge",
            "Microsoft Edge"
        ));
        assert!(regular_window(
            "Example — Mozilla Firefox",
            "Mozilla Firefox"
        ));
        assert!(!regular_window(
            "Example — Mozilla Firefox Private Browsing",
            "Mozilla Firefox"
        ));
        assert!(!regular_window(
            "Example — Приватный просмотр — Mozilla Firefox",
            "Mozilla Firefox"
        ));
    }
    #[test]
    fn only_a_domain_leaves_the_document() {
        for address in [
            "https://www.Example.org/a?q=private#section",
            "https://example.org:443/x",
            "HTTP://example.ORG./",
        ] {
            assert_eq!(domain(address), Some(Domain("example.org".into())));
        }
        for address in [
            "example.org",
            "https://example.invalid",
            "file:///C:/a.html",
            "edge://settings",
            "about:newtab",
            "ftp://example.com/",
            "what about example.org",
            "https://user:pass@example.org",
            "user@example.com",
            "127.0.0.1:80",
            "http://[::1]/",
            "printer.lan",
            "corp.internal",
            "local",
            "support.localhost",
            "http://a.onion/",
            "https://ab\nc.org",
            "data:text/plain,example.org",
            "//example.org",
        ] {
            assert_eq!(domain(address), None, "{address}");
        }
    }

    #[test]
    fn recording_is_opt_in_and_does_not_inflate_totals() {
        let mut cfg: Settings = serde_json::from_str("{}").unwrap();
        assert!(!cfg.track_sites);
        for date in ["2026-12-21", "2026-12-23", "2026-12-28"] {
            let day = cfg.days.entry(date.to_string()).or_default();
            day.track(10, "msedge.exe", 4);
            day.track_site(domain("https://example.org/?q=private").unwrap(), 4);
            day.track_site(domain("https://example.org").unwrap(), 120);
        }
        let start = "2026-12-21".parse().unwrap();
        assert_eq!(cfg.sites_from(start, false)["example.org"], 4);
        assert_eq!(cfg.sites_from(start, true)["example.org"], 8);
        assert_eq!(cfg.week(start).0.iter().sum::<u64>(), 8);
        assert!(!serde_json::to_string(&cfg).unwrap().contains("private"));
        cfg.track_sites = true;
        cfg.clear_sites();
        assert!(!cfg.track_sites);
        assert!(!serde_json::to_string(&cfg).unwrap().contains("example.org"));
        assert_eq!(cfg.week(start).1["msedge.exe"], 8);
    }
}
