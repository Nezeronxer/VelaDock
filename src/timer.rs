use crate::Settings;
use crate::i18n::tr;
use chrono::{Datelike, NaiveDate, NaiveDateTime};

#[derive(Default, Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Todo {
    pub done: bool,
    pub title: String,
    #[serde(default)]
    completed_on: Option<NaiveDate>,
    #[serde(default)]
    pub due: Option<NaiveDateTime>,
}
impl Todo {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Default::default()
        }
    }
}

impl Settings {
    pub fn set_done(&mut self, i: usize, done: bool, date: NaiveDate) {
        let Some(task) = self.todos.get_mut(i) else {
            return;
        };
        if task.done == done {
            return;
        }
        task.done = done;
        if done {
            task.completed_on = Some(date);
            task.due = None;
            let n = &mut self.days.entry(date.to_string()).or_default().completed;
            *n = n.saturating_add(1);
        } else if let Some(d) = task.completed_on.take()
            && let Some(day) = self.days.get_mut(&d.to_string())
        {
            day.completed = day.completed.saturating_sub(1);
        }
    }
    pub fn streak(&self, date: NaiveDate) -> (u64, [u64; 7]) {
        let count = |d: NaiveDate| {
            self.days
                .get(&d.to_string())
                .map_or(0, |d| d.completed as u64)
        };
        let monday = date - chrono::Duration::days(date.weekday().num_days_from_monday().into());
        let week = std::array::from_fn(|i| count(monday + chrono::Duration::days(i as i64)));
        let mut day = date;
        if count(date) == 0 {
            day -= chrono::Duration::days(1);
        }
        let mut streak = 0;
        while count(day) > 0 {
            streak += 1;
            day -= chrono::Duration::days(1);
        }
        (streak, week)
    }
    pub fn save_preset(&mut self) {
        self.timer_presets.retain(|t| *t != self.timer);
        self.timer_presets.insert(0, self.timer);
        self.timer_presets.truncate(9);
    }
    pub fn silent(&self, hour: u8) -> bool {
        self.quiet_hours.is_some_and(|[start, end]| {
            if start <= end {
                (start..end).contains(&hour)
            } else {
                hour >= start || hour < end
            }
        })
    }
}

pub fn music_url(value: &str) -> Option<url::Url> {
    let url = url::Url::parse(value.trim()).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(
            url.domain()?,
            "youtube.com"
                | "www.youtube.com"
                | "youtu.be"
                | "music.youtube.com"
                | "open.spotify.com"
        )
    {
        return None;
    }
    Some(url)
}

pub const BREAKS: [&str; 3] = ["Время размяться", "Выпейте воды", "Проверьте осанку"];
#[derive(Default)]
pub struct Reminders([(u16, u64); 3]);
impl Reminders {
    pub fn tick(&mut self, now: u64, minutes: [u16; 3], mut notify: impl FnMut(&'static str)) {
        for (i, (was, next)) in self.0.iter_mut().enumerate() {
            if *was != minutes[i] {
                *was = minutes[i];
                *next = now + 60 * u64::from(*was);
            } else if *was != 0 && now >= *next {
                notify(tr(BREAKS[i]));
                *next = now + 60 * u64::from(*was);
            }
        }
    }
}

#[test]
fn tasks_streak_and_migration() {
    let mut c: Settings =
        serde_json::from_str(r#"{"todos":[[false,"test"],[true,"legacy"]]}"#).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
    let yesterday = today.pred_opt().unwrap();
    c.set_done(0, true, yesterday);
    c.set_done(0, true, yesterday);
    assert_eq!(c.streak(today), (1, [1, 0, 0, 0, 0, 0, 0]));
    c.set_done(1, false, today);
    c.set_done(1, true, today);
    assert_eq!(c.streak(today).0, 2);
    let mut again: Settings = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
    again.set_done(0, false, today);
    assert_eq!(again.streak(today), (1, [0, 1, 0, 0, 0, 0, 0]));
    again.todos.clear();
    assert_eq!(again.streak(today).0, 1);
}
#[test]
fn reminders_and_urls() {
    let mut r = Reminders::default();
    let mut v = vec![];
    for t in [12, 60, 72, 73, 683] {
        r.tick(t, [0, 1, 0], |s| v.push(s));
    }
    assert_eq!(v, [BREAKS[1], BREAKS[1]]);
    r.tick(690, [0; 3], |_| panic!());
    r.tick(800, [0; 3], |_| panic!());
    let c = Settings {
        quiet_hours: Some([22, 7]),
        ..Default::default()
    };
    assert!(c.silent(23) && c.silent(3) && !c.silent(12) && !c.silent(7));
    assert!(music_url("https://music.youtube.com/watch?v=sample").is_some());
    for v in [
        "https://youtube.com.bad.example/",
        "https://foo@youtube.com",
        "http://open.spotify.com",
        r"C:\local.exe",
    ] {
        assert!(music_url(v).is_none());
    }
}

#[derive(Debug, Default)]
pub struct Timer {
    start: Option<u64>,
    bank: u64,
    pub laps: Vec<u64>,
}

impl Timer {
    pub fn elapsed(&self, now: u64) -> u64 {
        self.bank
            .saturating_add(now.saturating_sub(self.start.unwrap_or(now)))
    }
    pub fn running(&self) -> bool {
        self.start.is_some()
    }
    pub fn toggle(&mut self, now: u64) {
        self.bank = self.elapsed(now);
        self.start = (!self.running()).then_some(now);
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn lap(&mut self, now: u64) {
        if self.running() {
            self.laps.push(self.elapsed(now));
        }
    }
    pub fn remaining_seconds(&self, ms: u64, seconds: u64) -> u64 {
        self.remaining(ms, seconds.saturating_mul(1000))
            .div_ceil(1000)
    }
    pub fn remaining(&self, now: u64, limit: u64) -> u64 {
        limit.saturating_sub(self.elapsed(now))
    }
}

pub fn stopwatch(ms: u64) -> String {
    format!("{}.{:02}", duration(ms / 1000), (ms % 1000) / 10)
}
#[derive(Default)]
pub struct Cycle(u8);
impl Cycle {
    pub fn resting(&self) -> bool {
        self.0 % 2 == 1
    }
    pub fn index(&self) -> u8 {
        self.0 / 2 + 1
    }
    pub fn next_phase(&mut self) {
        self.0 = (self.0 + 1) % 8;
    }
    pub fn seconds(&self, cfg: &crate::Settings) -> u64 {
        60 * if !self.resting() {
            cfg.focus
        } else if self.index() == 4 {
            cfg.long_rest
        } else {
            cfg.rest
        }
    }
}
#[test]
fn four_rounds_and_laps() {
    let cfg = crate::Settings::default();
    let mut cycle = Cycle::default();
    for i in 1..=4 {
        assert!(!cycle.resting());
        assert_eq!(cycle.index(), i);
        assert_eq!(cycle.seconds(&cfg), 1500);
        cycle.next_phase();
        assert!(cycle.resting());
        assert_eq!(cycle.seconds(&cfg), if i < 4 { 300 } else { 900 });
        cycle.next_phase();
    }
    assert_eq!(cycle.index(), 1);
    let mut t = Timer::default();
    t.toggle(711);
    assert_eq!(t.remaining_seconds(1710, 1), 1);
    assert_eq!(t.remaining_seconds(1711, 1), 0);
    assert_eq!(stopwatch(63579), "01:03.57");
}
pub fn duration(s: u64) -> String {
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

#[test]
fn paused_time_does_not_count() {
    let mut t = Timer::default();
    t.toggle(10);
    t.lap(15);
    t.toggle(20);
    assert_eq!(t.elapsed(100), 10);
    t.toggle(101);
    t.lap(103);
    assert_eq!(t.laps, [5, 12]);
    assert_eq!(t.remaining(106, 13), 0);
    t.reset();
    assert!(!t.running() && t.laps.is_empty());
    assert_eq!(duration(3661), "1:01:01");
}
