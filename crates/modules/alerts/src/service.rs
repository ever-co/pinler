// SPDX-License-Identifier: Apache-2.0
//! `alerts.rules@1`: which projects of every workspace want a kind, for a task of the server that raises it on its
//! own, such as the weekly summary of submissions.

use std::collections::BTreeSet;

use ever_pinler_alerts_api::{AlertRules, WatchedProject, check_installation};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::AlertKind;
use ever_pinler_db::unanswered;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;

use crate::tables::enabled;

pub(crate) struct RulesService(pub(crate) ModuleContext);

#[async_trait]
impl AlertRules for RulesService {
    async fn projects_with_enabled(
        &self,
        call: &Call,
        kind: AlertKind,
    ) -> Answer<Vec<WatchedProject>> {
        check_installation(call)?;
        let txn = self.0.db().plain_txn().await.map_err(unanswered)?;
        let rows = enabled::Entity::find()
            .filter(enabled::Column::Kind.eq(kind.as_str()))
            .all(txn.conn())
            .await
            .map_err(unanswered)?;
        txn.rollback().await.map_err(unanswered)?;
        let watched = rows.into_iter().map(|row| WatchedProject {
            workspace: WorkspaceId(row.workspace_id),
            project: ProjectId::from(row.project_id),
        });
        let once: BTreeSet<WatchedProject> = watched.collect();
        Ok(once.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_alerts_api::AlertKind;
    use ever_pinler_core::scope::TenantScope;
    use ever_pinler_test_utils::two_workspaces;

    use super::*;
    use crate::rules::set_enabled;
    use crate::tables::tests::{add_rule, database};

    #[tokio::test]
    async fn the_projects_of_every_workspace_with_an_enabled_rule_of_the_kind() {
        let database = database().await;
        let app = database.app().await;
        let mut watched = Vec::new();
        for workspace in two_workspaces() {
            let scope = TenantScope::for_workspace(workspace.id);
            let txn = app.tenant_txn(&scope).await.expect("a transaction");
            let wanted = add_rule(&txn, "submissions-weekly").await.expect("a rule");
            let paused = add_rule(&txn, "submissions-weekly").await.expect("a rule");
            set_enabled(&txn, paused, false, ever_pinler_test_utils::TEST_NOW)
                .await
                .expect("paused");
            add_rule(&txn, "listing-removed").await.expect("a rule");
            txn.commit().await.expect("kept");
            watched.push(WatchedProject {
                workspace: workspace.id,
                project: ProjectId::from(wanted.project_id),
            });
        }
        watched.sort();
        let host = ever_pinler_module_api::testing::TestHost::new(app);
        let module = crate::AlertsModule::new(ever_pinler_module_api::AlertKinds::default());
        let service = RulesService(host.context(&module));
        let call = host.context(&module).installation_call();
        let kind = AlertKind::from_static("submissions-weekly");
        let found = service.projects_with_enabled(&call, kind.clone()).await;
        assert_eq!(found.ok(), Some(watched));
        let in_a_workspace = call.in_workspace(two_workspaces()[0].id, two_workspaces()[0].kind);
        let refused = service.projects_with_enabled(&in_a_workspace, kind).await;
        assert!(refused.is_err(), "only the installation asks");
    }
}
