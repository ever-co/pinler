// SPDX-License-Identifier: Apache-2.0
//! The limits of a table, seen from the row that breaks one.

use ever_pinler_core::id::WorkspaceId;
use sea_orm::sea_query::{Alias, Expr, Query};
use sea_orm::{
    ActiveModelTrait, ConnectionTrait, DbErr, EntityTrait, RuntimeErr, StatementBuilder,
};
use sqlx::error::DatabaseError;

use crate::connection::Txn;
use crate::migration::TableDecl;
use crate::workspaces;

/// The code of Postgres for something the role has no right to.
const NO_RIGHT: &str = "42501";

/// Tries to add a row and undoes it. The answer is the name of the rule that refuses the row, or nothing when the table
/// takes it. A refusal without a rule, such as a value that is missing, is told in the words of the database.
pub async fn broken_rule<A: ActiveModelTrait>(txn: &Txn, row: A) -> Option<String> {
    let attempt = txn.nested().await.expect("a transaction");
    let added = A::Entity::insert(row)
        .exec_without_returning(attempt.conn())
        .await;
    attempt.rollback().await.expect("what was done is undone");
    let refusal = added.err()?;
    Some(rule_of(&refusal).unwrap_or_else(|| refusal.to_string()))
}

/// Which changes of a frozen table the database lets through, for each column of its entity and for the row as a whole. The
/// right answer is none. `txn` is one of the server, which asks as the role it works with.
pub async fn changes_let_through(txn: &Txn, table: &TableDecl) -> Vec<String> {
    let name = || Alias::new(table.name.as_str());
    let mut let_through = Vec::new();
    for column in table.columns().expect("a table with its entity") {
        let named = Alias::new(column.name());
        let mut change = Query::update();
        change.table(name()).value(named.clone(), Expr::col(named));
        if is_let_through(txn, &change).await {
            let_through.push(format!("a change of {}", column.name()));
        }
    }
    let mut gone = Query::delete();
    gone.from_table(name());
    if is_let_through(txn, &gone).await {
        let_through.push("taking rows out".to_owned());
    }
    let_through
}

/// Tries something and undoes it. Any refusal but the one for a right that is not there counts as let through.
async fn is_let_through(txn: &Txn, change: &impl StatementBuilder) -> bool {
    let attempt = txn.nested().await.expect("a transaction");
    let done = attempt.conn().execute(change).await;
    attempt.rollback().await.expect("what was done is undone");
    let refusal = done.err().and_then(|refusal| code_of(&refusal));
    refusal.as_deref() != Some(NO_RIGHT)
}

/// Takes a workspace out of the list of the host, to see what goes with it and what stands in the way. Only the owner of the
/// tables may do this.
pub async fn remove_workspace(txn: &Txn, id: WorkspaceId) -> Result<(), DbErr> {
    let gone = workspaces::Entity::delete_by_id(id.uuid());
    let gone = gone.exec(txn.conn()).await?;
    assert_eq!(gone.rows_affected, 1, "the workspace was there");
    Ok(())
}

fn rule_of(refusal: &DbErr) -> Option<String> {
    let rule = answer_of(refusal)?.constraint()?;
    Some(rule.to_owned())
}

fn code_of(refusal: &DbErr) -> Option<String> {
    answer_of(refusal)?.code().map(Into::into)
}

/// What the database said, when it was the one that refused.
fn answer_of(refusal: &DbErr) -> Option<&dyn DatabaseError> {
    let (DbErr::Exec(RuntimeErr::SqlxError(error)) | DbErr::Query(RuntimeErr::SqlxError(error))) =
        refusal
    else {
        return None;
    };
    error.as_database_error()
}
