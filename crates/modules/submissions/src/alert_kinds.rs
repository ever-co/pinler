// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert this module raises. Each comes with a run it records through `research`, whose finished run names
//! the kind; the module of alerts turns it into one alert per rule.

use ever_pinler_core::name::AlertKind;
use ever_pinler_module_api::{AlertDecl, Occasion};
use ever_pinler_research_api::RunFinished;

/// A listing check found a listed product gone.
pub(crate) const LISTING_REMOVED: AlertKind = AlertKind::from_static("listing-removed");
/// The weekly look found destinations it had not seen before.
pub(crate) const DESTINATIONS_FOUND: AlertKind = AlertKind::from_static("destinations-found");
/// The badge or link back a destination wants went away from the product's own page.
pub(crate) const LINK_BACK_MISSING: AlertKind = AlertKind::from_static("link-back-missing");
/// Entries changed state this week.
pub(crate) const SUBMISSIONS_WEEKLY: AlertKind = AlertKind::from_static("submissions-weekly");

/// The kinds, as the page of alerts lists them.
pub(crate) fn declared() -> Vec<AlertDecl> {
    vec![
        named(LISTING_REMOVED, "Listing removed"),
        named(SUBMISSIONS_WEEKLY, "Weekly submissions summary"),
        named(DESTINATIONS_FOUND, "New destinations found"),
        named(LINK_BACK_MISSING, "Badge or link back missing"),
    ]
}

/// A kind raised by a finished run that names it.
fn named(kind: AlertKind, title: &str) -> AlertDecl {
    let name = kind.to_string();
    AlertDecl::on::<RunFinished>(kind, title, move |run| {
        let raised = run.trigger.as_deref() == Some(name.as_str());
        let occasion = Occasion::of_run(run.project_id.0, run.run_id.uuid(), run.completed_at);
        raised.then_some(occasion)
    })
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::EventId;
    use ever_pinler_events::EventEnvelope;
    use ever_pinler_research_api::{Finish, ProjectId, RunId};
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_kind_is_raised_by_the_run_that_names_it() {
        let finished = RunFinished {
            run_id: RunId(Uuid::max()),
            project_id: ProjectId(Uuid::nil()),
            status: Finish::Completed,
            capability: "listing-check".to_owned(),
            completed_at: OffsetDateTime::UNIX_EPOCH,
            trigger: Some("listing-removed".to_owned()),
        };
        let at = OffsetDateTime::UNIX_EPOCH;
        let envelope = EventEnvelope::wrap(EventId(Uuid::nil()), at, None, &finished);
        let envelope = envelope.unwrap_or_else(|error| panic!("{error}"));
        let read: Vec<_> = declared()
            .iter()
            .map(|one| one.occasion(&envelope))
            .collect();
        let expected = Occasion::of_run(Uuid::nil(), Uuid::max(), at);
        assert_eq!(read, [Ok(Some(expected)), Ok(None), Ok(None), Ok(None)]);
    }
}
