//! Human durations for timers: `90s`, `15m`, `1h30m`, `2h`, or bare
//! seconds (`600`), and the short form used when showing them.

/// Parse a duration into whole seconds. Units: `s`, `m` (or `min`), `h`,
/// `d`; parts may be combined (`1h30m`). Zero is refused.
pub fn parse(text: &str) -> Result<u64, String> {
    let t = text.trim().to_ascii_lowercase();
    let bad = || format!("expected a duration such as 90s, 15m or 1h30m, not `{text}`");
    if t.is_empty() {
        return Err(bad());
    }
    if let Ok(secs) = t.parse::<u64>() {
        return if secs > 0 { Ok(secs) } else { Err(bad()) };
    }
    let mut total: u64 = 0;
    let mut digits = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        let mut unit = c.to_string();
        while let Some(&n) = chars.peek() {
            if n.is_ascii_alphabetic() {
                unit.push(n);
                chars.next();
            } else {
                break;
            }
        }
        let n: u64 = digits.parse().map_err(|_| bad())?;
        digits.clear();
        let scale = match unit.as_str() {
            "s" | "sec" | "secs" => 1,
            "m" | "min" | "mins" => 60,
            "h" | "hr" | "hrs" => 3600,
            "d" | "day" | "days" => 86_400,
            _ => return Err(bad()),
        };
        total = n
            .checked_mul(scale)
            .and_then(|v| total.checked_add(v))
            .ok_or_else(bad)?;
    }
    if !digits.is_empty() || total == 0 {
        return Err(bad());
    }
    Ok(total)
}

/// `45s`, `15m`, `1h 30m`, `2h`.
pub fn show(secs: u64) -> String {
    match (secs / 3600, secs % 3600 / 60, secs % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, 0) => format!("{m}m"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, 0, _) => format!("{h}h"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, show};

    #[test]
    fn parses_units_and_combinations() {
        assert_eq!(parse("90s"), Ok(90));
        assert_eq!(parse("15m"), Ok(900));
        assert_eq!(parse("15min"), Ok(900));
        assert_eq!(parse("1h30m"), Ok(5400));
        assert_eq!(parse(" 2H "), Ok(7200));
        assert_eq!(parse("600"), Ok(600));
        assert_eq!(parse("1d"), Ok(86_400));
    }

    #[test]
    fn refuses_nonsense_and_zero() {
        for bad in ["", "0", "0m", "m", "15x", "1h30", "-5m", "1.5h"] {
            assert!(parse(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn shows_short_forms() {
        assert_eq!(show(45), "45s");
        assert_eq!(show(900), "15m");
        assert_eq!(show(5400), "1h 30m");
        assert_eq!(show(7200), "2h");
        assert_eq!(show(75), "1m 15s");
    }
}
