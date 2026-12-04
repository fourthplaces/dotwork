//! Time, passed in. Sessions read a [`Clock`] instead of the wall clock, so undo coalescing, activity
//! coalescing and the states clock are deterministic under test.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch (or any fixed origin the host picks), as `f64`.
pub trait Clock: Send + Sync {
    fn now(&self) -> f64;
}

/// The wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> f64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
    }
}

/// A clock that moves only when told; clones share one time.
#[derive(Clone, Debug, Default)]
pub struct ManualClock(Arc<AtomicU64>);

impl ManualClock {
    pub fn new(start: f64) -> ManualClock {
        ManualClock(Arc::new(AtomicU64::new(start.to_bits())))
    }

    pub fn set(&self, time: f64) {
        self.0.store(time.to_bits(), Ordering::SeqCst);
    }

    pub fn advance(&self, seconds: f64) {
        self.set(self.now() + seconds);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::SeqCst))
    }
}

/// `2026-12-03T09:41:00.250Z`: seconds since the Unix epoch as UTC ISO 8601 with milliseconds.
pub fn iso8601(seconds: f64) -> String {
    let millis = if seconds.is_finite() { (seconds * 1000.0).round() as i64 } else { 0 };
    let ms = millis.rem_euclid(1000);
    let total = millis.div_euclid(1000);
    let days = total.div_euclid(86_400);
    let of_day = total.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let floored = if z >= 0 { z } else { z - 146_096 };
    let era = floored / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month_number = if mp < 10 { mp + 3 } else { mp - 9 };
    let month = month_number as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates() {
        assert_eq!(iso8601(0.0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso8601(951_782_400.5), "2000-02-29T00:00:00.500Z");
        assert_eq!(iso8601(1_796_289_660.25), "2026-12-03T09:21:00.250Z");
        assert_eq!(iso8601(-1.0), "1969-12-31T23:59:59.000Z");
    }

    #[test]
    fn manual_clocks_share_time() {
        let clock = ManualClock::new(10.0);
        let other = clock.clone();
        clock.advance(0.25);
        assert_eq!(other.now(), 10.25);
    }
}
