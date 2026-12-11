//! Timestamps are UTC, second precision, serialized as `YYYY-MM-DDTHH:MM:SSZ`.

use chrono::{DateTime, SecondsFormat, Utc};

use crate::{KgError, Result};

pub type Timestamp = DateTime<Utc>;

/// Current time, overridable with `KG_NOW` (used by tests and simulations).
pub fn now() -> Timestamp {
    if let Ok(v) = std::env::var("KG_NOW").or_else(|_| std::env::var("KG_AGORA"))
        && let Ok(t) = parse(&v)
    {
        return t;
    }
    truncate(Utc::now())
}

pub fn truncate(t: Timestamp) -> Timestamp {
    DateTime::from_timestamp(t.timestamp(), 0).expect("valid timestamp")
}

pub fn format(t: Timestamp) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn parse(text: &str) -> Result<Timestamp> {
    if let Ok(t) = DateTime::parse_from_rfc3339(text) {
        return Ok(truncate(t.with_timezone(&Utc)));
    }
    // naive date-time without offset: treated as UTC (legacy data has a few)
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .map(|n| n.and_utc())
        .or_else(|_| {
            chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").map(|date| {
                date.and_hms_opt(0, 0, 0)
                    .expect("midnight is valid")
                    .and_utc()
            })
        })
        .map_err(|_| KgError::invalid(format!("invalid date: {text:?}")))
}

/// Serde helper: timestamps as `YYYY-MM-DDTHH:MM:SSZ` strings.
pub mod serde_ts {
    use super::*;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(t: &Timestamp, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&format(*t))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Timestamp, D::Error> {
        let s = String::deserialize(d)?;
        parse(&s).map_err(serde::de::Error::custom)
    }

    pub mod option {
        use super::*;

        pub fn serialize<S: Serializer>(
            t: &Option<Timestamp>,
            s: S,
        ) -> std::result::Result<S::Ok, S::Error> {
            match t {
                Some(t) => s.serialize_str(&format(*t)),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(
            d: D,
        ) -> std::result::Result<Option<Timestamp>, D::Error> {
            let s = Option::<String>::deserialize(d)?;
            s.map(|s| parse(&s).map_err(serde::de::Error::custom))
                .transpose()
        }
    }
}

/// A period bound: a relative duration back from `now` (`24h`, `7d`, `2w`), a date
/// (`YYYY-MM-DD`, the day after when `end`) or an RFC 3339 timestamp.
pub fn period_bound(value: &str, end: bool, now: Timestamp) -> Result<Timestamp> {
    let value = value.trim();
    if let Some(last) = value.chars().last() {
        let unit = match last.to_ascii_lowercase() {
            'h' => Some(3600_i64),
            'd' => Some(86400),
            'w' => Some(604800),
            _ => None,
        };
        if let Some(unit) = unit {
            let amount = value[..value.len() - last.len_utf8()].trim_end();
            if !amount.is_empty() && amount.bytes().all(|b| b.is_ascii_digit()) {
                let seconds = amount.parse::<i64>().ok().and_then(|n| n.checked_mul(unit));
                let result = seconds
                    .and_then(chrono::Duration::try_seconds)
                    .and_then(|d| now.checked_sub_signed(d));
                return result.ok_or_else(|| KgError::invalid("invalid duration"));
            }
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let date = if end {
            date.succ_opt()
                .ok_or_else(|| KgError::invalid("invalid date"))?
        } else {
            date
        };
        return Ok(date
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| KgError::invalid("invalid date"))?
            .and_utc());
    }
    parse(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let t = parse("2026-12-01T15:07:42Z").unwrap();
        assert_eq!(format(t), "2026-12-01T15:07:42Z");
        assert_eq!(
            format(parse("2026-12-01T12:07:42-03:00").unwrap()),
            "2026-12-01T15:07:42Z"
        );
        assert_eq!(
            format(parse("2026-12-01T15:07:42").unwrap()),
            "2026-12-01T15:07:42Z"
        );
    }

    #[test]
    fn legacy_now_override_matches_python() {
        const FIXED: &str = "2026-12-06T12:34:56Z";
        const CHILD: &str = "KG_CORE_TIME_NOW_CHILD";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(format(now()), FIXED);
            return;
        }

        let rust = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "time::tests::legacy_now_override_matches_python"])
            .env(CHILD, "1")
            .env("KG_AGORA", FIXED)
            .env_remove("KG_NOW")
            .output()
            .unwrap();
        assert!(
            rust.status.success(),
            "Rust time override failed: {}",
            String::from_utf8_lossy(&rust.stderr)
        );

        let project_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap();
        let python = std::process::Command::new("python3")
            .args(["-c", "from kglib import ciclo; print(ciclo.agora_iso())"])
            .env("PYTHONPATH", project_root.join("scripts"))
            .env("KG_AGORA", FIXED)
            .output()
            .unwrap();
        assert!(
            python.status.success(),
            "Python time override failed: {}",
            String::from_utf8_lossy(&python.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&python.stdout).trim(), FIXED);
    }
}
