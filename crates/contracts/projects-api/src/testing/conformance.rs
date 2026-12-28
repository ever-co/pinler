// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn projects_stay_in_their_workspace() {
//!     conformance::reading(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any project. Whether a held project makes a second caller wait is not
//! part of it, because nothing waits in memory: the module proves that on its database.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_identity_api::testing::{FakeIdentity, visitor};
use ever_pinler_test_utils::{CountedIds, Transactions, call_in, two_workspaces};

use super::new_project;
use crate::{
    Hold, HoldProject, MAX_IDS, MAX_PAGE, NewProject, Project, ProjectId, ProjectPage, Projects,
    TimeZone, UTC,
};

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn projects(&self) -> Arc<dyn Projects>;

    /// The people the service under test knows. It asks them for the place of a visitor.
    fn identity(&self) -> &FakeIdentity;

    /// Makes sure that this workspace exists.
    async fn add_workspace(&self, workspace: &Workspace);

    /// Chooses the time zone of a project of this workspace as a person does, or takes the choice back.
    async fn choose_time_zone(&self, workspace: &Workspace, id: ProjectId, name: Option<&str>);
}

async fn made(bench: &impl Bench, workspace: &Workspace, details: NewProject) -> Project {
    let projects = bench.projects();
    let answer = projects.create(&call_in(workspace), details).await;
    answer.expect("an answer").expect("a project")
}

/// Acme with three projects and Birch with one.
async fn filled(bench: &impl Bench) -> ([Workspace; 2], [Project; 3], Project) {
    let [acme, birch] = two_workspaces();
    bench.add_workspace(&acme).await;
    bench.add_workspace(&birch).await;
    let first = made(bench, &acme, new_project(1)).await;
    let second = made(bench, &acme, new_project(2)).await;
    let other = made(bench, &birch, new_project(1)).await;
    let third = made(bench, &acme, new_project(3)).await;
    ([acme, birch], [first, second, third], other)
}

/// A project of another workspace is not found, in the words for one that does not exist.
fn assert_not_found(answer: Result<Project, Problem>) {
    let refused = answer.expect_err("nobody learns that it exists");
    let expected = Problem::not_found("Project was not found.");
    assert_eq!(refused, expected);
}

/// Projects are found in their own workspace only.
pub async fn reading(bench: &impl Bench) {
    let projects = bench.projects();
    let ([acme, birch], own, other) = filled(bench).await;
    let nobody = ProjectId(CountedIds::nth(7));
    let call = call_in(&acme);

    for project in &own {
        let found = projects.find(&call, project.id).await.expect("an answer");
        assert_eq!(found.as_ref(), Ok(project));
    }
    for id in [other.id, nobody] {
        assert_not_found(projects.find(&call, id).await.expect("an answer"));
    }

    let asked = vec![other.id, nobody, own[2].id, other.id, own[0].id];
    let found = projects.find_in_any_workspace(&call, asked).await;
    let expected = [other.clone(), own[2].clone(), own[0].clone()];
    assert_eq!(found.expect("an answer"), expected);
    let none = projects.find_in_any_workspace(&call, vec![nobody; MAX_IDS]);
    assert_eq!(none.await.expect("an answer"), []);
    let too_many = vec![nobody; MAX_IDS + 1];
    let too_many = projects.find_in_any_workspace(&call, too_many).await;
    assert_eq!(too_many.expect_err("refused").code, "too_many");

    let workspace = projects.workspace_of(&call, other.id).await;
    assert_eq!(workspace.expect("an answer"), Some(birch.id));
    let workspace = projects.workspace_of(&call, nobody).await;
    assert_eq!(workspace.expect("an answer"), None);

    let nowhere = Call {
        workspace: None,
        ..call
    };
    let refused = projects.find(&nowhere, own[0].id).await;
    assert_eq!(refused.expect_err("whose?").code, "no_workspace");
    let workspace = projects.workspace_of(&nowhere, own[0].id).await;
    assert_eq!(workspace.expect("an answer"), Some(acme.id));
}

/// The list starts with the newest project and has pages.
pub async fn listing(bench: &impl Bench) {
    let projects = bench.projects();
    let ([acme, birch], [first, second, third], other) = filled(bench).await;
    let call = call_in(&acme);
    let list = async |limit, offset| {
        let page = ProjectPage { limit, offset };
        let listed = projects.list(&call, page).await;
        listed.expect("an answer")
    };

    let all = [third.clone(), second.clone(), first.clone()];
    assert_eq!(list(MAX_PAGE, 0).await, all);
    assert_eq!(list(2, 0).await, all[..2]);
    assert_eq!(list(2, 2).await, all[2..]);
    assert_eq!(list(2, 3).await, []);
    for limit in [0, MAX_PAGE + 1] {
        let page = ProjectPage { limit, offset: 0 };
        let refused = projects.list(&call, page).await;
        assert_eq!(refused.expect_err("refused").code, "out_of_range");
    }
    let in_birch = call_in(&birch);
    let listed = projects.list(&in_birch, ProjectPage::default()).await;
    assert_eq!(listed.expect("an answer"), [other]);

    let count = projects.count(&call, Nothing {}).await;
    assert_eq!(count.expect("an answer"), 3);
    let empty = visitor(1).own_workspace;
    let count = projects.count(&call_in(&empty), Nothing {}).await;
    assert_eq!(count.expect("an answer"), 0);
}

/// A project is made with the details somebody gave, or with none of them.
pub async fn creating(bench: &impl Bench) {
    let projects = bench.projects();
    let [acme, _] = two_workspaces();
    bench.add_workspace(&acme).await;
    let call = call_in(&acme);

    let details = NewProject {
        name: " Acme Shop ".to_owned(),
        domain: "Shop.Example.com".to_owned(),
        market: Some("DE".to_owned()),
        language: Some("de".to_owned()),
    };
    let project = made(bench, &acme, details).await;
    assert_eq!(project.workspace_id, acme.id);
    assert_eq!(
        (project.name.as_str(), project.domain.as_str()),
        ("Acme Shop", "shop.example.com")
    );
    assert_eq!(
        (project.market.as_str(), project.language.as_str()),
        ("DE", "de")
    );
    let plain = made(bench, &acme, new_project(1)).await;
    assert_eq!(
        (plain.market.as_str(), plain.language.as_str()),
        ("US", "en")
    );
    assert_ne!(plain.id, project.id);

    let wrong = NewProject {
        name: String::new(),
        domain: "localhost".to_owned(),
        ..NewProject::default()
    };
    let expected = wrong.clone().check().expect_err("two mistakes");
    let refused = projects.create(&call, wrong).await.expect("an answer");
    assert_eq!(refused, Err(expected));
    let count = projects.count(&call, Nothing {}).await;
    assert_eq!(count.expect("an answer"), 2);
    visitors_make_three(bench).await;
}

async fn visitors_make_three(bench: &impl Bench) {
    let projects = bench.projects();
    let guest = visitor(1);
    bench.identity().add_person(guest.clone());
    let workspace = guest.own_workspace;
    bench.add_workspace(&workspace).await;
    let call = call_in(&workspace);

    let wrong = NewProject::default();
    let refused = projects.create(&call, wrong).await.expect("an answer");
    refused.expect_err("no name, no domain, and no place taken");
    for count in 1..=3 {
        made(bench, &workspace, new_project(count)).await;
    }
    let refused = projects.create(&call, new_project(4)).await;
    let refused = refused.expect("an answer").expect_err("the fourth");
    assert_eq!(
        (refused.status, refused.code.as_ref()),
        (403, "ACCOUNT_REQUIRED")
    );
    assert_eq!(refused.message, "Sign up to create more than 3 projects.");
    let count = projects.count(&call, Nothing {}).await;
    assert_eq!(count.expect("an answer"), 3);
}

/// A project is held in the transaction of the caller, and only by its own workspace.
pub async fn holding(bench: &impl Bench) {
    let projects = bench.projects();
    let ([acme, _], [own, ..], other) = filled(bench).await;
    let call = call_in(&acme);
    for hold in [Hold::Shared, Hold::Alone] {
        let transaction = bench.begin(acme.id).await;
        let asked = HoldProject { id: own.id, hold };
        let held = projects.hold(&call, &transaction, asked).await;
        assert_eq!(held.expect("an answer").as_ref(), Ok(&own));
        let asked = HoldProject { id: other.id, hold };
        let held = projects.hold(&call, &transaction, asked).await;
        assert_not_found(held.expect("an answer"));
        bench.keep(transaction).await;
    }
}

/// A project goes by UTC until somebody chooses a time zone, and only its own workspace learns which.
pub async fn time_zones(bench: &impl Bench) {
    let projects = bench.projects();
    let ([acme, birch], [first, second, _], other) = filled(bench).await;
    let zone_of = async |workspace: &Workspace, project: &Project| {
        let answer = projects.time_zone(&call_in(workspace), project.id).await;
        answer.expect("an answer")
    };
    let utc = TimeZone {
        name: UTC.to_owned(),
        is_chosen: false,
    };
    assert_eq!(zone_of(&acme, &first).await, Ok(utc.clone()));

    bench
        .choose_time_zone(&acme, first.id, Some("Europe/Berlin"))
        .await;
    let berlin = TimeZone {
        name: "Europe/Berlin".to_owned(),
        is_chosen: true,
    };
    assert_eq!(zone_of(&acme, &first).await, Ok(berlin));
    assert_eq!(zone_of(&acme, &second).await, Ok(utc.clone()));
    assert_eq!(zone_of(&birch, &other).await, Ok(utc.clone()));
    let refused = zone_of(&birch, &first).await;
    let refused = refused.expect_err("nobody learns that it exists");
    assert_eq!(refused, Problem::not_found("Project was not found."));

    bench.choose_time_zone(&acme, second.id, Some(UTC)).await;
    let chosen = TimeZone {
        is_chosen: true,
        ..utc.clone()
    };
    assert_eq!(zone_of(&acme, &second).await, Ok(chosen));
    bench.choose_time_zone(&acme, first.id, None).await;
    assert_eq!(zone_of(&acme, &first).await, Ok(utc));
}
