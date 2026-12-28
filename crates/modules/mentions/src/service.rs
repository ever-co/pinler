// SPDX-License-Identifier: Apache-2.0
//! `mentions.sender@1`: who writes for a project, for other modules.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_db::{TenantTxn, unanswered};
use ever_pinler_mentions_api::Mentions;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;

use crate::settings;

pub(crate) struct MentionsService(pub(crate) ModuleContext);

#[async_trait]
impl Mentions for MentionsService {
    async fn sender_name(&self, call: &Call, project: ProjectId) -> Answer<Option<String>> {
        let scope = call.scope()?;
        let txn: TenantTxn = self.0.txn(&scope).await.map_err(unanswered)?;
        let saved = settings::find(&txn, project).await.map_err(unanswered)?;
        txn.rollback().await.map_err(unanswered)?;
        let sender = settings::sender(saved.as_ref());
        Ok(sender.map(|sender| sender.name.clone()))
    }
}
