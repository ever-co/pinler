// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert this module raises with its events. Neither names a run: the alert is about the project of the
//! connection, at the time the event was sent.

use ever_pinler_core::name::AlertKind;
use ever_pinler_module_api::{AlertDecl, Occasion};
use ever_pinler_site_data_api::{ClicksFell, PageLeftIndex};

/// The clicks of the last 7 settled days fell by more than the workspace setting.
const CLICKS_FELL: AlertKind = AlertKind::from_static("clicks-fell");
/// A page that was in the index at its check before is not now.
const PAGE_LEFT_INDEX: AlertKind = AlertKind::from_static("page-left-index");

/// The kinds, as the page of alerts lists them.
pub(crate) fn declared() -> Vec<AlertDecl> {
    let fell = |event: &ClicksFell| Some(Occasion::of_project(event.project));
    let left = |event: &PageLeftIndex| Some(Occasion::of_project(event.project));
    vec![
        AlertDecl::on::<ClicksFell>(CLICKS_FELL, "Clicks fell", fell),
        AlertDecl::on::<PageLeftIndex>(PAGE_LEFT_INDEX, "Page left the index", left),
    ]
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::EventId;
    use ever_pinler_events::EventEnvelope;
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn each_event_raises_its_own_kind_for_the_project_of_the_connection() {
        let project = Uuid::max();
        let fell = ClicksFell {
            connection: Uuid::nil(),
            project,
            from: "2026-02-23".to_owned(),
            to: "2026-03-01".to_owned(),
            clicks: 60,
            clicks_before: 100,
            fell_percent: 40,
            threshold_percent: 30,
        };
        let at = OffsetDateTime::UNIX_EPOCH;
        let envelope =
            EventEnvelope::wrap(EventId(Uuid::nil()), at, None, &fell).expect("an event");
        let kinds = declared();
        let names: Vec<(&str, &str)> = kinds
            .iter()
            .map(|one| (one.kind.as_str(), one.event.as_str()))
            .collect();
        let expected = [
            ("clicks-fell", "site-data.clicks.fell.v1"),
            ("page-left-index", "site-data.page.left-index.v1"),
        ];
        assert_eq!(names, expected);
        let occasion = kinds[0].occasion(&envelope);
        assert_eq!(occasion, Ok(Some(Occasion::of_project(project))));
        assert!(kinds[1].occasion(&envelope).is_err(), "another event");
    }
}
