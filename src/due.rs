//! Due dates: natural-language entry via `interim`. Stored as unix seconds.
use chrono::{DateTime, Local, TimeZone};
use interim::{Dialect, parse_date_string};

/// Parse a phrase such as "3d", "tomorrow 9am" or "fri 18:00" relative to `now`.
/// Empty input is `Ok(None)`: it clears the due date.
///
/// # Errors
/// Fails with the parser's message when the phrase is not understood.
pub fn parse(input: &str, now: DateTime<Local>) -> Result<Option<i64>, String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    parse_date_string(input, now, Dialect::Us)
        .map(|at| Some(at.timestamp()))
        .map_err(|e| e.to_string())
}

/// A stored due date as local time; None when out of range.
#[must_use]
pub fn local(secs: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(secs, 0).single()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Local> {
        let naive = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        Local.from_local_datetime(&naive).unwrap()
    }

    #[test]
    fn parses_phrases_relative_to_now() {
        let now = at("2026-12-12 10:00"); // a Saturday
        let want = |p: &str| parse(p, now).unwrap().and_then(local).unwrap();
        assert_eq!(want("3d"), at("2026-12-15 10:00"));
        assert_eq!(want("tomorrow 9am"), at("2026-12-13 09:00"));
        assert_eq!(want("fri 18:00"), at("2026-12-18 18:00"));
    }

    #[test]
    fn empty_clears_and_nonsense_fails() {
        let now = at("2026-12-12 10:00");
        assert_eq!(parse("  ", now), Ok(None));
        assert!(parse("gibberish", now).is_err());
    }
}
