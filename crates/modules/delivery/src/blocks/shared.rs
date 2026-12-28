// SPDX-License-Identifier: Apache-2.0
//! Addresses several people read, such as `info@`. A project can leave them out of its newsletters.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use ever_pinler_core::actor::Actor;
use ever_pinler_db::DbErr;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use serde::Deserialize;

use super::DoNotWrite;
use crate::tables::kinds::{By, Hours};
use crate::tables::settings;

const FILE: &str = include_str!("../../data/shared-addresses.yaml");

static NAMES: LazyLock<Result<Names, String>> =
    LazyLock::new(|| serde_saphyr::from_str(FILE).map_err(|error| error.to_string()));

/// What stands before the @ of such an address.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Names {
    names: BTreeSet<String>,
}

/// Whether several people read an address, by what stands before its @.
pub(super) fn is_shared(address: &Address) -> Result<bool, DbErr> {
    let names = NAMES.as_ref().map_err(|error| {
        DbErr::Custom(format!(
            "the file of the shared addresses does not read: {error}"
        ))
    })?;
    let name = address.as_str().split_once('@').map(|(name, _)| name);
    Ok(name.is_some_and(|name| names.names.contains(&name.to_lowercase())))
}

impl DoNotWrite<'_> {
    /// Whether a project leaves these addresses out.
    pub(crate) async fn leaves_out_shared(&self, project: ProjectId) -> Result<bool, DbErr> {
        let workspace = self.txn.scope().workspace();
        let chosen = settings::Entity::find_by_id((workspace.uuid(), project.uuid()))
            .one(self.txn.conn())
            .await?;
        Ok(chosen.is_some_and(|chosen| chosen.leave_out_shared))
    }

    /// Says whether a project leaves them out, and answers whether that is new.
    pub(crate) async fn say_leave_out_shared(
        &self,
        project: ProjectId,
        leaves_out: bool,
        by: Actor,
    ) -> Result<bool, DbErr> {
        use settings::Column as C;
        if self.leaves_out_shared(project).await? == leaves_out {
            return Ok(false);
        }
        let said = settings::ActiveModel {
            workspace_id: Set(self.txn.scope().workspace().uuid()),
            project_id: Set(project.uuid()),
            leave_out_shared: Set(leaves_out),
            hours: Set(Hours::default()),
            changed_by: Set(By(by)),
            changed_at: Set(self.cx.now()),
        };
        // The hours of a row that is there stay.
        let again = OnConflict::columns([C::WorkspaceId, C::ProjectId])
            .update_columns([C::LeaveOutShared, C::ChangedBy, C::ChangedAt])
            .to_owned();
        settings::Entity::insert(said)
            .on_conflict(again)
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_read_by_several(address: &str) -> bool {
        let address = Address::parse(address).expect("an address");
        is_shared(&address).expect("the names")
    }

    #[test]
    fn a_job_has_a_shared_address_and_a_person_has_none() {
        for address in ["info@example.com", "sales@example.com", "Info@example.com"] {
            assert!(is_read_by_several(address), "{address}");
        }
        for address in ["ines@example.com", "information@example.com"] {
            assert!(!is_read_by_several(address), "{address}");
        }
    }
}
