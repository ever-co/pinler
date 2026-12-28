// SPDX-License-Identifier: Apache-2.0
//! People with an account, their passwords and the links mailed to them, on the tables.

use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_module_api::{ModuleContext, WorkspaceOrder};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::{Duration, OffsetDateTime};

use crate::formats::{link_digest, new_token};
use crate::tables::link::{self, LinkWord};
use crate::tables::person::{self, Kind};
use crate::tables::{connection, password, session};

/// How long a link that proves an address works.
pub(crate) const PROOF_LASTS: Duration = Duration::HOUR;
/// How long a link to a new password works.
pub(crate) const RESET_LASTS: Duration = Duration::HOUR;

/// The form an address is kept in.
pub(crate) fn kept_form(address: &str) -> String {
    address.to_lowercase()
}

/// The person with this address, in its kept form.
pub(crate) async fn by_address(txn: &Txn, address: &str) -> Result<Option<person::Model>, DbErr> {
    let query = person::Entity::find().filter(person::Column::Email.eq(address));
    query.one(txn.conn()).await
}

/// The hash of the password of a person, if they have one.
pub(crate) async fn password_of(txn: &Txn, person: Uuid) -> Result<Option<String>, DbErr> {
    let query = password::Entity::find().filter(password::Column::PersonId.eq(person));
    let found = query.one(txn.conn()).await?;
    Ok(found.map(|row| row.hash))
}

/// A new person with an account, the workspace that is theirs, and maybe a password.
pub(crate) struct Joining<'a> {
    pub(crate) name: &'a str,
    pub(crate) address: &'a str,
    pub(crate) proven: bool,
    pub(crate) password: Option<String>,
}

/// Adds a person with an account. Their workspace is ordered first, in the same transaction, so both are there or
/// neither.
pub(crate) async fn join(
    txn: &Txn,
    cx: &ModuleContext,
    joining: Joining<'_>,
) -> Result<person::Model, DbErr> {
    let id = cx.ids().next();
    let workspace = WorkspaceId(cx.ids().next());
    let now = cx.now();
    let own = Workspace {
        id: workspace,
        name: personal_name(PersonId(id))?,
        kind: WorkspaceKind::Personal,
    };
    cx.workspaces()
        .order(txn, WorkspaceOrder::Ensure(own))
        .await?;
    let row = person::ActiveModel {
        id: Set(id),
        kind: Set(Kind::Account),
        name: Set(joining.name.to_owned()),
        email: Set(Some(joining.address.to_owned())),
        email_proven: Set(joining.proven),
        picture: Set(None),
        personal_workspace_id: Set(Some(workspace.uuid())),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let person = row.insert(txn.conn()).await?;
    if let Some(hash) = joining.password {
        set_password(txn, cx, PersonId(id), hash).await?;
    }
    Ok(person)
}

/// The name of the personal workspace of a person: `user:` and their id.
fn personal_name(person: PersonId) -> Result<WorkspaceName, DbErr> {
    let name = WorkspaceName::parse(format!("user:{}", person.uuid()));
    name.map_err(|error| DbErr::Custom(error.to_string()))
}

/// Gives a person this password, in place of the one they had.
pub(crate) async fn set_password(
    txn: &Txn,
    cx: &ModuleContext,
    person: PersonId,
    hash: String,
) -> Result<(), DbErr> {
    let now = cx.now();
    let row = password::ActiveModel {
        id: Set(cx.ids().next()),
        person_id: Set(person.uuid()),
        hash: Set(hash),
        created_at: Set(now),
        changed_at: Set(now),
    };
    let replace = OnConflict::column(password::Column::PersonId)
        .update_columns([password::Column::Hash, password::Column::ChangedAt])
        .to_owned();
    password::Entity::insert(row)
        .on_conflict(replace)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Takes the password of a person away.
pub(crate) async fn forget_password(txn: &Txn, person: PersonId) -> Result<(), DbErr> {
    password::Entity::delete_many()
        .filter(password::Column::PersonId.eq(person.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Notes that the address of a person is theirs, once: of two requests at the same moment one does it, and the row of
/// the person is held until the transaction ends. False when the address was proven already.
pub(crate) async fn prove(txn: &Txn, person: PersonId, now: OffsetDateTime) -> Result<bool, DbErr> {
    let proven = person::Entity::update_many()
        .col_expr(person::Column::EmailProven, Expr::value(true))
        .col_expr(person::Column::UpdatedAt, Expr::value(now))
        .filter(person::Column::Id.eq(person.uuid()))
        .filter(person::Column::EmailProven.eq(false))
        .exec(txn.conn())
        .await?;
    Ok(proven.rows_affected == 1)
}

/// Takes away every way in somebody else may have set up on an address that was not proven: the password, the
/// connections to other servers and the sessions.
pub(crate) async fn take_back(txn: &Txn, person: PersonId) -> Result<(), DbErr> {
    forget_password(txn, person).await?;
    connection::Entity::delete_many()
        .filter(connection::Column::PersonId.eq(person.uuid()))
        .exec(txn.conn())
        .await?;
    session::Entity::delete_many()
        .filter(session::Column::PersonId.eq(person.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Takes away the links of this kind that a person has not used, as a newer one replaces them.
pub(crate) async fn forget_links(txn: &Txn, person: PersonId, kind: LinkWord) -> Result<(), DbErr> {
    link::Entity::delete_many()
        .filter(link::Column::PersonId.eq(person.uuid()))
        .filter(link::Column::Kind.eq(kind))
        .filter(link::Column::UsedAt.is_null())
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// A link to mail.
pub(crate) struct NewLink<'a> {
    pub(crate) kind: LinkWord,
    pub(crate) person: Option<Uuid>,
    pub(crate) address: &'a str,
    pub(crate) return_to: Option<String>,
    pub(crate) lasts: Duration,
}

/// Keeps a new link and gives its token, which only the mail carries.
pub(crate) async fn make_link(
    txn: &Txn,
    cx: &ModuleContext,
    keys: &DerivedKeys,
    made: NewLink<'_>,
) -> Result<String, DbErr> {
    let token = new_token().map_err(|error| DbErr::Custom(error.to_string()))?;
    let now = cx.now();
    let row = link::ActiveModel {
        id: Set(cx.ids().next()),
        kind: Set(made.kind),
        token_digest: Set(link_digest(keys, &token)),
        person_id: Set(made.person),
        email: Set(made.address.to_owned()),
        return_to: Set(made.return_to),
        created_at: Set(now),
        ends_at: Set(now + made.lasts),
        used_at: Set(None),
    };
    row.insert(txn.conn()).await?;
    Ok(token)
}

/// The link of this kind with this token, used or not, ended or not.
pub(crate) async fn link_of(
    txn: &Txn,
    keys: &DerivedKeys,
    kind: LinkWord,
    token: &str,
) -> Result<Option<link::Model>, DbErr> {
    let query = link::Entity::find()
        .filter(link::Column::TokenDigest.eq(link_digest(keys, token)))
        .filter(link::Column::Kind.eq(kind));
    query.one(txn.conn()).await
}

/// Uses a link once. Of two requests with the same link at the same moment, one gets it.
pub(crate) async fn spend(
    txn: &Txn,
    link: &link::Model,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let spent = link::Entity::update_many()
        .col_expr(link::Column::UsedAt, Expr::value(now))
        .filter(link::Column::Id.eq(link.id))
        .filter(link::Column::UsedAt.is_null())
        .exec(txn.conn())
        .await?;
    Ok(spent.rows_affected == 1)
}

/// Whether a link that signs in or leads to a new password still works: at the moment of its end it still does, as the
/// old server read it.
pub(crate) fn is_open(link: &link::Model, now: OffsetDateTime) -> bool {
    link.used_at.is_none() && now <= link.ends_at
}

#[cfg(test)]
mod tests;
