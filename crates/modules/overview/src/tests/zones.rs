// SPDX-License-Identifier: Apache-2.0
//! The same measurements read in two time zones, over a change of the clock in each of them.

use std::sync::Arc;

use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::Projects;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_site_data_api::figures::SiteDataFigures;
use ever_pinler_site_data_api::testing::{FakeSiteData, SearchFact};
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_visibility_api::NamedInAnswers;
use ever_pinler_visibility_api::testing::FakeNamed;
use time::macros::{date, datetime};
use time::{Date, OffsetDateTime};

use super::{PROJECT, a_company, a_reading, projects, ranks_of};
use crate::OverviewModule;
use crate::days::{Period, Zone};
use crate::http::overview_of;
use crate::sources::Sources;
use crate::views::ProjectOverview;

/// The overview of a week in a zone, with an answer that names the project and a check of a keyword at each of these
/// moments, and search on one day.
async fn overview(
    zone: &str,
    now: OffsetDateTime,
    moments: &[OffsetDateTime],
    searched: Date,
) -> ProjectOverview {
    let [acme, _] = two_workspaces();
    let answers = FakeNamed::default();
    answers.follow(acme.id, PROJECT, a_company("Acme", None, true));
    for at in moments {
        answers.answer(acme.id, PROJECT, *at, &["Acme"]);
    }
    let readings = moments.iter().enumerate();
    let readings = readings.map(|(place, at)| a_reading(&format!("shoes {place}"), *at, Some(1)));
    let ranks = ranks_of(&readings.collect::<Vec<_>>());
    let search = FakeSiteData::default();
    search.add(acme.id, PROJECT);
    let page = "https://acme.example.com/";
    let fact = SearchFact::new(searched, "shoes", page, 5, 50);
    search.add_search(acme.id, PROJECT, vec![fact]);
    let database = TestDatabase::migrated([]).await;
    let host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(Arc::new(projects()))
        .offer::<dyn SiteDataFigures>(Arc::new(search))
        .offer::<dyn NamedInAnswers>(Arc::new(answers))
        .offer::<dyn ResearchData>(Arc::new(ranks));
    let sources = Sources {
        cx: &host.context(&OverviewModule),
        scope: &TenantScope::for_workspace(acme.id),
        call: &call_in(&acme),
    };
    let zone = Zone::named(zone).expect("a zone");
    let period = Period::ending_before(now, 7, zone).expect("days");
    overview_of(&sources, PROJECT, period).await
}

/// Which days have how many answers that name the project, which have how many keywords, and which have clicks.
fn measured(overview: &ProjectOverview) -> [Vec<(Date, i64)>; 3] {
    let days = || overview.before_days.iter().chain(&overview.days);
    let mentions = days().filter_map(|day| Some((day.date, i64::from(day.mentions?))));
    let clicks = days().filter_map(|day| Some((day.date, day.clicks?)));
    let positions = overview.positions.iter();
    let kept = |days: &mut dyn Iterator<Item = (Date, i64)>| {
        days.filter(|(_, count)| *count > 0).collect::<Vec<_>>()
    };
    [
        kept(&mut mentions.into_iter()),
        kept(&mut positions.map(|day| (day.date, i64::from(day.top3)))),
        kept(&mut clicks.into_iter()),
    ]
}

/// In Sofia the clock went from 3 to 4 o'clock on 29 March 2026. 22:30 in UTC was half past midnight there before that
/// night, and 21:30 is after it.
#[tokio::test]
async fn a_week_over_the_clock_change_of_sofia() {
    let now = datetime!(2026-03-31 06:00 UTC);
    let moments = [
        datetime!(2026-03-28 21:30 UTC),
        datetime!(2026-03-28 22:30 UTC),
        datetime!(2026-03-29 20:30 UTC),
        datetime!(2026-03-29 21:30 UTC),
    ];
    let searched = date!(2026 - 03 - 29);
    let sofia = overview("Europe/Sofia", now, &moments, searched).await;
    assert_eq!(sofia.time_zone, "Europe/Sofia");
    let last = (sofia.from, sofia.to);
    assert_eq!(last, (date!(2026 - 03 - 24), date!(2026 - 03 - 30)));
    let days = vec![
        (date!(2026 - 03 - 28), 1),
        (date!(2026 - 03 - 29), 2),
        (date!(2026 - 03 - 30), 1),
    ];
    assert_eq!(measured(&sofia), [days.clone(), days, vec![(searched, 5)]]);

    let new_york = overview("America/New_York", now, &moments, searched).await;
    assert_eq!((new_york.from, new_york.to), last);
    let days = vec![(date!(2026 - 03 - 28), 2), (date!(2026 - 03 - 29), 2)];
    assert_eq!(
        measured(&new_york),
        [days.clone(), days, vec![(searched, 5)]]
    );
    for overview in [&sofia, &new_york] {
        assert_eq!(
            overview.now.mentions,
            Some(4),
            "none is lost or counted twice"
        );
        assert_eq!(overview.now.clicks, Some(5));
        assert_eq!(overview.before.mentions, None);
    }
}

/// In New York the clock went from 2 to 3 o'clock on 8 March 2026, so that day ended at 4 o'clock in UTC and the day
/// before it at 5. Here it is the last day of the period before.
#[tokio::test]
async fn a_week_after_the_clock_change_of_new_york() {
    let now = datetime!(2026-03-16 12:00 UTC);
    let moments = [
        datetime!(2026-03-08 04:30 UTC),
        datetime!(2026-03-08 05:30 UTC),
        datetime!(2026-03-09 03:30 UTC),
        datetime!(2026-03-09 04:30 UTC),
    ];
    let searched = date!(2026 - 03 - 09);
    let new_york = overview("America/New_York", now, &moments, searched).await;
    assert_eq!(new_york.from, date!(2026 - 03 - 09));
    let days = vec![
        (date!(2026 - 03 - 07), 1),
        (date!(2026 - 03 - 08), 2),
        (date!(2026 - 03 - 09), 1),
    ];
    let of_period = vec![(date!(2026 - 03 - 09), 1)];
    assert_eq!(measured(&new_york), [days, of_period, vec![(searched, 5)]]);
    assert_eq!(new_york.now.mentions, Some(1));
    assert_eq!(new_york.before.mentions, Some(3));

    let sofia = overview("Europe/Sofia", now, &moments, searched).await;
    let days = vec![(date!(2026 - 03 - 08), 2), (date!(2026 - 03 - 09), 2)];
    let of_period = vec![(date!(2026 - 03 - 09), 2)];
    assert_eq!(measured(&sofia), [days, of_period, vec![(searched, 5)]]);
    assert_eq!(sofia.now.mentions, Some(2));
    assert_eq!(sofia.before.mentions, Some(2));
}
