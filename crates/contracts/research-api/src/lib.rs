// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `research` to do, `research.runs@1`, and the event of a finished run.
//!
//! What a caller may count on:
//!
//! - A project of another workspace is not found, in the words for one that does not exist. A job without a person gets
//!   the same: its call names the workspace it works for.
//! - A run another module starts is a run like any other. Its supplier, the demo and the limit of a visitor refuse it in
//!   the words a person reads, it counts in the month of the workspace, and it stands in the list of runs.
//! - A start takes a request key. The same key with the same request answers the run made before, and with another
//!   request it is refused. Modules share their keys, so a key begins with the name of its module. The keys of people
//!   are others.
//! - Every run that ends sends [`RunFinished`], whichever way it ended, so nobody has to ask again until it does.
//! - What Pinler observed itself is recorded as a completed run of the supplier [`PINLER`], once per id the caller chose.
//! - What takes the transaction of its caller is kept with it and undone with it.
//!
//! The stored data itself is read through `research.data@1`. With the feature `testing` there is a fake that reads its
//! answers from a file and keeps what it was asked.

mod chat;
mod event;
mod questions;
mod runs;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::problem::Problem;
pub use ever_pinler_projects_api::{ProjectId, project_not_found};
pub use ever_pinler_research_data_api::{
    ActionId, BriefId, EstimateId, Observation, Observed, Priority, Recommendation, Run, RunId,
    RunStatus, ScheduleId, WatchId, run_not_found,
};

pub use chat::{
    ActionItem, ActionStatus, AnswerCoverage, Brief, Figures, FiguresAsked, LARGEST_LIST,
    LONGEST_FIGURE_DAYS, ListAsked, RankLine, RankSample, RankStatus, RunCounts, Watch,
};
pub use event::{Finish, RunFinished};
pub use questions::{
    ANSWERS, Estimate, HistoricalCost, LONGEST_INTERVAL, MAX_QUESTIONS, QUESTION_CONTEXT,
    QuestionRoutes, QuestionsAsked, Route, SHORTEST_INTERVAL, TrackAction, TrackAsked,
    TrackOutcome, TrackPlan, TrackStep, Tracked, question_of,
};
pub use runs::{
    LONGEST_KEY, MAX_IDS, NewestAsked, PINLER, PreviousAsked, RankEvidence, RankFinding, RecordRun,
    RunHeader, StartRun, check_ids,
};

/// What a person reads who estimates or saves an operation no supplier has.
pub const UNKNOWN_OPERATION: &str = "Unknown research operation.";

/// What a person reads who starts or tracks an operation the supplier does not have.
pub const UNSUPPORTED_OPERATION: &str = "The selected provider does not support this capability.";

contract! {
    /// The runs of the projects of the workspace a call is for.
    pub trait Research = "research.runs" @ 1, Service {
        /// Stores a run and queues it, or answers the run of a repeated key as it is now. Refuses a key another
        /// request used, an operation the supplier does not have with [`UNSUPPORTED_OPERATION`], and whatever the
        /// supplier, the demo or the visitor's limit refuse. The month's limit is asked when the run is, and a run it
        /// refuses fails with its sentence. A repeat without a key would start a second run.
        fn start(StartRun) -> Result<Run, Problem> as "start", resend Never;
        /// Stores what Pinler observed as a completed run of [`PINLER`] in the transaction of the caller, keeps each
        /// of its recommendations as an open action of priority medium unless it names another, and sends
        /// [`RunFinished`] with its trigger. A second record with one id changes nothing.
        fn record(in transaction, RecordRun) -> Result<Nothing, Problem> as "record", resend Safe;
        /// The runs with these ids, at most [`MAX_IDS`], in the order asked and each once. A run of another workspace
        /// is left out.
        fn runs(Vec<RunId>) -> Vec<RunHeader> as "runs", resend Safe;
        /// The rank findings of a run, or [`run_not_found`].
        fn rank_evidence(RunId) -> Result<RankEvidence, Problem> as "rank-evidence", resend Safe;
        /// The newest completed run of the series completed before the moment, then by id, or nothing.
        fn previous_completed(PreviousAsked) -> Result<Option<RunHeader>, Problem>
            as "previous-completed", resend Safe;
        /// The newest completed run of the operation, with its findings, or nothing.
        fn newest(NewestAsked) -> Result<Option<Run>, Problem> as "newest", resend Safe;
        /// Each question once, in the order asked, with the watches of [`ANSWERS`] that ask it and their schedules.
        fn question_routes(QuestionsAsked) -> Result<Vec<QuestionRoutes>, Problem> as "question-routes", resend Safe;
        /// Pauses, in the transaction of the caller, the running schedules that ask these questions, and says how
        /// many. Nothing is deleted; a person resumes them under Schedules.
        fn pause(in transaction, QuestionsAsked) -> Result<u64, Problem> as "pause", resend Safe;
        /// What tracking the questions would do, and the stored estimate of one run of the first of them. Refuses
        /// what a start of that run would refuse, and a route that only imports an answer somebody has.
        fn plan(TrackAsked) -> Result<TrackPlan, Problem> as "plan", resend Safe;
        /// Tracks the questions in the transaction of the caller: watches and schedules made, scheduled or updated.
        /// A repeat finds them tracked and does nothing more. It asks nothing about the supplier, because that would
        /// need a second connection: the caller asks `plan` first, which refuses what cannot be asked.
        fn track(in transaction, TrackAsked) -> Result<TrackOutcome, Problem> as "track", resend Safe;
        /// The figures of the last days.
        fn figures(FiguresAsked) -> Result<Figures, Problem> as "figures", resend Safe;
        /// The newest runs in any state, with their findings, then by id.
        fn recent_runs(ListAsked) -> Result<Vec<Run>, Problem> as "recent-runs", resend Safe;
        /// The newest actions, then by id.
        fn actions(ListAsked) -> Result<Vec<ActionItem>, Problem> as "actions", resend Safe;
        /// The newest watches, then by id.
        fn watchlist(ListAsked) -> Result<Vec<Watch>, Problem> as "watchlist", resend Safe;
        /// The newest briefs, then by id.
        fn briefs(ListAsked) -> Result<Vec<Brief>, Problem> as "briefs", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::{Value, json};
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_run_is_started_once_and_the_rest_may_be_repeated() {
        let operations = <dyn Research as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("start", Resend::Never, false),
            ("record", Resend::Safe, true),
            ("runs", Resend::Safe, false),
            ("rank-evidence", Resend::Safe, false),
            ("previous-completed", Resend::Safe, false),
            ("newest", Resend::Safe, false),
            ("question-routes", Resend::Safe, false),
            ("pause", Resend::Safe, true),
            ("plan", Resend::Safe, false),
            ("track", Resend::Safe, true),
            ("figures", Resend::Safe, false),
            ("recent-runs", Resend::Safe, false),
            ("actions", Resend::Safe, false),
            ("watchlist", Resend::Safe, false),
            ("briefs", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn Research as Contract>::CONTRACT.to_string();
        assert_eq!(name, "research.runs@1");
    }

    #[test]
    fn tracking_takes_questions_at_an_interval() {
        let request = |prompt: Value| {
            let mut input = serde_json::Map::new();
            input.insert("prompt".to_owned(), prompt);
            input
        };
        let asked = |requests, interval_minutes| TrackAsked {
            project: ProjectId(Uuid::nil()),
            provider: "made-up-answers".to_owned(),
            requests,
            interval_minutes,
        };
        let one = vec![request(json!("best salon booking app"))];
        assert_eq!(asked(one.clone(), SHORTEST_INTERVAL).check(), Ok(()));
        assert_eq!(asked(one.clone(), LONGEST_INTERVAL).check(), Ok(()));
        let wrong = [
            asked(one.clone(), SHORTEST_INTERVAL - 1),
            asked(one.clone(), LONGEST_INTERVAL + 1),
            asked(vec![request(json!(3))], 60),
            asked(vec![request(json!("q")); MAX_QUESTIONS + 1], 60),
        ];
        for refused in wrong {
            let error = refused.check().expect_err("refused");
            assert_eq!(error.code, "invalid_tracking");
        }
    }

    #[test]
    fn a_record_names_what_it_observed() {
        let record = RecordRun {
            id: RunId(Uuid::nil()),
            project: ProjectId(Uuid::nil()),
            capability: "listing-check".to_owned(),
            series_key: "listing:1".to_owned(),
            input: serde_json::Map::new(),
            observations: Vec::new(),
            recommendations: Vec::new(),
            at: time::OffsetDateTime::UNIX_EPOCH,
            trigger: None,
        };
        assert_eq!(record.check(), Ok(()));
        let unseen = RecordRun {
            recommendations: vec![Recommendation {
                priority: None,
                title: "Refresh the page".to_owned(),
                reason: "It lost clicks.".to_owned(),
                evidence: vec![0],
            }],
            ..record.clone()
        };
        assert_eq!(unseen.check().expect_err("refused").code, "invalid_record");
        let blank = RecordRun {
            series_key: " ".to_owned(),
            ..record
        };
        assert_eq!(blank.check().expect_err("refused").code, "invalid_record");
    }
}
