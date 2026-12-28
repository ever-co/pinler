// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `audits.history@1` holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_history_reads_as_the_contract_says() {
//!     conformance::history(&ModuleBench::new().await).await;
//! }
//! ```

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::principal::Workspace;
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};
use uuid::Uuid;

use crate::{AuditHistory, AuditsAsked, CompletedAudit, MOST_AUDITS, ProjectId};

/// The audits a suite asks about, all of one project of the first of the two workspaces.
#[derive(Debug, Clone, Copy)]
pub struct Made {
    /// The project of the audits.
    pub project: ProjectId,
    /// Another project of the workspace.
    pub other_project: ProjectId,
    /// A completed audit.
    pub earlier: Uuid,
    /// A later completed one that covered the same.
    pub later: Uuid,
    /// One completed after both that covered something else.
    pub other_scope: Uuid,
    /// One that still runs.
    pub running: Uuid,
}

/// What a suite needs of the thing it tests: its service, and the audits to ask about.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn history(&self) -> Arc<dyn AuditHistory>;

    /// The audits, made once.
    fn made(&self) -> Made;
}

async fn ask(
    bench: &impl Bench,
    workspace: &Workspace,
    project: ProjectId,
    audits: Vec<Uuid>,
) -> Answer<Vec<CompletedAudit>> {
    let asked = AuditsAsked { project, audits };
    let history = bench.history();
    history.completed(&call_in(workspace), asked).await
}

fn ids(found: &[CompletedAudit]) -> Vec<Uuid> {
    found.iter().map(|audit| audit.id).collect()
}

/// Completed audits come the oldest first, and the text of what they covered says which can be compared.
pub async fn order(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let made = bench.made();
    let asked = vec![made.other_scope, made.later, made.earlier];
    let found = ask(bench, &acme, made.project, asked).await;
    let found = found.expect("audits");
    assert_eq!(ids(&found), [made.earlier, made.later, made.other_scope]);
    assert!(found[0].created_at < found[1].created_at);
    assert_eq!(found[0].scope, found[1].scope, "they can be compared");
    assert_ne!(found[1].scope, found[2].scope, "they cannot");
}

/// What is no completed audit of the project is left out, and an audit named twice comes once.
pub async fn left_out(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let made = bench.made();
    let nobody = CountedIds::nth(0xDEAD);
    let asked = vec![made.running, nobody, made.later, made.later];
    let found = ask(bench, &acme, made.project, asked).await;
    assert_eq!(ids(&found.expect("audits")), [made.later]);
    let later = || vec![made.later];
    let nothing = [
        ask(bench, &acme, made.project, Vec::new()).await,
        ask(bench, &acme, made.other_project, later()).await,
        ask(bench, &birch, made.project, later()).await,
    ];
    for answer in nothing {
        assert_eq!(answer.expect("an answer"), []);
    }
}

/// More audits than one question holds are refused before anything is read.
pub async fn limits(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let made = bench.made();
    let most = vec![made.earlier; MOST_AUDITS];
    let taken = ask(bench, &acme, made.project, most.clone()).await;
    assert!(taken.is_ok());
    let more = [most, vec![made.later]].concat();
    let refused = ask(bench, &acme, made.project, more).await;
    assert!(refused.is_err());
}

/// The whole suite.
pub async fn history(bench: &impl Bench) {
    order(bench).await;
    left_out(bench).await;
    limits(bench).await;
}
