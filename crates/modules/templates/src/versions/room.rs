// SPDX-License-Identifier: Apache-2.0
//! How much room the drafts and the saved versions of a workspace may take, and which versions can go to make some.

use ever_pinler_core::env::{DeclaredEnv, EnvVar};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, ExprTrait as _, Query, SelectStatement};
use sea_orm::{Condition, QuerySelect as _};

use crate::tables::{approval, item, text, version};

/// The setting of the operator.
const SETTING: &str = "PINLER_TEMPLATES_ROOM_MB";

const MEGABYTE: i64 = 1_000_000;

/// What a workspace keeps when the operator says nothing, in megabytes.
const USUAL: u32 = 1_000;

/// What a workspace keeps while somebody only tries Pinler, in megabytes.
const TRYING: u32 = 20;

/// What a row takes beside its words, in bytes.
const ROW: usize = 500;

pub(crate) fn variable() -> EnvVar {
    EnvVar::optional(
        SETTING,
        "How many megabytes of drafts and saved versions of texts a workspace keeps. Default: 1000. A visitor without an account keeps 20.",
    )
}

/// Reads the setting: megabytes, or what is wrong with it.
fn set(env: &DeclaredEnv) -> Result<u32, String> {
    let Some(value) = env.get(SETTING) else {
        return Ok(USUAL);
    };
    let read = value.trim().parse::<u32>().ok().filter(|read| *read > 0);
    read.ok_or_else(|| format!("{SETTING} must be a whole number of megabytes from 1."))
}

/// What is wrong with the setting, for the start to refuse.
pub(crate) fn problem(env: &DeclaredEnv) -> Option<String> {
    set(env).err()
}

/// How many bytes a workspace of this kind may keep.
pub(crate) fn most(env: &DeclaredEnv, kind: WorkspaceKind) -> i64 {
    let set = set(env).unwrap_or(USUAL);
    let megabytes = match kind {
        WorkspaceKind::Visitor | WorkspaceKind::Demo => Ord::min(set, TRYING),
        WorkspaceKind::Operator | WorkspaceKind::Personal | WorkspaceKind::Team => set,
    };
    i64::from(megabytes) * MEGABYTE
}

/// What a row with these values takes, in bytes.
pub(crate) fn size_of(values: &[&Json]) -> i32 {
    let written = values.iter().map(|value| value.to_string().len());
    i32::try_from(written.sum::<usize>() + ROW).unwrap_or(i32::MAX)
}

/// The versions that can go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Old {
    pub(crate) versions: i64,
    pub(crate) bytes: i64,
}

/// What all drafts and all versions of a workspace take, in bytes.
pub(crate) async fn taken(txn: &TenantTxn) -> Result<i64, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let drafts = text::Entity::find()
        .select_only()
        .column_as(text::Column::Size.sum(), "bytes")
        .filter(text::Column::WorkspaceId.eq(workspace));
    let versions = version::Entity::find()
        .select_only()
        .column_as(version::Column::Size.sum(), "bytes")
        .filter(version::Column::WorkspaceId.eq(workspace));
    let drafts: Option<Option<i64>> = drafts.into_tuple().one(txn.conn()).await?;
    let versions: Option<Option<i64>> = versions.into_tuple().one(txn.conn()).await?;
    Ok([drafts, versions].into_iter().flatten().flatten().sum())
}

/// The old versions of a workspace that can go.
pub(crate) async fn old(txn: &TenantTxn) -> Result<Old, DbErr> {
    let counted: Option<(i64, Option<i64>)> = version::Entity::find()
        .select_only()
        .column_as(version::Column::Id.count(), "versions")
        .column_as(version::Column::Size.sum(), "bytes")
        .filter(version::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(are_old(txn))
        .into_tuple()
        .one(txn.conn())
        .await?;
    let (versions, bytes) = counted.unwrap_or_default();
    Ok(Old {
        versions,
        bytes: bytes.unwrap_or_default(),
    })
}

/// Takes the old versions of a workspace out. A version that somebody approves meanwhile stays: the database refuses to
/// take it, and then none goes.
pub(crate) async fn remove_old(txn: &TenantTxn) -> Result<i64, DbErr> {
    let gone = version::Entity::delete_many()
        .filter(version::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(are_old(txn))
        .exec(txn.conn())
        .await?;
    Ok(i64::try_from(gone.rows_affected).unwrap_or(i64::MAX))
}

/// An old version: its text has a newer one, nobody ever approved it, nobody is asked for it, and it belongs to no other
/// part of Pinler, which may count on it.
fn are_old(txn: &TenantTxn) -> Condition {
    let workspace = txn.scope().workspace().uuid();
    let column = |column: version::Column| Expr::col((version::Entity, column));
    let mut newer = Query::select();
    let later = Alias::new("later");
    let of_later = |column: version::Column| Expr::col((Alias::new("later"), column));
    newer
        .expr(Expr::val(1))
        .from_as(version::Entity, later)
        .and_where(of_later(version::Column::WorkspaceId).eq(workspace))
        .and_where(
            of_later(version::Column::ItemId).equals((version::Entity, version::Column::ItemId)),
        )
        .and_where(
            of_later(version::Column::Language)
                .equals((version::Entity, version::Column::Language)),
        )
        .and_where(of_later(version::Column::Number).gt(column(version::Column::Number)));
    let approved = beside(
        workspace,
        approval::Entity,
        approval::Column::WorkspaceId,
        approval::Column::VersionId,
        version::Column::Id,
    );
    let asked = beside(
        workspace,
        text::Entity,
        text::Column::WorkspaceId,
        text::Column::AskedVersionId,
        version::Column::Id,
    );
    let mut of_others = beside(
        workspace,
        item::Entity,
        item::Column::WorkspaceId,
        item::Column::Id,
        version::Column::ItemId,
    );
    of_others.and_where(Expr::col((item::Entity, item::Column::OwnerId)).is_not_null());
    Condition::all()
        .add(Expr::exists(newer))
        .add(Expr::exists(approved).not())
        .add(Expr::exists(asked).not())
        .add(Expr::exists(of_others).not())
}

/// The rows of another table of the module that lead to the version the query around this one stands at.
fn beside<E: EntityTrait, C: ColumnTrait>(
    workspace: Uuid,
    table: E,
    of_workspace: C,
    leads: C,
    to: version::Column,
) -> SelectStatement {
    let mut rows = Query::select();
    rows.expr(Expr::val(1))
        .from(table)
        .and_where(Expr::col((table, of_workspace)).eq(workspace))
        .and_where(Expr::col((table, leads)).equals((version::Entity, to)));
    rows
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;
    use serde_json::json;

    use super::*;

    fn env(value: Option<&str>) -> DeclaredEnv {
        let set = value.map(|value| (SETTING.to_owned(), value.to_owned()));
        let set: HashMap<String, String> = set.into_iter().collect();
        let read = Env::from_source(set).declared(&[variable()]);
        read.expect("the variable")
    }

    #[test]
    fn the_operator_says_how_much_and_a_visitor_gets_little() {
        let usual = env(None);
        assert_eq!(most(&usual, WorkspaceKind::Team), 1_000_000_000);
        assert_eq!(most(&usual, WorkspaceKind::Visitor), 20_000_000);
        assert_eq!(most(&usual, WorkspaceKind::Demo), 20_000_000);
        let small = env(Some("5"));
        assert_eq!(most(&small, WorkspaceKind::Personal), 5_000_000);
        assert_eq!(most(&small, WorkspaceKind::Visitor), 5_000_000);
        assert_eq!(problem(&small), None);
        for wrong in ["0", "-1", "many", "1.5"] {
            let said = problem(&env(Some(wrong)));
            let sentence = "PINLER_TEMPLATES_ROOM_MB must be a whole number of megabytes from 1.";
            assert_eq!(said.as_deref(), Some(sentence), "{wrong}");
        }
    }

    #[test]
    fn a_version_takes_its_words_and_a_little_more() {
        assert_eq!(size_of(&[&json!("abc"), &json!([])]), 507);
    }
}
