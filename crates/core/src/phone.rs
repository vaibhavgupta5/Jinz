use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

/// A phone number in E.164 form, e.g. "+919876543210".
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct E164(String);

impl E164 {
    /// Parse user input, assuming India (+91) when no country code is given.
    pub fn parse_india(input: &str) -> Result<Self> {
        let bad = || Error::InvalidPhone(input.to_string());
        let trimmed = input.trim();
        let has_plus = trimmed.starts_with('+');
        let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
        // Anything other than digits, spaces, dashes, dots, brackets, and a leading '+' is rejected.
        let ok_chars = trimmed
            .chars()
            .enumerate()
            .all(|(i, c)| c.is_ascii_digit() || " -.()".contains(c) || (i == 0 && c == '+'));
        if digits.is_empty() || !ok_chars {
            return Err(bad());
        }

        if has_plus {
            // Explicit country code: accept any valid E.164 length; check Indian numbers closely.
            if let Some(rest) = digits.strip_prefix("91") {
                return Self::indian_mobile(rest).ok_or_else(bad);
            }
            if (8..=15).contains(&digits.len()) && !digits.starts_with('0') {
                return Ok(E164(format!("+{digits}")));
            }
            return Err(bad());
        }

        let national = match digits.len() {
            10 => digits.as_str(),
            11 if digits.starts_with('0') => &digits[1..],
            12 if digits.starts_with("91") => &digits[2..],
            13 if digits.starts_with("091") => &digits[3..],
            _ => return Err(bad()),
        };
        Self::indian_mobile(national).ok_or_else(bad)
    }

    fn indian_mobile(national: &str) -> Option<Self> {
        let ok = national.len() == 10
            && national.chars().all(|c| c.is_ascii_digit())
            && matches!(national.as_bytes()[0], b'6'..=b'9');
        ok.then(|| E164(format!("+91{national}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For logs and UI: "+91 98•••••210".
    pub fn masked(&self) -> String {
        let s = &self.0;
        if let Some(rest) = s.strip_prefix("+91") {
            if rest.len() == 10 {
                return format!("+91 {}•••••{}", &rest[..2], &rest[7..]);
            }
        }
        let n = s.len();
        if n > 6 {
            format!("{}•••{}", &s[..3], &s[n - 3..])
        } else {
            "•••".to_string()
        }
    }
}

impl fmt::Display for E164 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<E164> {
        E164::parse_india(s)
    }

    #[test]
    fn accepts_common_indian_formats() {
        for s in [
            "9876543210",
            "09876543210",
            "+91 98765 43210",
            "919876543210",
            "+91-98765-43210",
            "(98765) 43210",
            "0919876543210",
        ] {
            assert_eq!(p(s).unwrap().as_str(), "+919876543210", "input {s}");
        }
    }

    #[test]
    fn rejects_bad_input() {
        for s in [
            "",
            "abc",
            "12345",
            "5876543210",
            "98765432101",
            "+91 12345 67890",
            "98765x3210",
            "+0123456789",
        ] {
            assert!(p(s).is_err(), "should reject {s:?}");
        }
    }

    #[test]
    fn keeps_valid_international() {
        assert_eq!(p("+1 415 555 2671").unwrap().as_str(), "+14155552671");
        assert_eq!(p("+44 20 7946 0958").unwrap().as_str(), "+442079460958");
    }

    #[test]
    fn masks() {
        assert_eq!(p("9876543210").unwrap().masked(), "+91 98•••••210");
        assert_eq!(p("+14155552671").unwrap().masked(), "+14•••671");
    }
}
