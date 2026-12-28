// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert this module raises with its events. None names a run: the alert is about the project, at the
//! time the event was sent.

use ever_pinler_core::name::AlertKind;
use ever_pinler_module_api::{AlertDecl, Occasion};

use crate::events::{
    AnswersLeaving, CeilingReached, CommentAsks, ContentGapsFound, EngineLate, VisibilityDropped,
    WeekSummed,
};
use crate::weekly;

/// An answer engine of the project stopped answering.
const LATE: AlertKind = AlertKind::from_static("visibility-late");
/// The monthly ceiling paused the checks of the project.
const CEILING: AlertKind = AlertKind::from_static("visibility-ceiling");
/// The oldest answers of the project leave in two weeks.
const LEAVING: AlertKind = AlertKind::from_static("visibility-answers-leaving");

/// The answers name the brand less than the week before.
const DROP: AlertKind = AlertKind::from_static("visibility-drop");
/// Prompts began to lead to competitors only.
const GAP: AlertKind = AlertKind::from_static("visibility-content-gap");

/// A comment asks for one person, who alone sees the alert.
const ASKED: AlertKind = AlertKind::from_static("visibility-asked");

/// Every Monday, the figures of the week before.
const WEEKLY: AlertKind = AlertKind::from_static("visibility-weekly");
/// Answers of the week name companies that nobody tracks, for the first time.
const COMPETITOR: AlertKind = AlertKind::from_static("visibility-new-competitor");

/// The kinds, as the page of alerts lists them.
pub(crate) fn declared() -> Vec<AlertDecl> {
    let late = |event: &EngineLate| Some(Occasion::of_project(event.project));
    let ceiling = |event: &CeilingReached| Some(Occasion::of_project(event.project));
    let leaving = |event: &AnswersLeaving| Some(Occasion::of_project(event.project));
    let dropped = |event: &VisibilityDropped| Some(Occasion::of_project(event.project));
    let gaps = |event: &ContentGapsFound| Some(Occasion::of_project(event.project));
    let asks = |event: &CommentAsks| Some(Occasion::for_person(event.project, event.person));
    let weekly = |event: &WeekSummed| {
        let occasion = Occasion::of_project(event.project);
        Some(occasion.saying(weekly::lines(event)))
    };
    let named = |event: &WeekSummed| {
        let found = weekly::new_companies(event.new_companies.as_ref())?;
        Some(Occasion::of_project(event.project).saying(vec![found]))
    };
    vec![
        AlertDecl::on::<EngineLate>(LATE, "An answer engine is late", late),
        AlertDecl::on::<CeilingReached>(CEILING, "Checks paused at the monthly ceiling", ceiling),
        AlertDecl::on::<AnswersLeaving>(LEAVING, "Old answers leave in two weeks", leaving)
            .without_a_rule(),
        AlertDecl::on::<VisibilityDropped>(DROP, "Answers name you less", dropped),
        AlertDecl::on::<ContentGapsFound>(GAP, "Prompts lead to competitors only", gaps),
        AlertDecl::on::<CommentAsks>(ASKED, "A comment asks for you", asks).without_a_rule(),
        AlertDecl::on::<WeekSummed>(WEEKLY, "The figures of the week", weekly),
        AlertDecl::on::<WeekSummed>(COMPETITOR, "Answers name a new company", named),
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
    fn each_event_raises_its_own_kind_for_its_project() {
        let project = Uuid::max();
        let late = EngineLate {
            project,
            engine: Uuid::nil(),
            plugin: "answer-fake".to_owned(),
            route: "test-model".to_owned(),
            since: OffsetDateTime::UNIX_EPOCH,
        };
        let reached = CeilingReached {
            project,
            month: "2026-03".to_owned(),
            ceiling_micros: 25_000_000,
            spent_micros: 24_990_000,
        };
        let at = OffsetDateTime::UNIX_EPOCH;
        let late = EventEnvelope::wrap(EventId(Uuid::from_u128(1)), at, None, &late);
        let late = late.expect("an event");
        let reached = EventEnvelope::wrap(EventId(Uuid::from_u128(2)), at, None, &reached);
        let reached = reached.expect("an event");
        let leaving = AnswersLeaving {
            project,
            through: "2025-11-30".to_owned(),
            leaves_on: "2027-01-01".to_owned(),
            answers: 1_840,
        };
        let leaving = EventEnvelope::wrap(EventId(Uuid::from_u128(3)), at, None, &leaving);
        let leaving = leaving.expect("an event");
        let kinds = declared();
        let names: Vec<(&str, &str)> = kinds
            .iter()
            .map(|one| (one.kind.as_str(), one.event.as_str()))
            .collect();
        let expected = [
            ("visibility-late", "visibility.engine.late.v1"),
            ("visibility-ceiling", "visibility.ceiling.reached.v1"),
            (
                "visibility-answers-leaving",
                "visibility.answers.leaving.v1",
            ),
            ("visibility-drop", "visibility.share.dropped.v1"),
            ("visibility-content-gap", "visibility.gaps.found.v1"),
            ("visibility-asked", "visibility.comment.asks.v1"),
            ("visibility-weekly", "visibility.week.summed.v1"),
            ("visibility-new-competitor", "visibility.week.summed.v1"),
        ];
        assert_eq!(names, expected);
        let unasked: Vec<bool> = kinds.iter().map(|one| one.without_a_rule).collect();
        let expected = [false, false, true, false, false, true, false, false];
        assert_eq!(unasked, expected, "what nobody may learn too late");
        let occasion = Ok(Some(Occasion::of_project(project)));
        assert_eq!(kinds[0].occasion(&late), occasion);
        assert_eq!(kinds[1].occasion(&reached), occasion);
        assert_eq!(kinds[2].occasion(&leaving), occasion);
        let asks = CommentAsks {
            project,
            comment: Uuid::nil(),
            person: Uuid::from_u128(7),
        };
        let asks = EventEnvelope::wrap(EventId(Uuid::from_u128(4)), at, None, &asks);
        let for_one = Occasion::for_person(project, Uuid::from_u128(7));
        let asks = asks.expect("an event");
        assert_eq!(kinds[5].occasion(&asks), Ok(Some(for_one)));
        assert!(kinds[0].occasion(&reached).is_err(), "another event");
    }
}
