//! Rules that decide whether we may contact someone. Exact legal limits must be confirmed
//! before launch (SPEC §12, §19); these defaults are deliberately conservative.

use chrono::{DateTime, NaiveTime, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    WhatsApp,
    Call,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient<'a> {
    pub consent: &'a str, // unknown | opted_in | opted_out
    pub dnd: &'a str,     // unknown | dnd | not_dnd
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    OptedOut,
    NoConsent,
    OnDndList,
    DndUnchecked,
    OutsideCallingHours,
}

impl Block {
    /// Plain words for the marketer.
    pub fn reason(&self) -> &'static str {
        match self {
            Block::OptedOut => "They asked not to be contacted",
            Block::NoConsent => "No permission recorded for this channel",
            Block::OnDndList => "On the Do Not Disturb list",
            Block::DndUnchecked => "Do Not Disturb status not checked yet",
            Block::OutsideCallingHours => "Outside allowed calling hours",
        }
    }
}

pub struct Policy {
    /// Calls are allowed between these IST times.
    pub call_start: NaiveTime,
    pub call_end: NaiveTime,
    /// WhatsApp to contacts with unknown consent is allowed (user attested at import).
    pub wa_allow_unknown: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            call_start: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            call_end: NaiveTime::from_hms_opt(21, 0, 0).unwrap(),
            wa_allow_unknown: true,
        }
    }
}

pub fn within_calling_hours(p: &Policy, now: DateTime<Utc>) -> bool {
    let t = jinz_core::time::to_ist(now).time();
    t >= p.call_start && t < p.call_end
}

/// Returns the first reason we must not contact this person, or None if allowed.
pub fn check(p: &Policy, ch: Channel, r: &Recipient, now: DateTime<Utc>) -> Option<Block> {
    if r.consent == "opted_out" {
        return Some(Block::OptedOut);
    }
    match ch {
        Channel::WhatsApp => {
            if r.consent == "unknown" && !p.wa_allow_unknown {
                return Some(Block::NoConsent);
            }
            None
        }
        Channel::Call => {
            if r.dnd == "dnd" {
                return Some(Block::OnDndList);
            }
            if r.dnd == "unknown" {
                return Some(Block::DndUnchecked);
            }
            if r.consent != "opted_in" {
                return Some(Block::NoConsent);
            }
            if !within_calling_hours(p, now) {
                return Some(Block::OutsideCallingHours);
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at_ist(h: u32, m: u32) -> DateTime<Utc> {
        // IST = UTC+5:30
        let utc_min = (h * 60 + m) as i64 - 330;
        Utc.with_ymd_and_hms(2026, 3, 10, 0, 0, 0).unwrap() + chrono::Duration::minutes(utc_min)
    }
    fn r<'a>(consent: &'a str, dnd: &'a str) -> Recipient<'a> {
        Recipient { consent, dnd }
    }

    #[test]
    fn opted_out_blocks_everything() {
        let p = Policy::default();
        for ch in [Channel::WhatsApp, Channel::Call] {
            assert_eq!(
                check(&p, ch, &r("opted_out", "not_dnd"), at_ist(12, 0)),
                Some(Block::OptedOut)
            );
        }
    }

    #[test]
    fn calls_need_consent_dnd_clear_and_hours() {
        let p = Policy::default();
        let now = at_ist(12, 0);
        assert_eq!(
            check(&p, Channel::Call, &r("opted_in", "not_dnd"), now),
            None
        );
        assert_eq!(
            check(&p, Channel::Call, &r("opted_in", "dnd"), now),
            Some(Block::OnDndList)
        );
        assert_eq!(
            check(&p, Channel::Call, &r("opted_in", "unknown"), now),
            Some(Block::DndUnchecked)
        );
        assert_eq!(
            check(&p, Channel::Call, &r("unknown", "not_dnd"), now),
            Some(Block::NoConsent)
        );
        assert_eq!(
            check(&p, Channel::Call, &r("opted_in", "not_dnd"), at_ist(21, 30)),
            Some(Block::OutsideCallingHours)
        );
        assert_eq!(
            check(&p, Channel::Call, &r("opted_in", "not_dnd"), at_ist(8, 59)),
            Some(Block::OutsideCallingHours)
        );
    }

    #[test]
    fn whatsapp_allows_unknown_by_default() {
        let p = Policy::default();
        assert_eq!(
            check(
                &p,
                Channel::WhatsApp,
                &r("unknown", "unknown"),
                at_ist(23, 0)
            ),
            None
        );
        let strict = Policy {
            wa_allow_unknown: false,
            ..Policy::default()
        };
        assert_eq!(
            check(
                &strict,
                Channel::WhatsApp,
                &r("unknown", "unknown"),
                at_ist(10, 0)
            ),
            Some(Block::NoConsent)
        );
    }
}
