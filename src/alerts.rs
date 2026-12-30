//! Threshold state machine. Only the two latches survive a restart.
use batuss::{Battery, Level};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Rules {
    pub enabled: bool,
    pub low: Option<u8>,
    pub critical: Option<u8>,
    pub sound: bool,
    pub volume: u8,
    pub minutes: u16,
    pub reminders: u8,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            enabled: true,
            low: Some(20),
            critical: Some(5),
            sound: false,
            volume: 40,
            minutes: 30,
            reminders: 0,
        }
    }
}
impl Rules {
    pub fn valid(self) -> bool {
        self.low.is_none_or(|v| v <= 100)
            && self.critical.is_none_or(|v| v <= 100)
            && !matches!((self.low,self.critical),(Some(a),Some(b)) if a<=b)
            && [15, 30, 60, 120].contains(&self.minutes)
            && self.reminders <= 3
            && self.volume <= 100
    }
    pub fn active(self) -> bool {
        self.enabled && (self.low.is_some() || self.critical.is_some()) && self.valid()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Low,
    Critical,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub handled: [bool; 2],
    #[serde(skip)]
    baseline: Option<Kind>,
    #[serde(skip)]
    recovered: [bool; 2],
    #[serde(skip)]
    reminder: Option<(Instant, usize, u8)>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Percent,
    Level,
    Scale(u32),
}
impl State {
    pub fn interrupt(&mut self) {
        self.recovered = [false; 2];
        self.reminder = None;
        self.baseline = None;
    }
    pub fn observe(&mut self, r: Rules, b: Option<Battery>, now: Instant) -> Option<Notice> {
        if !r.active() {
            self.interrupt();
            return None;
        }
        let (kind, value, limits, max, margin) = match b {
            Some(Battery::Percent(n @ 0..=100)) => (
                Kind::Percent,
                n as u32,
                [r.low.map(u32::from), r.critical.map(u32::from)],
                100,
                5,
            ),
            Some(Battery::Level(l)) => {
                let n = match l {
                    Level::Critical | Level::Empty => 0,
                    Level::Low => 1,
                    _ => 2,
                };
                (
                    Kind::Level,
                    n,
                    [r.low.map(|_| 1), r.critical.map(|_| 0)],
                    2,
                    1,
                )
            }
            Some(Battery::Scale { step, maximum }) if maximum > 0 && step <= maximum => (
                Kind::Scale(maximum),
                step,
                [
                    r.low.filter(|_| maximum >= 2).map(|_| 1),
                    r.critical.map(|_| 0),
                ],
                maximum,
                1,
            ),
            _ => {
                self.interrupt();
                return None;
            }
        };
        let first = self.baseline != Some(kind);
        if first {
            self.interrupt();
            self.baseline = Some(kind);
        }
        let mut crossed = None;
        for (i, limit) in limits.into_iter().enumerate() {
            let Some(limit) = limit else { continue };
            if value <= limit {
                if !first && !self.handled[i] {
                    crossed = Some(i);
                }
                self.handled[i] = true;
                self.recovered[i] = false;
            } else {
                if self.reminder.is_some_and(|(_, idx, _)| idx == i) {
                    self.reminder = None;
                }
                let high = value >= (limit + margin).min(max);
                if high && self.recovered[i] {
                    self.handled[i] = false;
                }
                self.recovered[i] = high && self.handled[i];
            }
        }
        let interval = Duration::from_secs(u64::from(r.minutes) * 60);
        let i = if let Some(i) = crossed {
            self.reminder = (r.reminders > 0).then_some((now + interval, i, r.reminders));
            i
        } else {
            let (deadline, i, left) = self.reminder?;
            if now < deadline {
                return None;
            }
            self.reminder = (left > 1).then_some((now + interval, i, left - 1));
            i
        };
        Some(if i == 1 {
            Notice::Critical
        } else {
            Notice::Low
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sequence(values: &[u8]) -> Vec<Notice> {
        let mut state = State::default();
        values
            .iter()
            .filter_map(|&v| {
                state.observe(Rules::default(), Some(Battery::Percent(v)), Instant::now())
            })
            .collect()
    }
    #[test]
    fn reference_sequences() {
        assert_eq!(
            sequence(&[25, 20, 19, 21, 20, 80, 80, 20]),
            [Notice::Low, Notice::Low]
        );
        assert_eq!(sequence(&[25, 4, 4]), [Notice::Critical]);
        assert_eq!(sequence(&[4, 10, 20, 19]), []);
        assert_eq!(sequence(&[25, 20, 80, 20]), [Notice::Low]);
    }
    #[test]
    fn restart_keeps_latches_only() {
        let mut s = State::default();
        let r = Rules::default();
        let now = Instant::now();
        for n in [30, 19] {
            s.observe(r, Some(Battery::Percent(n)), now);
        }
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(json, r#"{"handled":[true,false]}"#);
        let mut restored: State = serde_json::from_str(&json).unwrap();
        for n in [18, 21, 20] {
            assert_eq!(restored.observe(r, Some(Battery::Percent(n)), now), None);
        }
        assert_eq!(
            restored.observe(r, Some(Battery::Percent(5)), now),
            Some(Notice::Critical)
        );
    }
    #[test]
    fn native_levels_and_steps() {
        let mut s = State::default();
        let r = Rules::default();
        let t = Instant::now();
        assert_eq!(s.observe(r, Some(Battery::Level(Level::Full)), t), None);
        assert_eq!(
            s.observe(r, Some(Battery::Level(Level::Low)), t),
            Some(Notice::Low)
        );
        assert_eq!(
            s.observe(r, Some(Battery::Level(Level::Empty)), t),
            Some(Notice::Critical)
        );
        let mut s = State::default();
        assert_eq!(
            s.observe(
                r,
                Some(Battery::Scale {
                    step: 3,
                    maximum: 4
                }),
                t
            ),
            None
        );
        assert_eq!(
            s.observe(
                r,
                Some(Battery::Scale {
                    step: 0,
                    maximum: 4
                }),
                t
            ),
            Some(Notice::Critical)
        );
    }
    #[test]
    fn bounded_reminders_and_interruptions() {
        let now = Instant::now();
        let mut s = State::default();
        let r = Rules {
            reminders: 1,
            ..Default::default()
        };
        for (n, secs, expected) in [
            (50, 0, None),
            (15, 1, Some(Notice::Low)),
            (15, 100, None),
            (15, 1801, Some(Notice::Low)),
            (15, 4000, None),
            (4, 4100, Some(Notice::Critical)),
        ] {
            assert_eq!(
                s.observe(
                    r,
                    Some(Battery::Percent(n)),
                    now + Duration::from_secs(secs)
                ),
                expected
            );
        }
        s.interrupt();
        assert_eq!(
            s.observe(
                r,
                Some(Battery::Percent(3)),
                now + Duration::from_secs(9000)
            ),
            None
        );
    }
    #[test]
    fn invalid_thresholds_and_missing_values() {
        let mut s = State::default();
        let r = Rules {
            critical: Some(20),
            ..Default::default()
        };
        assert!(!r.valid());
        for b in [
            Some(Battery::Percent(80)),
            Some(Battery::Unavailable),
            Some(Battery::Percent(0)),
            None,
            Some(Battery::Invalid(255)),
        ] {
            assert_eq!(s.observe(Rules::default(), b, Instant::now()), None);
        }
    }
}
#[test]
fn reminders_stop_on_recovery_and_never_repeat_after_limit() {
    let r = Rules {
        reminders: 1,
        ..Default::default()
    };
    let now = Instant::now();
    for recovery in [
        Some(Battery::Percent(22)),
        None,
        Some(Battery::Unavailable),
        Some(Battery::Invalid(200)),
    ] {
        let mut state = State::default();
        state.observe(r, Some(Battery::Percent(50)), now);
        assert_eq!(
            state.observe(r, Some(Battery::Percent(15)), now),
            Some(Notice::Low)
        );
        state.observe(r, recovery, now);
        assert_eq!(
            state.observe(
                r,
                Some(Battery::Percent(15)),
                now + Duration::from_secs(4000)
            ),
            None
        );
    }
}
#[test]
fn threshold_and_margin_boundaries() {
    let mut state = State::default();
    let r = Rules {
        low: Some(98),
        critical: Some(0),
        ..Default::default()
    };
    let v: Vec<_> = [100, 98, 100, 100, 97, 0]
        .into_iter()
        .filter_map(|n| state.observe(r, Some(Battery::Percent(n)), Instant::now()))
        .collect();
    assert_eq!(v, [Notice::Low, Notice::Low, Notice::Critical]);
}
