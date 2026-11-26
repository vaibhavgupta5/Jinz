use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, Neg, Sub};

/// Money in paise (1 rupee = 100 paise). Always an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Paise(pub i64);

impl Paise {
    pub const ZERO: Paise = Paise(0);

    pub fn from_rupees(r: i64) -> Self {
        Paise(r * 100)
    }
}

impl Add for Paise {
    type Output = Paise;
    fn add(self, o: Paise) -> Paise {
        Paise(self.0 + o.0)
    }
}
impl Sub for Paise {
    type Output = Paise;
    fn sub(self, o: Paise) -> Paise {
        Paise(self.0 - o.0)
    }
}
impl Neg for Paise {
    type Output = Paise;
    fn neg(self) -> Paise {
        Paise(-self.0)
    }
}

/// Indian digit grouping: 1234567 -> "12,34,567".
fn group_indian(n: u64) -> String {
    let s = n.to_string();
    if s.len() <= 3 {
        return s;
    }
    let (head, tail) = s.split_at(s.len() - 3);
    let mut parts: Vec<String> = Vec::new();
    let head_chars: Vec<char> = head.chars().collect();
    let mut i = head_chars.len();
    while i > 0 {
        let start = i.saturating_sub(2);
        parts.push(head_chars[start..i].iter().collect());
        i = start;
    }
    parts.reverse();
    format!("{},{}", parts.join(","), tail)
}

impl fmt::Display for Paise {
    /// "₹1,240" or "₹1,240.50". Negative: "-₹50".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let neg = self.0 < 0;
        let abs = self.0.unsigned_abs();
        let rupees = abs / 100;
        let paise = abs % 100;
        let sign = if neg { "-" } else { "" };
        if paise == 0 {
            write!(f, "{sign}₹{}", group_indian(rupees))
        } else {
            write!(f, "{sign}₹{}.{:02}", group_indian(rupees), paise)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indian_grouping() {
        assert_eq!(group_indian(0), "0");
        assert_eq!(group_indian(999), "999");
        assert_eq!(group_indian(1000), "1,000");
        assert_eq!(group_indian(123456), "1,23,456");
        assert_eq!(group_indian(12345678), "1,23,45,678");
    }

    #[test]
    fn formats_rupees() {
        assert_eq!(Paise::from_rupees(1240).to_string(), "₹1,240");
        assert_eq!(Paise(12050).to_string(), "₹120.50");
        assert_eq!(Paise(5).to_string(), "₹0.05");
        assert_eq!(Paise(-5000).to_string(), "-₹50");
        assert_eq!(Paise::from_rupees(120000).to_string(), "₹1,20,000");
    }

    #[test]
    fn arithmetic() {
        assert_eq!(Paise(100) + Paise(50), Paise(150));
        assert_eq!(Paise(100) - Paise(150), Paise(-50));
        assert_eq!(-Paise(7), Paise(-7));
    }
}
