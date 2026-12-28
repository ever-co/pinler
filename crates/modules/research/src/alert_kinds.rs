// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert this module raises, each with a run that came to its end.

use ever_pinler_core::name::AlertKind;
use ever_pinler_module_api::{AlertDecl, Occasion};
use ever_pinler_research_api::{Finish, RunFinished};

/// A run failed, whatever it was to find.
const RUN_FAILED: AlertKind = AlertKind::from_static("run-failed");
/// A run found the site at another place of the results than the run before it. The module of alerts compares the two
/// and drops the occasion when the place is the same.
const RANK_CHANGED: AlertKind = AlertKind::from_static("rank-changed");

/// The operation whose runs find a place.
const RANK: &str = "rank";

/// The kinds, as the page of alerts lists them.
pub(crate) fn declared() -> Vec<AlertDecl> {
    let failed = |run: &RunFinished| (run.status == Finish::Failed).then(|| occasion(run));
    let ranked = |run: &RunFinished| {
        let found_a_place = run.status == Finish::Completed && run.capability == RANK;
        found_a_place.then(|| occasion(run))
    };
    vec![
        AlertDecl::on::<RunFinished>(RUN_FAILED, "Failed check", failed),
        AlertDecl::on::<RunFinished>(RANK_CHANGED, "Organic rank change", ranked),
    ]
}

fn occasion(run: &RunFinished) -> Occasion {
    Occasion::of_run(run.project_id.0, run.run_id.uuid(), run.completed_at)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::EventId;
    use ever_pinler_events::EventEnvelope;
    use ever_pinler_research_api::{ProjectId, RunId};
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;

    /// Whether the run raises each of the two kinds, in their order.
    fn raised(status: Finish, capability: &str) -> [bool; 2] {
        let at = OffsetDateTime::UNIX_EPOCH;
        let finished = RunFinished {
            run_id: RunId(Uuid::max()),
            project_id: ProjectId(Uuid::nil()),
            status,
            capability: capability.to_owned(),
            completed_at: at,
            trigger: None,
        };
        let envelope = EventEnvelope::wrap(EventId(Uuid::nil()), at, None, &finished);
        let envelope = envelope.unwrap_or_else(|error| panic!("{error}"));
        let of_the_run = Occasion::of_run(Uuid::nil(), Uuid::max(), at);
        let kinds = declared();
        [0, 1].map(|place| match kinds[place].occasion(&envelope) {
            Ok(None) => false,
            Ok(Some(occasion)) => occasion == of_the_run,
            Err(why) => panic!("{why}"),
        })
    }

    #[test]
    fn a_failed_run_raises_its_kind_whatever_it_was_to_find() {
        assert_eq!(raised(Finish::Failed, "page-audit"), [true, false]);
        assert_eq!(raised(Finish::Failed, "rank"), [true, false]);
    }

    #[test]
    fn a_completed_run_is_compared_only_when_it_looked_for_a_place() {
        assert_eq!(raised(Finish::Completed, "rank"), [false, true]);
        assert_eq!(raised(Finish::Completed, "page-audit"), [false, false]);
    }
}
