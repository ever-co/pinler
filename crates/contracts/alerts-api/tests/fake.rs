// SPDX-License-Identifier: Apache-2.0
//! The fake of `alerts.rules@1` reads the rules of every workspace from its file, answers each project with an enabled
//! rule once, and refuses a call for a workspace, as the module does.

use ever_pinler_alerts_api::testing::FakeAlertRules;
use ever_pinler_alerts_api::{AlertKind, AlertRules, ProjectId, WatchedProject};
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::CallId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::Duration;

const FIRST: ProjectId = ProjectId(CountedIds::nth(0xA001));
const PAUSED: ProjectId = ProjectId(CountedIds::nth(0xA002));
const BIRCH: ProjectId = ProjectId(CountedIds::nth(0xA003));

fn installation() -> Call {
    Call::new(CallId(CountedIds::nth(0xCA11)), TEST_NOW + Duration::MINUTE)
}

const fn kind(name: &'static str) -> AlertKind {
    AlertKind::from_static(name)
}

#[tokio::test]
async fn each_project_with_an_enabled_rule_comes_once_with_its_workspace() {
    let rules = FakeAlertRules::sample().expect("the sample");
    let [acme, birch] = two_workspaces();
    let weekly = rules
        .projects_with_enabled(&installation(), kind("submissions-weekly"))
        .await
        .expect("an answer");
    let expected = [
        WatchedProject {
            workspace: acme.id,
            project: FIRST,
        },
        WatchedProject {
            workspace: birch.id,
            project: BIRCH,
        },
    ];
    assert_eq!(weekly, expected, "two rules of one project count once");
    let failed = rules
        .projects_with_enabled(&installation(), kind("run-failed"))
        .await
        .expect("an answer");
    assert_eq!(
        failed.iter().map(|one| one.project).collect::<Vec<_>>(),
        [BIRCH]
    );
    let nobody = rules
        .projects_with_enabled(&installation(), kind("mention-live"))
        .await
        .expect("an answer");
    assert_eq!(nobody, Vec::new());
    let asked = [
        "projects-with-enabled submissions-weekly",
        "projects-with-enabled run-failed",
        "projects-with-enabled mention-live",
    ];
    assert_eq!(rules.asked(), asked);
}

#[tokio::test]
async fn a_paused_rule_counts_for_nothing_until_it_is_resumed() {
    let rules = FakeAlertRules::sample().expect("the sample");
    let weekly = kind("submissions-weekly");
    let projects = |answer: Vec<WatchedProject>| -> Vec<ProjectId> {
        answer.into_iter().map(|one| one.project).collect()
    };
    let before = rules
        .projects_with_enabled(&installation(), weekly.clone())
        .await
        .expect("an answer");
    assert!(!projects(before).contains(&PAUSED));
    rules.set_enabled(PAUSED, &weekly, true);
    rules.set_enabled(BIRCH, &weekly, false);
    let after = rules
        .projects_with_enabled(&installation(), weekly)
        .await
        .expect("an answer");
    assert_eq!(projects(after), [FIRST, PAUSED]);
}

#[tokio::test]
async fn a_call_for_a_workspace_is_refused() {
    let rules = FakeAlertRules::sample().expect("the sample");
    let [acme, _] = two_workspaces();
    let refused = rules
        .projects_with_enabled(&call_in(&acme), kind("submissions-weekly"))
        .await
        .expect_err("refused");
    assert_eq!(refused.code, "installation_only");
    assert_eq!(rules.asked(), Vec::<String>::new());
}
