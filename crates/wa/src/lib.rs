//! WhatsApp sending logic that does not depend on the live protocol: message templates,
//! human-like pacing, and a `Sender` trait. The real QR-linked sender (whatsapp-rust) will
//! implement `Sender`; tests and dev use `FakeSender`.

pub mod flowgraph;
pub mod plan;

use rand::Rng;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// Fill `{name}` variables and pick one option from `{a|b|c}` groups.
/// Unknown variables fall back to the text after `:` if given (`{name:friend}`), else empty.
pub fn render(template: &str, vars: &HashMap<String, String>, rng: &mut impl Rng) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &after[..end];
        if inner.contains('|') {
            let opts: Vec<&str> = inner.split('|').collect();
            out.push_str(opts[rng.gen_range(0..opts.len())]);
        } else {
            let (key, fallback) = inner.split_once(':').unwrap_or((inner, ""));
            match vars.get(key.trim()).filter(|v| !v.is_empty()) {
                Some(v) => out.push_str(v),
                None => out.push_str(fallback),
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Clean up a rendered message: a missing value should not leave "Hi ," or double spaces.
pub fn tidy(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            let joined = l.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut out = String::with_capacity(joined.len());
            for c in joined.chars() {
                if matches!(c, ',' | '.' | '!' | '?' | ';' | ':') && out.ends_with(' ') {
                    out.pop();
                }
                out.push(c);
            }
            out
        })
        .collect();
    lines.join("\n").trim().to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Safe,
    Normal,
    Fast,
}

impl Speed {
    pub fn parse(s: &str) -> Speed {
        match s {
            "fast" => Speed::Fast,
            "normal" => Speed::Normal,
            _ => Speed::Safe,
        }
    }
    fn range_secs(self) -> (u64, u64) {
        match self {
            Speed::Safe => (20, 60),
            Speed::Normal => (10, 30),
            Speed::Fast => (5, 15),
        }
    }
}

/// Random gap before the next message. Every `batch` messages, a longer rest.
pub fn next_delay(speed: Speed, sent_so_far: u32, rng: &mut impl Rng) -> Duration {
    let (lo, hi) = speed.range_secs();
    let mut secs = rng.gen_range(lo..=hi);
    if sent_so_far > 0 && sent_so_far.is_multiple_of(20) {
        secs += rng.gen_range(120..=300);
    }
    Duration::from_secs(secs)
}

/// Daily cap for a number, ramping up over its first days (warm-up).
pub fn daily_cap(configured: u32, days_since_first_send: u32) -> u32 {
    let ramp = match days_since_first_send {
        0..=1 => 20,
        2..=3 => 50,
        4..=6 => 100,
        7..=13 => 200,
        _ => u32::MAX,
    };
    configured.min(ramp)
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error("number is not connected")]
    NotConnected,
    #[error("recipient is not on WhatsApp")]
    NotOnWhatsApp,
    #[error("send failed: {0}")]
    Other(String),
}

pub trait Sender: Send + Sync {
    fn send_text(
        &self,
        to_e164: &str,
        body: &str,
    ) -> impl std::future::Future<Output = Result<String, SendError>> + Send;
}

/// Records messages instead of sending them. Numbers listed in `not_on_whatsapp` fail.
#[derive(Default)]
pub struct FakeSender {
    pub sent: Mutex<Vec<(String, String)>>,
    pub not_on_whatsapp: Vec<String>,
}

impl Sender for FakeSender {
    async fn send_text(&self, to: &str, body: &str) -> Result<String, SendError> {
        if self.not_on_whatsapp.iter().any(|n| n == to) {
            return Err(SendError::NotOnWhatsApp);
        }
        let mut sent = self.sent.lock().unwrap();
        sent.push((to.to_string(), body.to_string()));
        Ok(format!("fake-{}", sent.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn fills_variables_with_fallbacks() {
        let mut r = StdRng::seed_from_u64(1);
        let v = vars(&[("name", "Asha")]);
        assert_eq!(render("Hi {name}, offer!", &v, &mut r), "Hi Asha, offer!");
        assert_eq!(render("Hi {city:there}", &v, &mut r), "Hi there");
        assert_eq!(
            render("Hi {name:friend}", &vars(&[("name", "")]), &mut r),
            "Hi friend"
        );
        assert_eq!(render("broken {name", &v, &mut r), "broken {name");
    }

    #[test]
    fn spintax_picks_one_option() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..40 {
            let mut r = StdRng::seed_from_u64(seed);
            seen.insert(render("{Hello|Hi|Namaste}", &HashMap::new(), &mut r));
        }
        assert_eq!(seen.len(), 3);
    }

    #[test]
    fn delays_stay_in_range_and_rest_every_twenty() {
        let mut r = StdRng::seed_from_u64(7);
        for n in 1..19 {
            let d = next_delay(Speed::Safe, n, &mut r).as_secs();
            assert!((20..=60).contains(&d));
        }
        assert!(next_delay(Speed::Safe, 20, &mut r).as_secs() >= 140);
    }

    #[test]
    fn warmup_caps_new_numbers() {
        assert_eq!(daily_cap(300, 0), 20);
        assert_eq!(daily_cap(300, 5), 100);
        assert_eq!(daily_cap(300, 30), 300);
        assert_eq!(daily_cap(50, 30), 50);
    }

    #[tokio::test]
    async fn fake_sender_records_and_fails_listed_numbers() {
        let f = FakeSender {
            not_on_whatsapp: vec!["+911".into()],
            ..Default::default()
        };
        assert!(f.send_text("+912", "hi").await.is_ok());
        assert!(matches!(
            f.send_text("+911", "hi").await,
            Err(SendError::NotOnWhatsApp)
        ));
        assert_eq!(f.sent.lock().unwrap().len(), 1);
    }
}

/// Does an incoming message match a keyword trigger?
/// `exact`: the whole message equals one of the words. Anything else (`contains`): one of the
/// words or phrases appears as a whole word, so "hi" matches "hi there" but not "helohi".
/// Capitals, spacing and trailing punctuation are ignored.
pub fn keyword_hit<S: AsRef<str>>(words: &[S], mode: Option<&str>, text: &str) -> bool {
    fn norm(s: &str) -> String {
        let cleaned: String = s
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    let msg = norm(text);
    if msg.is_empty() {
        return false;
    }
    let padded = format!(" {msg} ");
    words.iter().any(|w| {
        let w = norm(w.as_ref());
        if w.is_empty() {
            return false;
        }
        if mode == Some("exact") {
            msg == w
        } else {
            padded.contains(&format!(" {w} "))
        }
    })
}

#[cfg(test)]
mod keyword_tests {
    use super::keyword_hit;

    #[test]
    fn whole_words_only() {
        let w = ["hi"];
        assert!(keyword_hit(&w, Some("contains"), "Hi there!"));
        assert!(keyword_hit(&w, None, "oh hi"));
        assert!(!keyword_hit(&w, Some("contains"), "helohi"));
        assert!(!keyword_hit(&w, Some("contains"), "this"));
    }

    #[test]
    fn exact_needs_the_whole_message() {
        let w = ["hi"];
        assert!(keyword_hit(&w, Some("exact"), " HI! "));
        assert!(!keyword_hit(&w, Some("exact"), "hi there"));
        assert!(!keyword_hit(&w, Some("exact"), "helohi"));
    }

    #[test]
    fn phrases_work() {
        assert!(keyword_hit(
            &["what is the price"],
            Some("contains"),
            "Hey, what is the price?"
        ));
    }
}

#[cfg(test)]
mod tidy_tests {
    use super::tidy;
    #[test]
    fn closes_gaps_left_by_missing_values() {
        assert_eq!(tidy("Hi , welcome  to Jinz !"), "Hi, welcome to Jinz!");
        assert_eq!(tidy("  \n "), "");
        assert_eq!(tidy("Hi\nthere"), "Hi\nthere");
    }
}
