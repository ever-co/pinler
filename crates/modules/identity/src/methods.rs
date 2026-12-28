// SPDX-License-Identifier: Apache-2.0
//! The ways a person signs in: the accounts of other servers they connected, and their password. One that still works
//! here always stays.

use ever_pinler_core::id::PersonId;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_identity_api::{SignInMethods, no_verified_account};
use sea_orm::entity::prelude::*;
use serde_json::Value;

use crate::refusals::{last_method, no_method, no_method_id, password_stays};
use crate::tables::{connection, password, person};

/// What the old server called a password among the ways in.
const PASSWORD: &str = "credential";
/// The longest id of a way in.
const LONGEST_ID: usize = 128;

/// One way in of a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Method {
    pub(crate) id: String,
    pub(crate) provider: String,
}

/// A way in, and whether the person may take it away here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Described {
    pub(crate) method: Method,
    pub(crate) may_go: bool,
}

/// The ways in of a person, ordered by provider, then by id.
pub(crate) async fn of_person(txn: &Txn, person: PersonId) -> Result<Vec<Method>, DbErr> {
    let connected = connection::Entity::find()
        .filter(connection::Column::PersonId.eq(person.uuid()))
        .all(txn.conn())
        .await?;
    let password = password::Entity::find()
        .filter(password::Column::PersonId.eq(person.uuid()))
        .one(txn.conn())
        .await?;
    let connected = connected.into_iter().map(|one| Method {
        id: one.id.to_string(),
        provider: one.provider,
    });
    let password = password.map(|one| Method {
        id: one.id.to_string(),
        provider: PASSWORD.to_owned(),
    });
    let mut methods: Vec<Method> = connected.chain(password).collect();
    methods.sort_by(|one, other| (&one.provider, &one.id).cmp(&(&other.provider, &other.id)));
    Ok(methods)
}

/// Each way in with whether it may go. A password never goes this way. Another one goes where a link in a mail is
/// open, or where one more way that works here stays.
pub(crate) fn described(methods: Vec<Method>, open: &SignInMethods) -> Vec<Described> {
    let working = methods
        .iter()
        .filter(|one| works_here(&one.provider, open))
        .count();
    let described = methods.into_iter().map(|method| {
        let own = usize::from(works_here(&method.provider, open));
        let others_stay = working > own;
        let may_go = method.provider != PASSWORD && (open.magic_link || others_stay);
        Described { method, may_go }
    });
    described.collect()
}

fn works_here(provider: &str, open: &SignInMethods) -> bool {
    let social = open.social.iter().any(|one| one == provider);
    let ever_id = open.ever_id && provider == "ever-id";
    let password = open.email_password && provider == PASSWORD;
    social || ever_id || password
}

/// The id of a way in, as a request names it.
pub(crate) fn checked_id(id: Option<&Value>) -> Result<&str, Problem> {
    let id = id.and_then(Value::as_str);
    let fits = |id: &&str| !id.is_empty() && id.encode_utf16().count() <= LONGEST_ID;
    id.filter(fits).ok_or_else(no_method_id)
}

/// Takes one way in away from a person. A second request of the same person waits for the first, so two cannot each
/// take the other's last way in.
pub(crate) async fn disconnect(
    txn: &Txn,
    person: PersonId,
    id: &str,
    open: &SignInMethods,
) -> Result<Result<(), Problem>, DbErr> {
    if !waited_for(txn, person).await? {
        return Ok(Err(no_verified_account()));
    }
    let methods = described(of_person(txn, person).await?, open);
    let Some(chosen) = methods.into_iter().find(|one| one.method.id == id) else {
        return Ok(Err(no_method()));
    };
    if chosen.method.provider == PASSWORD {
        return Ok(Err(password_stays()));
    }
    if !chosen.may_go {
        return Ok(Err(last_method()));
    }
    let id =
        Uuid::parse_str(&chosen.method.id).map_err(|error| DbErr::Custom(error.to_string()))?;
    connection::Entity::delete_many()
        .filter(connection::Column::Id.eq(id))
        .filter(connection::Column::PersonId.eq(person.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(Ok(()))
}

/// Holds the row of a person with a proven address until the transaction ends, by writing it unchanged. False when
/// there is no such person.
async fn waited_for(txn: &Txn, person: PersonId) -> Result<bool, DbErr> {
    let held = person::Entity::update_many()
        .col_expr(
            person::Column::UpdatedAt,
            Expr::col(person::Column::UpdatedAt),
        )
        .filter(person::Column::Id.eq(person.uuid()))
        .filter(person::Column::EmailProven.eq(true))
        .exec(txn.conn())
        .await?;
    Ok(held.rows_affected == 1)
}

#[cfg(test)]
mod tests;
