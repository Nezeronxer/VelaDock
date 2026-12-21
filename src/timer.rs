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
