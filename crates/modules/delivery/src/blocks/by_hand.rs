// SPDX-License-Identifier: Apache-2.0
//! What somebody puts on the list themselves: one address, one company, or a list they paste.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_delivery_api::{EntryId, EntryReason, Level, ReadFor};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;

use super::add::Noted;
use super::ask::is_same_entry;
use super::marks::Marks;
use super::{About, DoNotWrite, Halt, is_heard};
use crate::service::SuppressionService;
use crate::tables::block;

/// What somebody says about everyone they put on the list at once.
#[derive(Debug, Clone)]
pub(crate) struct ByHand {
    pub(crate) project: ProjectId,
    pub(crate) level: Level,
    pub(crate) note: Option<String>,
    pub(crate) by: Actor,
}

/// What came of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AddedByHand {
    /// How many the list did not have.
    pub(crate) new: usize,
    /// How many it had already, or that were named twice.
    pub(crate) there: usize,
    /// How many waiting messages were stopped.
    pub(crate) stopped: u64,
}

impl SuppressionService {
    /// Puts these people and companies on the list, all of them or none.
    pub(crate) async fn add_by_hand(
        &self,
        call: &Call,
        txn: &TenantTxn,
        read: Vec<ReadFor>,
        said: &ByHand,
    ) -> Answer<Result<AddedByHand, Problem>> {
        let read = read.into_iter().map(|who| (who, said.level)).collect();
        match self.about(call, txn, said.project, read).await? {
            Ok(about) => Halt::answer(self.list(txn).add_all(about, said).await),
            Err(refused) => Ok(Err(refused)),
        }
    }
}

impl DoNotWrite<'_> {
    async fn add_all(&self, about: Vec<About>, said: &ByHand) -> Result<AddedByHand, Halt> {
        let marks = Marks::of(self.cx, self.txn).await?;
        let now = self.cx.now();
        let noted = about.into_iter().map(|about| Noted {
            about,
            project: said.project,
            level: said.level,
            reason: EntryReason::Manual,
            happened_at: Some(now),
            because: None,
            piece: None,
            origin: None,
            note: said.note.clone(),
            by: said.by.clone(),
        });
        let noted: Vec<Noted> = noted.collect();
        let added = self.note(&marks, &noted).await?;
        let new = added.iter().filter(|one| one.is_new).count();
        Ok(AddedByHand {
            new,
            there: added.len() - new,
            // No message waits here yet.
            stopped: 0,
        })
    }

    /// One cause, whether it still holds or not.
    pub(crate) async fn cause(&self, id: EntryId) -> Result<Option<block::Model>, DbErr> {
        block::Entity::find()
            .filter(
                self.of_this_workspace()
                    .add(block::Column::Id.eq(id.uuid())),
            )
            .one(self.txn.conn())
            .await
    }

    /// Whether another cause still says the same as this one.
    pub(crate) async fn still_says(&self, cause: &block::Model) -> Result<bool, DbErr> {
        let same = block::Column::Mark.eq(cause.mark.clone());
        let others = block::Entity::find()
            .filter(self.that_hold().add(same))
            .all(self.txn.conn())
            .await?;
        let separate = self.are_separate().await?;
        let project = cause.project_id;
        let mut others = others.iter();
        Ok(others.any(|other| is_same_entry(other, cause) && is_heard(other, project, separate)))
    }
}
