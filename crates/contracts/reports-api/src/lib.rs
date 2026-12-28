// SPDX-License-Identifier: Apache-2.0
//! What other modules read of the reports of a project, `reports.project@1`.
//!
//! The module `reports` groups the classified answers of a project as a report definition says. Others read the one
//! report every installation has, the topic gaps: the buyer questions where a complete source list cited a competing
//! site and no page of the project. The chat of `research` tells a person about them. With the feature `testing` there
//! is a fake in memory and the suite that the fake and the module both pass.

mod report;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
pub use ever_pinler_projects_api::{ProjectId, project_not_found};
pub use ever_pinler_research_data_api::{Bucket, RunId};

pub use report::{
    DEFAULT_EVIDENCE, DEFAULT_GROUPS, MAX_EVIDENCE, MAX_GROUPS, ReportEvidence, ReportGroup,
    TOPIC_GAPS, TopicGaps, TopicGapsAsked,
};

contract! {
    /// The reports of the projects of the workspace a call is for. Every operation only reads.
    pub trait Reports = "reports.project" @ 1, Service {
        /// The report [`TOPIC_GAPS`] of a project of this workspace, or [`project_not_found`]: the questions with the
        /// most samples first, each with its newest evidence, and the samples of the project in every bucket.
        fn topic_gaps(TopicGapsAsked) -> Result<TopicGaps, Problem> as "topic-gaps", resend Safe;
    }
}
