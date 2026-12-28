// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert this module raises. Each comes with a run it records through `research`, whose finished run names
//! the kind; the module of alerts turns it into one alert per rule.

use ever_pinler_core::name::AlertKind;
use ever_pinler_module_api::{AlertDecl, Occasion};
use ever_pinler_research_api::RunFinished;

use crate::domain::threads::notices::{DRAFTED, MENTION_LIVE, MENTION_REMOVED, NEEDS_YOU};

/// The kinds, as the page of alerts lists them.
pub(crate) fn declared() -> Vec<AlertDecl> {
    vec![
        named(NEEDS_YOU, "Reply needs you"),
        named(DRAFTED, "Draft ready"),
        named(MENTION_LIVE, "Mention live"),
        named(MENTION_REMOVED, "Mention removed"),
    ]
}

/// A kind raised by a finished run that names it.
fn named(kind: &'static str, title: &str) -> AlertDecl {
    AlertDecl::on::<RunFinished>(AlertKind::from_static(kind), title, move |run| {
        let raised = run.trigger.as_deref() == Some(kind);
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

    /// What each kind says to a run that names this one.
    fn occasions(trigger: &str) -> Vec<Option<Occasion>> {
        let finished = RunFinished {
            run_id: RunId(Uuid::max()),
            project_id: ProjectId(Uuid::nil()),
            status: Finish::Completed,
            capability: "a look".to_owned(),
            completed_at: OffsetDateTime::UNIX_EPOCH,
            trigger: Some(trigger.to_owned()),
        };
        let at = OffsetDateTime::UNIX_EPOCH;
        let envelope = EventEnvelope::wrap(EventId(Uuid::nil()), at, None, &finished);
        let envelope = envelope.expect("the event");
        let kinds = declared();
        let said = kinds.iter().map(|kind| kind.occasion(&envelope));
        said.map(|said| said.expect("a readable event")).collect()
    }

    #[test]
    fn a_kind_is_raised_by_the_run_that_names_it() {
        let occasion = Occasion::of_run(Uuid::nil(), Uuid::max(), OffsetDateTime::UNIX_EPOCH);
        for (index, kind) in [NEEDS_YOU, DRAFTED, MENTION_LIVE, MENTION_REMOVED]
            .into_iter()
            .enumerate()
        {
            let mut expected = vec![None; declared().len()];
            expected[index] = Some(occasion.clone());
            assert_eq!(occasions(kind), expected, "{kind}");
        }
        assert_eq!(occasions("listing-removed"), vec![None; declared().len()]);
    }
}
