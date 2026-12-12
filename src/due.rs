//! Due dates: natural-language entry via `interim`. Stored as unix seconds.
use chrono::{
    DateTime, Datelike, Local, TimeZone,
    format::{Item, StrftimeItems},
};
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

/// A one-click due date offered under the due prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Today at 18:00.
    Today,
    /// Tomorrow at 09:00.
    Tomorrow,
    /// The next Monday at 09:00 (a week from now when today is Monday).
    NextWeek,
    /// No due date.
    Clear,
}

impl Preset {
    pub const ALL: [Preset; 4] = [
        Preset::Today,
        Preset::Tomorrow,
        Preset::NextWeek,
        Preset::Clear,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Preset::Today => "Today",
            Preset::Tomorrow => "Tomorrow",
            Preset::NextWeek => "Next week",
            Preset::Clear => "Clear",
        }
    }

    /// The due time this preset means at `now` (unix seconds); None for `Clear`, and for a
    /// local time that does not exist.
    #[must_use]
    pub fn at(self, now: DateTime<Local>) -> Option<i64> {
        let today = now.date_naive();
        let (days, hour) = match self {
            Preset::Today => (0, 18),
            Preset::Tomorrow => (1, 9),
            Preset::NextWeek => (i64::from(7 - today.weekday().num_days_from_monday()), 9),
            Preset::Clear => return None,
        };
        let at = (today + chrono::Days::new(days.unsigned_abs())).and_hms_opt(hour, 0, 0)?;
        let local = Local.from_local_datetime(&at);
        local.earliest().or(local.latest()).map(|t| t.timestamp())
    }
}

/// The largest whole unit between `now` and `due`, e.g. "2mo", "3w", "3d", "5h", "12m",
/// and whether `due` is already past. Past dates show how long ago.
#[must_use]
pub fn countdown(due: i64, now: i64) -> (String, bool) {
    const UNITS: [(i64, &str); 4] = [
        (30 * 86_400, "mo"),
        (7 * 86_400, "w"),
        (86_400, "d"),
        (3600, "h"),
    ];
    let secs = due.saturating_sub(now).saturating_abs();
    let (n, unit) = UNITS.iter().find(|(size, _)| secs >= *size).map_or(
        ((secs / 60).max(i64::from(secs > 0)), "m"),
        |(size, unit)| (secs / size, unit),
    );
    (format!("{n}{unit}"), due < now)
}

/// A due date formatted with a strftime string, in local time.
#[must_use]
pub fn absolute(due: i64, format: &str) -> String {
    local(due).map_or_else(String::new, |t| t.format(format).to_string())
}

/// Whether `format` is a valid strftime string (an invalid one would panic when formatted).
#[must_use]
pub fn valid_format(format: &str) -> bool {
    // control characters (%n, %t) would corrupt the row when drawn
    !format.is_empty()
        && !StrftimeItems::new(format).any(|item| item == Item::Error)
        && !absolute(0, format).chars().any(char::is_control)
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
    fn countdown_shows_only_the_largest_unit() {
        let now = 1_000_000;
        let c = |secs: i64| countdown(now + secs, now);
        assert_eq!(c(65 * 86_400), ("2mo".into(), false));
        assert_eq!(c(25 * 86_400), ("3w".into(), false));
        assert_eq!(c(3 * 86_400 + 5000), ("3d".into(), false));
        assert_eq!(c(5 * 3600 + 59), ("5h".into(), false));
        assert_eq!(c(12 * 60 + 30), ("12m".into(), false));
        assert_eq!(c(10), ("1m".into(), false), "under a minute rounds up");
        assert_eq!(c(0), ("0m".into(), false));
        assert_eq!(
            c(-2 * 86_400),
            ("2d".into(), true),
            "overdue shows how long ago"
        );
    }

    #[test]
    fn absolute_formats_and_bad_formats_are_caught() {
        let t = at("2026-12-18 18:05").timestamp();
        assert_eq!(absolute(t, "%b %d %H:%M"), "Dec 18 18:05");
        assert!(valid_format("%b %d %H:%M"));
        assert!(!valid_format("%Q"));
        assert!(!valid_format(""));
        assert!(!valid_format("%d%n%b"), "control characters are refused");
    }

    #[test]
    fn presets_mean_fixed_times_and_clear_means_none() {
        let want = |p: Preset, now: &str| p.at(at(now)).map(|t| local(t).unwrap());
        let sat = "2026-12-12 10:00"; // a Saturday
        assert_eq!(want(Preset::Today, sat), Some(at("2026-12-12 18:00")));
        assert_eq!(want(Preset::Tomorrow, sat), Some(at("2026-12-13 09:00")));
        assert_eq!(want(Preset::NextWeek, sat), Some(at("2026-12-14 09:00")));
        let mon = "2026-12-14 20:00";
        assert_eq!(want(Preset::NextWeek, mon), Some(at("2026-12-21 09:00")));
        assert_eq!(want(Preset::Clear, sat), None);
        assert_eq!(
            Preset::ALL.map(Preset::label),
            ["Today", "Tomorrow", "Next week", "Clear"]
        );
    }

    #[test]
    fn empty_clears_and_nonsense_fails() {
        let now = at("2026-12-12 10:00");
        assert_eq!(parse("  ", now), Ok(None));
        assert!(parse("gibberish", now).is_err());
    }
}
