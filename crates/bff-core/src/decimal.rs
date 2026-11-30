//! Credit balances arrive as decimal strings. Compare them exactly, never as floats.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decimal {
    negative: bool,
    /// Digits with no leading or trailing zeros. Empty means zero.
    int: String,
    frac: String,
}

impl Decimal {
    /// A plain decimal such as `-3.25`, or one with an exponent such as `0E-10` or `1.25e3`.
    pub fn parse(s: &str) -> Option<Decimal> {
        let (negative, rest) = match s.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, s),
        };
        let (mantissa, exp) = match rest.split_once(['e', 'E']) {
            Some((m, e)) => {
                let e = e.strip_prefix('+').unwrap_or(e);
                let (neg, n) = e.strip_prefix('-').map_or((false, e), |n| (true, n));
                if n.is_empty() || n.len() > 4 || !n.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let n: i64 = n.parse().ok()?;
                (m, if neg { -n } else { n })
            }
            None => (rest, 0),
        };
        let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
        if (int.is_empty() && frac.is_empty()) || !digits(int) || !digits(frac) {
            return None;
        }
        // Move the decimal point by the exponent: all digits, with the point after `point` of them.
        let all = format!("{int}{frac}");
        let point = int.len() as i64 + exp;
        let (int, frac) = if point <= 0 {
            (
                String::new(),
                format!("{}{all}", "0".repeat((-point) as usize)),
            )
        } else if point as usize >= all.len() {
            (
                format!("{all}{}", "0".repeat(point as usize - all.len())),
                String::new(),
            )
        } else {
            (
                all[..point as usize].to_string(),
                all[point as usize..].to_string(),
            )
        };
        let int = int.trim_start_matches('0').to_string();
        let frac = frac.trim_end_matches('0').to_string();
        let is_zero = int.is_empty() && frac.is_empty();
        Some(Decimal {
            negative: negative && !is_zero,
            int,
            frac,
        })
    }
}

impl std::fmt::Display for Decimal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sign = if self.negative { "-" } else { "" };
        let int = if self.int.is_empty() { "0" } else { &self.int };
        if self.frac.is_empty() {
            write!(f, "{sign}{int}")
        } else {
            write!(f, "{sign}{int}.{}", self.frac)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_values_with_different_spelling_compare_equal() {
        assert_eq!(Decimal::parse("12.50"), Decimal::parse("12.5"));
        assert_eq!(Decimal::parse("012.5"), Decimal::parse("12.5"));
        assert_eq!(Decimal::parse("12"), Decimal::parse("12.000"));
        assert_eq!(Decimal::parse("-0"), Decimal::parse("0"));
    }

    #[test]
    fn different_values_compare_unequal() {
        assert_ne!(Decimal::parse("12.50"), Decimal::parse("12.51"));
        assert_ne!(Decimal::parse("-1"), Decimal::parse("1"));
    }

    #[test]
    fn negative_balance_parses() {
        assert_eq!(Decimal::parse("-3.25").unwrap().to_string(), "-3.25");
    }

    #[test]
    fn garbage_is_rejected() {
        for s in [
            "", "abc", "1.2.3", "1e", "e5", "1e+", "1e5.5", " 1", "1,5", "--1", ".",
        ] {
            assert!(Decimal::parse(s).is_none(), "{s:?}");
        }
    }

    #[test]
    fn exponent_notation_parses_exactly() {
        // Codex CLI 0.172 reports an empty balance as "0E-10" (docs/issues.md 152).
        assert_eq!(Decimal::parse("0E-10"), Decimal::parse("0"));
        assert_eq!(Decimal::parse("1.25E3"), Decimal::parse("1250"));
        assert_eq!(Decimal::parse("5e-1"), Decimal::parse("0.5"));
        assert_eq!(Decimal::parse("-2.5E+2"), Decimal::parse("-250"));
        assert_eq!(Decimal::parse("1250E-2").unwrap().to_string(), "12.5");
    }

    #[test]
    fn display_is_canonical() {
        assert_eq!(Decimal::parse("007.1000").unwrap().to_string(), "7.1");
        assert_eq!(Decimal::parse("0").unwrap().to_string(), "0");
    }
}
