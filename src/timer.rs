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
    pub fn remaining(&self, now: u64, limit: u64) -> u64 {
        limit.saturating_sub(self.elapsed(now))
    }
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
