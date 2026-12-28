// SPDX-License-Identifier: Apache-2.0
//! A link asked for in a workspace that is gone from the list of workspaces.

use std::sync::Arc;

use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::People;
use ever_pinler_identity_api::testing::{FakeIdentity, person};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;

use super::GONE;
use crate::WorkspacesModule;
use crate::service::WorkspacesService;

/// The guard found the workspace, then it left the list: nothing holds the count of its links, so no link is made and
/// the log says why, instead of a failed write of the link.
#[tokio::test]
async fn a_workspace_gone_from_the_list_makes_no_link() {
    let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
    let people: Arc<dyn People> = Arc::new(FakeIdentity::new());
    let host = TestHost::new(database.app().await).offer::<dyn People>(people);
    let service = WorkspacesService(host.context(&WorkspacesModule));
    let card = person(1);
    let caller = Principal {
        workspace: card.own_workspace.clone(),
        caller: Caller::Account(Person {
            id: card.id,
            own_workspace: card.own_workspace.id,
            role: Role::Owner,
        }),
    };
    let refused = service.invite(&caller, Role::Viewer).await.err();
    let refused = refused.expect("no link");
    assert_eq!(refused.problem.status, 500);
    assert_eq!(refused.log.as_deref(), Some(GONE));
}
