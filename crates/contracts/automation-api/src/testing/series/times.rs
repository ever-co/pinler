// SPDX-License-Identifier: Apache-2.0
//! When a mail is due.

use ever_pinler_approvals_api::GoOn;
use ever_pinler_test_utils::TEST_NOW;
use time::{Duration, OffsetDateTime};

use super::{Bench, Desk, PEOPLE, mail, record};
use crate::{ClockTime, SeriesMail, SeriesWait};

fn waits(id: &str, wait: SeriesWait) -> SeriesMail {
    SeriesMail {
        wait: Some(wait),
        ..mail(id, 0)
    }
}

/// A wait until a moment that is over is no wait, and twenty hours lie between two mails in any case.
pub async fn keeping_a_distance(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let row = record(1);
    let until = |hours| SeriesWait::Until {
        at: TEST_NOW + Duration::hours(hours),
    };
    let mails = vec![mail("a", 0), waits("b", until(-24)), waits("c", until(48))];
    desk.runs(&row, mails, GoOn::All).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0]);
    bench.pass(19).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, 0, 0], "too close");
    bench.pass(1).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE, PEOPLE, 0]);
    bench.pass(27).await;
    let sent = desk.sent(&row).await;
    assert_eq!(sent, [PEOPLE, PEOPLE, 0], "an hour is left");
    bench.pass(1).await;
    assert_eq!(desk.sent(&row).await, [PEOPLE; 3], "at the given moment");
}

/// A day is a day where the series is: the same time of day before and after the clock goes forward, and at a given time the
/// one of that place. The clock goes forward on 8 March 2026 in New York and on 29 March in Berlin. It goes back on 5 April in
/// Sydney, where 02:30 comes twice that night, and the first one counts.
pub async fn telling_the_time(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let days = |days, at: Option<&str>| SeriesWait::Days {
        days,
        at: at.map(|at| ClockTime::parse(at).expect("a time")),
    };
    let hours = Duration::hours;
    // It is Monday, 2 March, 09:00 in UTC, 04:00 in New York, 10:00 in Berlin and 20:00 in Sydney.
    let table = [
        ("UTC", days(7, None), hours(168)),
        ("UTC", days(7, Some("10:00")), hours(169)),
        ("America/New_York", days(7, None), hours(167)),
        ("America/New_York", days(7, Some("09:00")), hours(172)),
        ("America/New_York", days(6, Some("02:00")), hours(142)),
        ("America/New_York", SeriesWait::Hours(168), hours(168)),
        ("Europe/Berlin", days(7, Some("09:00")), hours(167)),
        ("Europe/Berlin", days(28, None), hours(671)),
        ("Europe/Berlin", days(28, Some("09:00")), hours(670)),
        (
            "Australia/Sydney",
            days(34, Some("02:30")),
            hours(798) + Duration::minutes(30),
        ),
        ("Australia/Sydney", days(35, Some("09:00")), hours(830)),
    ];
    let mut rows = Vec::new();
    for (number, (zone, wait, after)) in (1..).zip(table) {
        let row = record(number);
        let mut asked = desk.wants(&row, vec![waits("a", wait)]);
        zone.clone_into(&mut asked.time_zone);
        let saved = desk.ask_to_save(asked).await;
        saved.expect("an answer").expect("a series");
        desk.runs_for(&row, &desk.group().await, GoOn::All).await;
        let due: Option<OffsetDateTime> = desk.read(&row).await.mails[0].next_at;
        assert_eq!(due, Some(TEST_NOW + after), "{wait:?} in {zone}");
        rows.push((row, after));
    }
    bench.pass(166).await;
    for (row, after) in &rows {
        let sent = if *after <= hours(166) { PEOPLE } else { 0 };
        assert_eq!(desk.sent(row).await, [sent], "166 hours of {after}");
    }
    bench.pass(1).await;
    for (row, after) in &rows {
        let sent = if *after <= hours(167) { PEOPLE } else { 0 };
        assert_eq!(desk.sent(row).await, [sent], "167 hours of {after}");
    }
}
