// SPDX-License-Identifier: Apache-2.0
//! A visitor who signs in, or opens a link of a mail, in the browser they started in keeps their work: it moves into
//! the own workspace of the person who came in, and the visitor ends.

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_module_api::{ModuleContext, WorkspaceOrder};
use sea_orm::entity::prelude::*;

use crate::people;
use crate::settings::IdentitySettings;
use crate::tables::person::{self, Kind};
use crate::tables::session;

/// Hands the work of the visitor whose session the browser sent over to this person, in the transaction that opens the
/// person's session. Nothing happens for a session of anybody else, or for none.
pub(crate) async fn hand_over(
    txn: &Txn,
    cx: &ModuleContext,
    settings: &IdentitySettings,
    sent: Option<&str>,
    to: PersonId,
) -> Result<(), DbErr> {
    let Some(visitor) = visitor_of(txn, cx, settings, sent).await? else {
        return Ok(());
    };
    let Some(from) = visitor.personal_workspace_id.map(WorkspaceId) else {
        return Ok(());
    };
    let mut cards = people::with_ids(txn, &settings.bindings, &[to]).await?;
    let Some(card) = cards.remove(&to) else {
        return Ok(());
    };
    let to = card.own_workspace.id;
    cx.workspaces()
        .order(txn, WorkspaceOrder::Move { from, to })
        .await?;
    // Their sessions and the note of their start go with them.
    person::Entity::delete_by_id(visitor.id)
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The visitor of the session with this cookie value, while it holds.
async fn visitor_of(
    txn: &Txn,
    cx: &ModuleContext,
    settings: &IdentitySettings,
    sent: Option<&str>,
) -> Result<Option<person::Model>, DbErr> {
    let keys = settings.keys.as_ref();
    let digest = sent
        .zip(keys)
        .and_then(|(value, keys)| keys.session_digest(value));
    let Some(digest) = digest else {
        return Ok(None);
    };
    let found = session::Entity::find()
        .filter(session::Column::TokenDigest.eq(digest.0.to_vec()))
        .filter(session::Column::EndsAt.gte(cx.now()))
        .one(txn.conn())
        .await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let person = person::Entity::find_by_id(found.person_id)
        .filter(person::Column::Kind.eq(Kind::Visitor))
        .one(txn.conn())
        .await?;
    Ok(person)
}
