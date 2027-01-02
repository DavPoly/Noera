//! The `format`s that schemas may use beyond those of JSON Schema.

use chrono::NaiveDate;
use url::Url;

use super::field_constants::WEB_URL_SCHEMES;
use crate::common::errors::ValidationError;

/// Whether the text is YYYY, YYYY-MM or YYYY-MM-DD and names a time in the calendar.
pub fn is_partial_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    // A part that is left out stands for the first month or day.
    let (year, month, day): (&str, &str, &str) = match parts[..] {
        [year] => (year, "01", "01"),
        [year, month] => (year, month, "01"),
        [year, month, day] => (year, month, day),
        _ => return false,
    };
    let (Some(year), Some(month), Some(day)): (Option<u32>, Option<u32>, Option<u32>) =
        (digits(year, 4), digits(month, 2), digits(day, 2))
    else {
        return false;
    };
    i32::try_from(year)
        .is_ok_and(|year: i32| -> bool { NaiveDate::from_ymd_opt(year, month, day).is_some() })
}

/// Checks that each date given for `start` and `end` is a partial date. The end may precede
/// the start.
///
/// # Errors
///
/// Returns [`ValidationError::InvalidDate`] naming the first of `start` and `end` that is
/// not a partial date.
pub fn check_period(start: Option<&str>, end: Option<&str>) -> Result<(), ValidationError> {
    for (field, date) in [("start", start), ("end", end)] {
        if date.is_some_and(|date: &str| -> bool { !is_partial_date(date) }) {
            return Err(ValidationError::InvalidDate { field });
        }
    }
    Ok(())
}

/// The number that exactly `length` ASCII digits spell.
fn digits(part: &str, length: usize) -> Option<u32> {
    let is_exact: bool = part.len() == length
        && part
            .bytes()
            .all(|byte: u8| -> bool { byte.is_ascii_digit() });
    if is_exact { part.parse().ok() } else { None }
}

/// Whether the text is a well-formed `http` or `https` URL with a host and no spaces.
pub(super) fn is_web_url(text: &str) -> bool {
    // The parser drops some of these silently instead of refusing them.
    let has_space: bool = text
        .chars()
        .any(|character: char| -> bool { character.is_whitespace() || character.is_control() });
    !has_space
        && Url::parse(text).is_ok_and(|url: Url| -> bool {
            WEB_URL_SCHEMES.contains(&url.scheme()) && url.has_host()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_month_and_date_that_exist_are_accepted() {
        for text in ["2027", "2027-02", "2027-02-28", "2028-02-29", "2000-02-29"] {
            assert!(is_partial_date(text), "{text}");
        }
    }

    #[test]
    fn impossible_or_badly_written_date_is_refused() {
        for text in [
            "",
            "27",
            "2027-00",
            "2027-13",
            "2027-3",
            "2027-02-00",
            "2027-02-31",
            "2027-02-29",
            "1900-02-29",
            "2027-04-31",
            "2027-02-01-01",
            "2027-02-",
            "+027-02-01",
        ] {
            assert!(!is_partial_date(text), "{text}");
        }
    }

    #[test]
    fn web_url_with_a_host_is_accepted() {
        for text in [
            "http://a.example",
            "https://a.example:8080/path?q=1#part",
            "https://[::1]/",
            "https://bücher.example/ü",
        ] {
            assert!(is_web_url(text), "{text}");
        }
    }

    #[test]
    fn badly_formed_or_other_url_is_refused() {
        for text in [
            "https://example.com:bogus",
            "https://example.com:65536",
            "https://[::1",
            "https://exa<mple.com",
            "https://",
            "ftp://a.example",
            "a.example",
            "https://a.example/a b",
            " https://a.example",
            "https://a.exa\tmple",
        ] {
            assert!(!is_web_url(text), "{text}");
        }
    }
}
