//! What time it is where the user is, or wants to know it for (ADR-0068). The hub-traits
//! [`Clock`](hub_traits::Clock) port is deliberately monotonic, for animation and timeouts, so
//! what people read is asked of the system here.

use std::time::SystemTime;

use chrono::{DateTime, Datelike, Local, Timelike, Utc};
use chrono_tz::Tz;
use hub_core::{Moment, TimeZone};

/// The date and time that `at` is in `zone`, or where the system says.
pub fn moment(at: SystemTime, zone: Option<TimeZone>) -> Moment {
    let at = DateTime::<Utc>::from(at);
    // Every one that can be chosen is known, as the test below makes sure.
    match zone.and_then(|zone| zone.name().parse::<Tz>().ok()) {
        Some(zone) => read(&at.with_timezone(&zone)),
        None => read(&at.with_timezone(&Local)),
    }
}

/// How many seconds the clocks here are ahead of UTC at `at`, which is in seconds since the Unix
/// epoch.
pub fn ahead(at: i64) -> i64 {
    let at = DateTime::from_timestamp(at, 0).unwrap_or_default();
    at.with_timezone(&Local).offset().local_minus_utc().into()
}

/// The same for now.
pub fn now(zone: Option<TimeZone>) -> Moment {
    moment(SystemTime::now(), zone)
}

fn read<Z: chrono::TimeZone>(at: &DateTime<Z>) -> Moment {
    Moment {
        year: at.year(),
        month: at.month(),
        day: at.day(),
        weekday: at.weekday().num_days_from_monday(),
        hour: at.hour(),
        minute: at.minute(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn every_time_zone_that_is_offered_is_known() {
        let unknown = TimeZone::all().filter(|zone| zone.name().parse::<Tz>().is_err());
        assert_eq!(unknown.collect::<Vec<_>>(), []);
    }

    #[test]
    fn a_time_is_that_of_the_zone() {
        // 2026-12-26 20:30 UTC, a Saturday.
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_317_000);
        let of = |name| {
            let moment = moment(at, TimeZone::named(name));
            let Moment {
                day, weekday, hour, ..
            } = moment;
            (day, weekday, hour, moment.minute)
        };
        assert_eq!(of("UTC"), (26, 5, 20, 30));
        assert_eq!(of("Asia/Ho_Chi_Minh"), (27, 6, 3, 30));
        assert_eq!(of("Asia/Kolkata"), (27, 6, 2, 0));
        assert_eq!(of("America/New_York"), (26, 5, 15, 30));
        // Summer time is minded.
        let summer = at + Duration::from_secs(183 * 24 * 3600);
        assert_eq!(moment(summer, TimeZone::named("America/New_York")).hour, 16);
    }
}
