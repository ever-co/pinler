// SPDX-License-Identifier: Apache-2.0
//! The service `attribution.goals@1`.

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;

use crate::figures::{AskGroups, AskReached, AskRecords, GroupsTold, Reached, RecordsTold};
use crate::goal::Goal;
use crate::told::{AskWays, WaysTold};

contract! {
    /// What other parts read of the goals of a project and of what brought their results. A part that shows a number shows
    /// the source and the days that come with it, and the reason where there is no number.
    ///
    /// Where a question names no goal, the goal of the project is meant. Without one it is refused with
    /// [`no_project_goal`](crate::no_project_goal), and a goal that is not in the project with
    /// [`goal_not_found`](crate::goal_not_found). A goal nobody counts, or that another service only counts for each day, has
    /// no single results: then [`not_measured`](crate::not_measured) says why, and never a 0.
    pub trait Goals = "attribution.goals" @ 1, Service {
        /// The goals of a project, its own first and those that are hidden last. A project nobody knows here has none.
        fn list(ProjectId) -> Vec<Goal> as "list", resend Safe;
        /// The goal of the project, if it has one.
        fn project_goal(ProjectId) -> Option<Goal> as "project-goal", resend Safe;
        /// What came of some records.
        fn of_records(AskRecords) -> Result<RecordsTold, Problem> as "of-records", resend Safe;
        /// Whether something made a difference, for people who were divided by chance. Groups that are not kept any more
        /// are refused with [`people_not_kept`](crate::people_not_kept).
        fn of_groups(AskGroups) -> Result<GroupsTold, Problem> as "of-groups", resend Safe;
        /// Who of these people reached a goal since a moment, in the order in which they did. Who did not is left out.
        fn reached_by(AskReached) -> Result<Vec<Reached>, Problem> as "reached-by", resend Safe;
        /// How people came, without the single records.
        fn ways(AskWays) -> Result<WaysTold, Problem> as "ways", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn every_question_can_be_asked_again() {
        let operations = <dyn Goals as Contract>::operations();
        let names: Vec<&str> = operations.iter().map(|one| one.name.as_str()).collect();
        let expected = [
            "list",
            "project-goal",
            "of-records",
            "of-groups",
            "reached-by",
            "ways",
        ];
        assert_eq!(names, expected);
        for operation in &operations {
            assert_eq!(operation.resend, Resend::Safe);
            assert!(!operation.in_transaction, "{}", operation.name);
        }
        let name = <dyn Goals as Contract>::CONTRACT.to_string();
        assert_eq!(name, "attribution.goals@1");
    }
}
