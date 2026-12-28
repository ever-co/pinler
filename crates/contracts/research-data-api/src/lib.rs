// SPDX-License-Identifier: Apache-2.0
//! What other modules read of the stored research, `research.data@1`.
//!
//! The module `research` stores runs with their findings, and typed rows made from them when a run completes. Nobody
//! else reads its tables. Every operation only reads, and may be asked again.
//!
//! What a caller may count on:
//!
//! - It names a project and gets what the workspace of the call owns. A project of another workspace is not found, in
//!   the words for one that does not exist. A job without a person gets the same: its call names the workspace it works
//!   for, and a call without one is refused.
//! - The two operations that take [`AnswerScope`]s are the exception. They read these projects in whichever workspace
//!   they are, because a report may show the projects others shared with it. The caller checks that right first.
//! - A completed run and what is counted of it are there when its end is told, with `research.run.finished.v1`.
//! - A captured answer counts once, at the first run that brought it, also when later runs bring the same capture.
//! - A copy made with [`ResearchData::answers_after`] gets every stored answer once, in the order stored.
//!
//! With the feature `testing` there is a fake that reads its answers from a file and keeps what it was asked, and the
//! suite that the fake and the module both pass.

mod answers;
mod audits;
mod citations;
mod ids;
mod ranks;
mod run;
mod sites;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
pub use ever_pinler_projects_api::{ProjectId, project_not_found};
pub use ever_pinler_research_provider_api::{
    Cost, Observation, Observed, Priority, Recommendation,
};

pub use answers::{
    AnswerLink, AnswersAfterAsked, AnswersPage, CapturedBy, LARGEST_ANSWER_PAGE, StoredAnswer,
    unknown_cursor,
};
pub use audits::{
    AuditDays, AuditEvidence, AuditEvidenceAsked, AuditHeader, AuditHeadersAsked, AuditPage,
    AuditPageAsked, AuditScope, DAYS_BACKWARDS, LARGEST_AUDIT_PAGE, MAX_AUDIT_IDS, TOO_MANY_AUDITS,
};
pub use citations::{
    AnswerScope, Bucket, BucketCount, CITATION_WINDOW_DAYS, CitedPage, CitedPageAsked, CitedPages,
    CitedPagesAsked, CitedSite, ClassifiedAnswer, ClassifiedAsked, LARGEST_CITED_PAGE_LIST,
    LONGEST_CITED_PAGE_DAYS, PageOwner, QUESTIONS_PER_PAGE, WRONG_CITED_PAGE_DAYS, is_page_id,
};
pub use ids::{ActionId, BriefId, EstimateId, RunId, ScheduleId, WatchId};
pub use ranks::{MAX_RANK_PROJECTS, MAX_RANK_SPANS, ProjectRanks, RankCounts, RankSpansAsked};
pub use run::{CompletedRunsAsked, MAX_RUNS, Run, RunAsked, RunOrder, RunStatus, run_not_found};
pub use sites::{SiteReading, SiteReadings, SiteReadingsAsked};

contract! {
    /// The stored research of the projects a caller may see. Every operation only reads.
    pub trait ResearchData = "research.data" @ 1, Service {
        /// The sites answers of the last [`CITATION_WINDOW_DAYS`] days up to now cited, the most cited first, then by
        /// site. Only first captures count.
        fn cited_sites(ProjectId) -> Result<Vec<CitedSite>, Problem> as "cited-sites", resend Safe;
        /// The newest readings of the sites asked, in the order asked. A site without any reading is left out.
        fn site_readings(SiteReadingsAsked) -> Result<Vec<SiteReadings>, Problem> as "site-readings", resend Safe;
        /// The first captures of answers to questions of these projects, each with its bucket: by project in the
        /// order asked, then the newest run first, then by run and position.
        fn classified_answers(ClassifiedAsked) -> Vec<ClassifiedAnswer> as "classified-answers", resend Safe;
        /// How many first captures of these projects fall in each bucket: by project in the order asked, then in the
        /// order of [`Bucket::ALL`].
        fn bucket_counts(Vec<AnswerScope>) -> Vec<BucketCount> as "bucket-counts", resend Safe;
        /// One page of the pages answers of the citing buckets cited, and how many there are.
        fn cited_pages(CitedPagesAsked) -> Result<CitedPages, Problem> as "cited-pages", resend Safe;
        /// The address behind the id of a page answers cited at any time, or nothing.
        fn cited_page(CitedPageAsked) -> Result<Option<String>, Problem> as "cited-page", resend Safe;
        /// The newest completed runs of some operations, with their input and findings.
        fn completed_runs(CompletedRunsAsked) -> Result<Vec<Run>, Problem> as "completed-runs", resend Safe;
        /// One run in any state, or [`run_not_found`].
        fn run(RunAsked) -> Result<Run, Problem> as "run", resend Safe;
        /// Every page audit in any state, the newest first, then by id descending.
        fn audit_headers(AuditHeadersAsked) -> Result<Vec<AuditHeader>, Problem> as "audit-headers", resend Safe;
        /// A page of page audits with their findings, the newest first, then by id descending.
        fn audit_page(AuditPageAsked) -> Result<AuditPage, Problem> as "audit-page", resend Safe;
        /// The page audits with these ids, the newest first. An id of no audit of the project is left out.
        fn audit_evidence(AuditEvidenceAsked) -> Result<Vec<AuditEvidence>, Problem> as "audit-evidence", resend Safe;
        /// The stored answers after a cursor, each once, in the order stored, with a cursor to go on from.
        fn answers_after(AnswersAfterAsked) -> Result<AnswersPage, Problem> as "answers-after", resend Safe;
        /// How many keywords of each project stood in each group of positions, for each span. A keyword of one supplier
        /// and series counts once a span, at the newest reading in it that says where it stood or that it was not there.
        /// Only first captures count. A project of another workspace, or without such a reading in these spans, is left
        /// out; the others come in the order asked. It costs the same for one project as for all of them.
        fn rank_spans(RankSpansAsked) -> Vec<ProjectRanks> as "rank-spans", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;
    use time::macros::{date, datetime};
    use uuid::Uuid;

    use super::*;

    #[test]
    fn thirteen_operations_only_read() {
        let operations = <dyn ResearchData as Contract>::operations();
        let names: Vec<&str> = operations.iter().map(|one| one.name.as_str()).collect();
        let expected = [
            "cited-sites",
            "site-readings",
            "classified-answers",
            "bucket-counts",
            "cited-pages",
            "cited-page",
            "completed-runs",
            "run",
            "audit-headers",
            "audit-page",
            "audit-evidence",
            "answers-after",
            "rank-spans",
        ];
        assert_eq!(names, expected);
        assert!(operations.iter().all(|one| one.resend == Resend::Safe));
        assert!(operations.iter().all(|one| !one.in_transaction));
        let name = <dyn ResearchData as Contract>::CONTRACT.to_string();
        assert_eq!(name, "research.data@1");
    }

    #[test]
    fn buckets_are_written_as_the_old_reports_wrote_them() {
        let written = serde_json::to_value(Bucket::ALL).expect("JSON");
        let expected = json!([
            "competing-no-owned",
            "owned-cited",
            "other-sources",
            "empty-list",
            "partial-list",
            "missing-list",
            "unattributed",
            "no-answer"
        ]);
        assert_eq!(written, expected);
    }

    #[test]
    fn days_of_cited_pages_run_from_one_to_a_year() {
        let asked = |days: u32, limit: u32| CitedPagesAsked {
            project: ProjectId(Uuid::nil()),
            days,
            owner: None,
            competitor_sites: Vec::new(),
            limit,
            offset: 0,
            page_id: None,
        };
        assert_eq!(asked(1, 20).check(), Ok(Ok(())));
        assert_eq!(asked(365, 500).check(), Ok(Ok(())));
        for wrong in [0, 366] {
            let refused = asked(wrong, 20).check().expect("an answer");
            assert_eq!(refused, Err(Problem::bad_request(WRONG_CITED_PAGE_DAYS)));
        }
        let too_long = asked(30, 501).check().expect_err("for the log");
        assert_eq!(too_long.code, "out_of_range");
    }

    #[test]
    fn audit_days_hold_the_last_day_whole() {
        let days = AuditDays {
            from: Some(date!(2026 - 02 - 10)),
            to: Some(date!(2026 - 02 - 15)),
        };
        assert_eq!(days.check(), Ok(()));
        assert!(days.holds(datetime!(2026-02-10 00:00 UTC)));
        assert!(days.holds(datetime!(2026-02-15 23:59:59.999999 UTC)));
        assert!(!days.holds(datetime!(2026-02-16 00:00 UTC)));
        let backwards = AuditDays {
            from: days.to,
            to: days.from,
        };
        assert_eq!(backwards.check(), Err(Problem::bad_request(DAYS_BACKWARDS)));
        let written = serde_json::to_value(AuditHeadersAsked {
            project: ProjectId(Uuid::nil()),
            series: None,
            days,
        })
        .expect("JSON");
        let expected = json!({
            "project": "00000000-0000-0000-0000-000000000000",
            "from": "2026-02-10",
            "to": "2026-02-15",
        });
        assert_eq!(written, expected);
    }

    #[test]
    fn an_id_of_a_cited_page_is_sha_256_in_hex() {
        assert!(is_page_id(&"a1".repeat(32)));
        assert!(!is_page_id(&"A1".repeat(32)));
        assert!(!is_page_id(&"a1".repeat(31)));
        assert!(!is_page_id("not an id"));
    }
}
