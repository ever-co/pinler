// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `connections.models@1` holds to, run by the module and by the fake. The rules themselves
//! are tested where they stand; this proves that what was saved reaches them, and only in its own workspace.
//!
//! Each function wants a bench of its own.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PartId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};
use uuid::Uuid;

use crate::models::{Choice, Choices, ChosenBy, ModelAsk, ModelName, Models, Work, not_allowed};

/// The first model both workspaces of the bench connected. It is outside and nobody said what it costs.
pub const OUTSIDE: PartId = PartId::from_static("ever.model.made-up-outside");
/// The second one. It runs on this computer.
pub const HERE: PartId = PartId::from_static("ever.model.made-up-here");
/// A project of the first workspace.
pub const PROJECT: ProjectId = ProjectId(Uuid::from_u128(0xA));
/// Another one.
pub const OTHER_PROJECT: ProjectId = ProjectId(Uuid::from_u128(0xB));

/// What a suite needs of the thing it tests: two workspaces that both connected [`OUTSIDE`] and then [`HERE`].
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn models(&self) -> Arc<dyn Models>;

    /// Saves what the owners of a workspace chose, or its lines of `project` for one project.
    async fn save(&self, workspace: WorkspaceId, project: Option<ProjectId>, choices: Choices);
}

fn line(work: Work, model: ModelName) -> BTreeMap<Work, Choice> {
    let line = Choice {
        first: Some(model),
        second: None,
    };
    BTreeMap::from([(work, line)])
}

/// Nothing chosen: the first one connected, or what the part asks by itself.
pub async fn nothing_chosen(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    let (models, call) = (bench.models(), call_in(&acme));
    for work in Work::ALL {
        let ask = ModelAsk::new(work).project(PROJECT);
        let first = models.choose(&call, ask.clone()).await.expect("an answer");
        let first = first.expect("a model");
        assert_eq!(first.first.name, ModelName::of(OUTSIDE));
        assert_eq!((first.chosen_by, first.second), (ChosenBy::First, None));
        assert_eq!(first.first.price, None, "nobody said what it costs");
        let usual = ModelName::named(HERE, "small");
        let same = models.choose(&call, ask.usual(usual.clone())).await;
        let same = same.expect("an answer").expect("a model");
        assert_eq!((same.first.name, same.chosen_by), (usual, ChosenBy::Usual));
        let price = same.first.price.expect("this computer costs nothing");
        assert!(price.is_nothing());
    }
}

/// A project goes before its workspace, and neither reaches another project or another workspace.
pub async fn project_before_workspace(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let of_workspace = Choices {
        workspace: line(Work::Writing, ModelName::named(OUTSIDE, "for-all")),
        ..Choices::default()
    };
    bench.save(acme.id, None, of_workspace).await;
    let of_project = Choices {
        project: line(Work::Writing, ModelName::named(HERE, "for-one")),
        ..Choices::default()
    };
    bench.save(acme.id, Some(PROJECT), of_project).await;
    let models = bench.models();
    let ask = ModelAsk::new(Work::Writing);
    let table = [
        (
            &acme,
            ask.clone().project(PROJECT),
            Some("for-one"),
            ChosenBy::Project,
        ),
        (
            &acme,
            ask.clone().project(OTHER_PROJECT),
            Some("for-all"),
            ChosenBy::Workspace,
        ),
        (&acme, ask.clone(), Some("for-all"), ChosenBy::Workspace),
        (&acme, ModelAsk::new(Work::Sorting), None, ChosenBy::First),
        (&birch, ask.project(PROJECT), None, ChosenBy::First),
    ];
    for (workspace, ask, model, by) in table {
        let found = models.choose(&call_in(workspace), ask.clone()).await;
        let found = found.expect("an answer").expect("a model");
        let found = (found.first.name.model, found.chosen_by);
        assert_eq!(found, (model.map(str::to_owned), by), "{ask:?}");
    }
}

/// With a list of one, nothing reaches another model, whoever names it.
pub async fn only_the_list(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let small = ModelName::named(HERE, "small");
    let narrowed = Choices {
        allowed: Some(vec![small.clone()]),
        only_free: true,
        ..Choices::default()
    };
    bench.save(acme.id, None, narrowed).await;
    let models = bench.models();
    let ask = ModelAsk::new(Work::Chat).project(PROJECT);
    let first = models.choose(&call_in(&acme), ask.clone()).await;
    assert_eq!(
        first.expect("an answer").expect("a model").first.name,
        small
    );
    let large = ask.named(ModelName::named(HERE, "large"));
    let refused = models.choose(&call_in(&acme), large.clone()).await;
    assert_eq!(refused.expect("an answer"), Err(not_allowed("large")));
    let theirs = models.choose(&call_in(&birch), large).await;
    assert!(
        theirs.expect("an answer").is_ok(),
        "the list of another workspace"
    );
}
