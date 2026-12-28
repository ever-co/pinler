// SPDX-License-Identifier: Apache-2.0
//! A time zone, named after a place in it.

use std::sync::LazyLock;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::{AmbiguousOffset, TimeZone, TimeZoneDatabase};
use time::{Date, OffsetDateTime, Time, UtcOffset};

const UTC: &str = "UTC";

static ZONES: LazyLock<TimeZoneDatabase> = LazyLock::new(TimeZoneDatabase::bundled);

/// The time zone of a place, or UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone(TimeZone);

impl Zone {
    /// Coordinated universal time, whose clock never changes.
    pub const UTC: Self = Self(TimeZone::UTC);

    /// The zone with this name, such as `Europe/Lisbon`. An older name finds the zone it means today. A name that stands
    /// for a distance to UTC and for no place is none.
    ///
    /// ```
    /// use ever_pinler_local_time::Zone;
    /// assert_eq!(Zone::named("Asia/Calcutta").unwrap().name(), "Asia/Kolkata");
    /// assert_eq!(Zone::named("Etc/GMT+5"), None);
    /// ```
    pub fn named(name: &str) -> Option<Self> {
        let named = ZONES.get(name).ok()?;
        let today = named.primary_iana_name()?;
        if today == UTC {
            return Some(Self::UTC);
        }
        named.location()?;
        ZONES.get(today).ok().map(Self)
    }

    /// The name to store.
    pub fn name(&self) -> &str {
        self.0.iana_name().unwrap_or(UTC)
    }

    /// The place a person reads, such as `Lisbon`.
    pub fn place(&self) -> String {
        let name = self.name();
        let place = name.rsplit_once('/').map_or(name, |(_, place)| place);
        place.replace('_', " ")
    }

    /// The same instant with the day and the time of the clock there. Its `date()` is the day it belongs to there.
    #[must_use]
    pub fn local(&self, instant: OffsetDateTime) -> OffsetDateTime {
        let seconds = self.0.to_offset(stamp(instant)).seconds();
        let offset = UtcOffset::from_whole_seconds(seconds).ok();
        let local = offset.and_then(|offset| instant.checked_to_offset(offset));
        local.unwrap_or(instant)
    }

    /// The instant at which the clock there shows this. A time it jumps over is moved by the length of the jump, and of
    /// a time that comes twice it is the first. None: it is after the year 9999.
    pub fn at(&self, date: Date, time: Time) -> Option<OffsetDateTime> {
        let shown = self.0.to_ambiguous_timestamp(civil(date, time));
        instant_of(shown.compatible().ok()?)
    }

    /// Every instant at which the clock there shows this: none in a jump, two when the time comes twice.
    pub(crate) fn moments(
        &self,
        date: Date,
        time: Time,
    ) -> impl Iterator<Item = OffsetDateTime> + use<> {
        let shown = self.0.to_ambiguous_timestamp(civil(date, time));
        let moments = match shown.offset() {
            AmbiguousOffset::Gap { .. } => [None, None],
            AmbiguousOffset::Unambiguous { .. } => [shown.compatible().ok(), None],
            AmbiguousOffset::Fold { .. } => [shown.earlier().ok(), shown.later().ok()],
        };
        moments.into_iter().flatten().filter_map(instant_of)
    }

    /// The instants after this one at which the clock there jumps.
    pub(crate) fn jumps(&self, after: OffsetDateTime) -> impl Iterator<Item = OffsetDateTime> {
        let jumps = self.0.following(stamp(after));
        jumps.filter_map(|jump| instant_of(jump.timestamp()))
    }
}

/// A place whose clock a person can choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The name to store, such as `America/Argentina/Buenos_Aires`.
    pub zone: String,
    /// The name to show, such as `Buenos Aires`.
    pub place: String,
    /// The country in two capital letters.
    pub country: String,
}

/// Every place there is, by name. Each zone stands once, and every country has at least one.
pub fn places() -> Vec<Place> {
    let zones = ZONES.available().filter_map(|name| {
        let zone = ZONES.get(name.as_str()).ok()?;
        let country = zone.location()?.country().to_owned();
        zone.is_primary().then_some((Zone(zone), country))
    });
    let places = zones.map(|(zone, country)| Place {
        zone: zone.name().to_owned(),
        place: zone.place(),
        country,
    });
    let mut places: Vec<_> = places.collect();
    places.sort_by(|one, other| (&one.place, &one.zone).cmp(&(&other.place, &other.zone)));
    places
}

/// What a clock shows, without saying where.
fn civil(date: Date, time: Time) -> DateTime {
    let shown = date.with_time(time).assume_utc();
    TimeZone::UTC.to_datetime(stamp(shown))
}

/// The zones reach almost as far as the calendar; what is outside counts as their first or last instant.
fn stamp(instant: OffsetDateTime) -> Timestamp {
    let nanoseconds = instant.unix_timestamp_nanos();
    let edge = if nanoseconds < 0 {
        Timestamp::MIN
    } else {
        Timestamp::MAX
    };
    Timestamp::from_nanosecond(nanoseconds).unwrap_or(edge)
}

fn instant_of(stamp: Timestamp) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(stamp.as_nanosecond()).ok()
}
