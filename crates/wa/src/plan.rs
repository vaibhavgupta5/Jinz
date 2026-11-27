//! Pure rules for campaigns: pacing, retry timing, sending windows, error classes, and which
//! number sends next. No database in here, so every rule is easy to test.

use chrono::{DateTime, Datelike, Duration, NaiveTime, Utc};
use rand::Rng;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::SendError;

/// The server never sends faster than this, whatever the settings say.
pub const HARD_FLOOR_SECS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pacing {
    /// safe | batches | spread | quick | custom
    pub preset: String,
    pub per_message_secs: [u32; 2],
    /// After this many messages, wait `batch_gap_min` minutes.
    pub batch_size: Option<u32>,
    pub batch_gap_min: u32,
    /// Short rest every N messages.
    pub rest_every: Option<u32>,
    pub rest_secs: [u32; 2],
    /// "Spread" preset: finish over this many hours.
    pub spread_hours: Option<u32>,
}

impl Default for Pacing {
    fn default() -> Self {
        Pacing::preset("safe")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Safe,
    Faster,
    Risky,
}

impl Pacing {
    pub fn preset(name: &str) -> Pacing {
        let base = Pacing {
            preset: name.to_string(),
            per_message_secs: [20, 60],
            batch_size: None,
            batch_gap_min: 0,
            rest_every: Some(20),
            rest_secs: [120, 300],
            spread_hours: None,
        };
        match name {
            "batches" => Pacing {
                per_message_secs: [10, 30],
                batch_size: Some(100),
                batch_gap_min: 30,
                rest_every: None,
                ..base
            },
            "spread" => Pacing {
                spread_hours: Some(8),
                rest_every: None,
                ..base
            },
            "quick" => Pacing {
                per_message_secs: [5, 15],
                rest_every: Some(50),
                rest_secs: [60, 120],
                ..base
            },
            "custom" => base,
            _ => Pacing {
                preset: "safe".into(),
                ..base
            },
        }
    }

    /// Clamp to sane values. Anything faster than the floor is lifted to the floor.
    pub fn validated(mut self) -> Pacing {
        let [mut lo, mut hi] = self.per_message_secs;
        lo = lo.max(HARD_FLOOR_SECS);
        hi = hi.max(lo).min(3600);
        self.per_message_secs = [lo, hi];
        let [mut rl, mut rh] = self.rest_secs;
        rl = rl.min(3600);
        rh = rh.max(rl).min(3600);
        self.rest_secs = [rl, rh];
        self.batch_size = self.batch_size.filter(|b| *b >= 1).map(|b| b.min(100_000));
        self.batch_gap_min = self.batch_gap_min.min(24 * 60);
        self.rest_every = self.rest_every.filter(|r| *r >= 1);
        self.spread_hours = self.spread_hours.filter(|h| (1..=72).contains(h));
        self
    }

    /// How likely WhatsApp is to flag this pace. Drives the warning the user sees.
    pub fn risk(&self) -> Risk {
        let [lo, _] = self.per_message_secs;
        if lo < 8 && self.batch_size.is_none() && self.rest_every.is_none_or(|r| r > 50) {
            Risk::Risky
        } else if lo < 20 && self.batch_size.is_none() && self.spread_hours.is_none() {
            Risk::Faster
        } else {
            Risk::Safe
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacingState {
    pub sent_in_batch: u32,
    pub since_rest: u32,
}

/// How long to wait after a successful send. Updates the counters.
pub fn next_gap(
    p: &Pacing,
    st: &mut PacingState,
    total_recipients: u32,
    rng: &mut impl Rng,
) -> Duration {
    st.sent_in_batch += 1;
    st.since_rest += 1;
    if let Some(b) = p.batch_size {
        if st.sent_in_batch >= b {
            st.sent_in_batch = 0;
            st.since_rest = 0;
            return Duration::minutes(p.batch_gap_min as i64);
        }
    }
    if let Some(n) = p.rest_every {
        if st.since_rest >= n {
            st.since_rest = 0;
            let [lo, hi] = p.rest_secs;
            return Duration::seconds(rng.gen_range(lo..=hi.max(lo)) as i64);
        }
    }
    let [lo, hi] = p.per_message_secs;
    let mut secs = rng.gen_range(lo..=hi.max(lo));
    if let (Some(h), true) = (p.spread_hours, total_recipients > 0) {
        let even = (h as f64 * 3600.0 / total_recipients as f64).round() as u32;
        let jitter = rng.gen_range(0.7..1.3);
        secs = ((even as f64 * jitter) as u32).max(lo);
    }
    Duration::seconds(secs.max(HARD_FLOOR_SECS) as i64)
}

// ---------------------------------------------------------------- retries

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetryPolicy {
    /// "auto" retries for you; "manual" leaves failures for a person to retry.
    pub mode: String,
    /// Extra tries after the first.
    pub max_attempts: u32,
    pub delays_min: Vec<u32>,
    /// Each delay grows by a random 0 to this fraction, so retries do not bunch up.
    pub jitter: f64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            mode: "auto".into(),
            max_attempts: 3,
            delays_min: vec![15, 120, 720],
            jitter: 0.5,
        }
    }
}

impl RetryPolicy {
    pub fn validated(mut self) -> RetryPolicy {
        if self.mode != "manual" {
            self.mode = "auto".into();
        }
        self.max_attempts = self.max_attempts.min(5);
        self.delays_min.truncate(5);
        if self.delays_min.is_empty() {
            self.delays_min = vec![15];
        }
        for d in &mut self.delays_min {
            *d = (*d).clamp(1, 7 * 24 * 60);
        }
        self.jitter = self.jitter.clamp(0.0, 1.0);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Never works: not on WhatsApp, bad number.
    Permanent,
    /// Probably works later: timeout, network.
    Transient,
    /// Our number has the problem, not the message.
    Account,
    /// Could not tell. Tried once more, then given up.
    Unknown,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Permanent => "permanent",
            ErrorKind::Transient => "transient",
            ErrorKind::Account => "account",
            ErrorKind::Unknown => "unknown",
        }
    }
}

pub fn classify(e: &SendError) -> ErrorKind {
    match e {
        SendError::NotOnWhatsApp => ErrorKind::Permanent,
        SendError::NotConnected => ErrorKind::Account,
        SendError::Other(m) => {
            let m = m.to_lowercase();
            if ["invalid", "not a valid", "malformed"]
                .iter()
                .any(|k| m.contains(k))
            {
                ErrorKind::Permanent
            } else if [
                "timeout",
                "timed out",
                "connection",
                "reset",
                "temporar",
                "unavailable",
                "503",
                "502",
                "network",
                "closed",
                "disconnect",
            ]
            .iter()
            .any(|k| m.contains(k))
            {
                ErrorKind::Transient
            } else {
                ErrorKind::Unknown
            }
        }
    }
}

/// When to try again, or None when the person is out of tries (or retries are manual).
/// `tries_done` counts every try so far, including the first.
pub fn retry_at(
    p: &RetryPolicy,
    kind: ErrorKind,
    tries_done: u32,
    now: DateTime<Utc>,
    rng: &mut impl Rng,
) -> Option<DateTime<Utc>> {
    if p.mode != "auto" {
        return None;
    }
    let allowed = match kind {
        ErrorKind::Transient => p.max_attempts,
        ErrorKind::Unknown => p.max_attempts.min(1),
        _ => 0,
    };
    if tries_done == 0 || tries_done > allowed {
        return None;
    }
    let idx = ((tries_done - 1) as usize).min(p.delays_min.len() - 1);
    let base = p.delays_min[idx] as f64;
    let grown = base * (1.0 + rng.gen_range(0.0..=p.jitter.max(0.0)));
    Some(now + Duration::seconds((grown * 60.0) as i64))
}

// ---------------------------------------------------------------- window

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Window {
    /// 1 = Monday ... 7 = Sunday
    pub days: Vec<u8>,
    pub from: String,
    pub to: String,
}

impl Default for Window {
    fn default() -> Self {
        Window {
            days: vec![1, 2, 3, 4, 5, 6, 7],
            from: "00:00".into(),
            to: "24:00".into(),
        }
    }
}

fn minutes(s: &str) -> Option<u32> {
    if s == "24:00" {
        return Some(24 * 60);
    }
    let t = NaiveTime::parse_from_str(s, "%H:%M").ok()?;
    Some(chrono::Timelike::hour(&t) * 60 + chrono::Timelike::minute(&t))
}

impl Window {
    pub fn parse(v: &serde_json::Value) -> Window {
        serde_json::from_value(v.clone()).unwrap_or_default()
    }

    pub fn valid(&self) -> bool {
        matches!((minutes(&self.from), minutes(&self.to)), (Some(a), Some(b)) if a < b)
            && !self.days.is_empty()
            && self.days.iter().all(|d| (1..=7).contains(d))
    }

    pub fn is_open(&self, now: DateTime<Utc>) -> bool {
        let ist = jinz_core::time::to_ist(now);
        let (Some(a), Some(b)) = (minutes(&self.from), minutes(&self.to)) else {
            return true;
        };
        let m = chrono::Timelike::hour(&ist) * 60 + chrono::Timelike::minute(&ist);
        self.days
            .contains(&(ist.weekday().number_from_monday() as u8))
            && m >= a
            && m < b
    }

    /// The next time the window opens (used to say "paused until tomorrow 10:00").
    pub fn next_open(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let a = minutes(&self.from)?;
        for step in 0..=8i64 {
            let day = jinz_core::time::ist_day_of(now) + Duration::days(step);
            let start = jinz_core::time::ist_day_start(day) + Duration::minutes(a as i64);
            let wd = jinz_core::time::to_ist(start)
                .weekday()
                .number_from_monday() as u8;
            if start > now && self.days.contains(&wd) {
                return Some(start);
            }
        }
        None
    }
}

// ---------------------------------------------------------------- numbers

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    Even,
    Fill,
    Sticky,
}

impl Distribution {
    pub fn parse(s: &str) -> Distribution {
        match s {
            "fill" => Distribution::Fill,
            "sticky" => Distribution::Sticky,
            _ => Distribution::Even,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: Uuid,
    pub remaining_today: u32,
    /// 0 to 100. Numbers below 40 are left out.
    pub health: i16,
    /// This person already has a chat on this number.
    pub is_usual: bool,
}

/// Which number sends next. `candidates` are in the order the user picked them.
pub fn pick_account(d: Distribution, candidates: &[Candidate]) -> Option<Uuid> {
    let ok: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.remaining_today > 0 && c.health >= 40)
        .collect();
    if ok.is_empty() {
        return None;
    }
    let most_room = |list: &[&Candidate]| {
        list.iter()
            .max_by_key(|c| (c.remaining_today, c.health, std::cmp::Reverse(c.id)))
            .map(|c| c.id)
    };
    match d {
        Distribution::Fill => Some(ok[0].id),
        Distribution::Sticky => ok
            .iter()
            .find(|c| c.is_usual)
            .map(|c| c.id)
            .or_else(|| most_room(&ok)),
        Distribution::Even => most_room(&ok),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rand::{rngs::StdRng, SeedableRng};

    fn rng() -> StdRng {
        StdRng::seed_from_u64(9)
    }

    #[test]
    fn floor_lifts_dangerous_settings() {
        let p = Pacing {
            per_message_secs: [0, 1],
            ..Pacing::preset("custom")
        }
        .validated();
        assert_eq!(p.per_message_secs, [3, 3]);
        let mut st = PacingState::default();
        assert!(next_gap(&p, &mut st, 100, &mut rng()).num_seconds() >= 3);
    }

    #[test]
    fn batches_wait_after_each_batch() {
        let p = Pacing::preset("batches");
        let mut st = PacingState::default();
        let mut r = rng();
        for _ in 0..99 {
            assert!(next_gap(&p, &mut st, 500, &mut r).num_minutes() < 5);
        }
        assert_eq!(
            next_gap(&p, &mut st, 500, &mut r).num_minutes(),
            30,
            "100th message starts the 30 minute gap"
        );
        assert!(
            next_gap(&p, &mut st, 500, &mut r).num_minutes() < 5,
            "a new batch begins"
        );
    }

    #[test]
    fn safe_rests_every_twenty() {
        let p = Pacing::preset("safe");
        let mut st = PacingState::default();
        let mut r = rng();
        for _ in 0..19 {
            assert!(next_gap(&p, &mut st, 500, &mut r).num_seconds() <= 60);
        }
        assert!(next_gap(&p, &mut st, 500, &mut r).num_seconds() >= 120);
    }

    #[test]
    fn spread_stretches_the_gap() {
        let p = Pacing {
            spread_hours: Some(8),
            ..Pacing::preset("spread")
        };
        let g = next_gap(&p, &mut PacingState::default(), 100, &mut rng()).num_seconds();
        assert!(
            (20_160 / 100 / 10 * 7..=28_800 / 100 * 14 / 10).contains(&(g as i64 as usize)),
            "about 288s, got {g}"
        );
    }

    #[test]
    fn risk_labels() {
        assert_eq!(Pacing::preset("safe").risk(), Risk::Safe);
        assert_eq!(Pacing::preset("batches").risk(), Risk::Safe);
        assert_eq!(Pacing::preset("quick").risk(), Risk::Faster);
        assert_eq!(
            Pacing {
                rest_every: None,
                ..Pacing::preset("quick")
            }
            .risk(),
            Risk::Risky
        );
        assert_eq!(
            Pacing {
                per_message_secs: [3, 5],
                rest_every: None,
                ..Pacing::preset("custom")
            }
            .risk(),
            Risk::Risky
        );
    }

    #[test]
    fn classify_errors() {
        assert_eq!(classify(&SendError::NotOnWhatsApp), ErrorKind::Permanent);
        assert_eq!(classify(&SendError::NotConnected), ErrorKind::Account);
        assert_eq!(
            classify(&SendError::Other("request timed out".into())),
            ErrorKind::Transient
        );
        assert_eq!(
            classify(&SendError::Other("weird".into())),
            ErrorKind::Unknown
        );
        assert_eq!(
            classify(&SendError::Other("not a valid number".into())),
            ErrorKind::Permanent
        );
    }

    #[test]
    fn retries_follow_the_policy() {
        let p = RetryPolicy::default();
        let now = Utc.with_ymd_and_hms(2026, 3, 10, 6, 0, 0).unwrap();
        let mut r = rng();
        let first = retry_at(&p, ErrorKind::Transient, 1, now, &mut r).unwrap() - now;
        assert!(
            (15..=23).contains(&first.num_minutes()),
            "15 min plus up to 50% jitter, got {first}"
        );
        let third = retry_at(&p, ErrorKind::Transient, 3, now, &mut r).unwrap() - now;
        assert!(third.num_minutes() >= 720);
        assert!(
            retry_at(&p, ErrorKind::Transient, 4, now, &mut r).is_none(),
            "out of tries"
        );
        assert!(retry_at(&p, ErrorKind::Permanent, 1, now, &mut r).is_none());
        assert!(retry_at(&p, ErrorKind::Account, 1, now, &mut r).is_none());
        assert!(retry_at(&p, ErrorKind::Unknown, 1, now, &mut r).is_some());
        assert!(
            retry_at(&p, ErrorKind::Unknown, 2, now, &mut r).is_none(),
            "unknown errors get one retry"
        );
        let manual = RetryPolicy {
            mode: "manual".into(),
            ..p
        };
        assert!(retry_at(&manual, ErrorKind::Transient, 1, now, &mut r).is_none());
    }

    #[test]
    fn window_opens_and_closes_in_ist() {
        let w = Window {
            days: vec![1, 2, 3, 4, 5],
            from: "10:00".into(),
            to: "18:00".into(),
        };
        assert!(w.valid());
        // 2026-03-10 is a Tuesday. 10:30 IST = 05:00 UTC.
        let inside = Utc.with_ymd_and_hms(2026, 3, 10, 5, 0, 0).unwrap();
        assert!(w.is_open(inside));
        assert!(
            !w.is_open(Utc.with_ymd_and_hms(2026, 3, 10, 13, 0, 0).unwrap()),
            "18:30 IST is closed"
        );
        // Saturday morning is closed, and the next opening is Monday 10:00 IST.
        let sat = Utc.with_ymd_and_hms(2026, 3, 14, 5, 0, 0).unwrap();
        assert!(!w.is_open(sat));
        let next = w.next_open(sat).unwrap();
        assert_eq!(next, Utc.with_ymd_and_hms(2026, 3, 16, 4, 30, 0).unwrap());
        assert!(Window::default().is_open(sat));
        assert!(!Window {
            from: "18:00".into(),
            to: "10:00".into(),
            ..Window::default()
        }
        .valid());
    }

    fn cand(id: u128, remaining: u32, health: i16, usual: bool) -> Candidate {
        Candidate {
            id: Uuid::from_u128(id),
            remaining_today: remaining,
            health,
            is_usual: usual,
        }
    }

    #[test]
    fn numbers_are_picked_by_strategy() {
        let c = [
            cand(1, 10, 90, false),
            cand(2, 40, 90, false),
            cand(3, 40, 95, true),
        ];
        assert_eq!(
            pick_account(Distribution::Even, &c),
            Some(Uuid::from_u128(3)),
            "most room, then best health"
        );
        assert_eq!(
            pick_account(Distribution::Fill, &c),
            Some(Uuid::from_u128(1))
        );
        assert_eq!(
            pick_account(Distribution::Sticky, &c),
            Some(Uuid::from_u128(3))
        );
        let none_usual = [cand(1, 10, 90, false), cand(2, 40, 90, false)];
        assert_eq!(
            pick_account(Distribution::Sticky, &none_usual),
            Some(Uuid::from_u128(2))
        );
        // Full or unhealthy numbers are skipped.
        let c = [
            cand(1, 0, 90, true),
            cand(2, 5, 20, false),
            cand(3, 1, 80, false),
        ];
        assert_eq!(
            pick_account(Distribution::Sticky, &c),
            Some(Uuid::from_u128(3))
        );
        assert_eq!(
            pick_account(Distribution::Even, &[cand(1, 0, 90, false)]),
            None
        );
    }
}
