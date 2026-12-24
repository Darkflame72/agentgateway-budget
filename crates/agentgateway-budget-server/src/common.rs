use chrono::{DateTime, Datelike, Utc};
use chrono_tz::Tz;
use rand::{RngExt, distr::Alphanumeric};
use sha2::{Digest, Sha256};
use std::env;

pub(crate) fn env_required(key: &str) -> String {
    env::var(key).unwrap_or_else(|_| panic!("{key} must be set"))
}

pub(crate) fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

pub(crate) fn random_string(length: usize) -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

pub(crate) fn month_start(now: DateTime<Utc>, timezone: Tz) -> chrono::NaiveDate {
    let local = now.with_timezone(&timezone);
    chrono::NaiveDate::from_ymd_opt(local.year(), local.month(), 1).unwrap()
}

#[cfg(test)]
mod tests {
    use super::{hash, month_start, random_string};
    use chrono::{TimeZone, Utc};

    #[test]
    fn hash_is_stable_and_input_sensitive() {
        assert_eq!(hash("identity-123"), hash("identity-123"));
        assert_ne!(hash("identity-123"), hash("identity-124"));
    }

    #[test]
    fn random_string_has_requested_length_and_alphanumeric_contents() {
        let empty = random_string(0);
        let value = random_string(128);

        assert!(empty.is_empty());
        assert_eq!(value.len(), 128);
        assert!(
            value
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        );
    }

    #[test]
    fn month_start_uses_the_local_calendar_month() {
        let instant = Utc.with_ymd_and_hms(2026, 1, 1, 0, 30, 0).unwrap();

        assert_eq!(
            month_start(instant, chrono_tz::America::Los_Angeles),
            chrono::NaiveDate::from_ymd_opt(2025, 12, 1).unwrap()
        );
    }
}
