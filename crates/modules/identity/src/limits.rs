// SPDX-License-Identifier: Apache-2.0
//! How often one network may call one path of the sign-in surface, counted in the database so that servers count
//! together.
//!
//! As before, a window runs from the last call that was let through: a call within it is refused once the count is
//! full, and a call after it begins a new count. So a caller who comes back just before each window ends is refused at
//! the fourth try, as the recorded answers show.

use ever_pinler_auth::derive::{DerivedKeys, KeyUse};
use ever_pinler_db::{DbErr, Txn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{CaseStatement, ExprTrait as _, OnConflict};
use sea_orm::{Condition, Set};
use time::{Duration, OffsetDateTime};

use crate::formats::keyed;
use crate::tables::rate_window;

/// How many calls one network may make in how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window {
    pub(crate) most: i32,
    pub(crate) seconds: i64,
}

/// Signing in or up: 3 in 10 seconds.
const SIGN_IN: Window = Window {
    most: 3,
    seconds: 10,
};
/// Asking for a new password: 3 in a minute.
const RESET: Window = Window {
    most: 3,
    seconds: 60,
};
/// Asking for a mail link and opening one: 5 in a minute.
const MAIL_LINK: Window = Window {
    most: 5,
    seconds: 60,
};
/// Everything else: 100 in 10 seconds.
const ANY: Window = Window {
    most: 100,
    seconds: 10,
};

/// The window of a path below `/api/auth`, as the old library chose it.
pub(crate) fn window_of(path: &str) -> Window {
    let is_mail_link = matches!(path, "/sign-in/magic-link" | "/magic-link/verify");
    if is_mail_link {
        return MAIL_LINK;
    }
    if path == "/request-password-reset" {
        return RESET;
    }
    if path.starts_with("/sign-in") || path.starts_with("/sign-up") {
        return SIGN_IN;
    }
    ANY
}

/// Counts one call. The answer is the number of seconds to wait when the window is full.
pub(crate) async fn count(
    txn: &Txn,
    keys: &DerivedKeys,
    network: &str,
    path: &str,
    now: OffsetDateTime,
) -> Result<Option<u64>, DbErr> {
    let window = window_of(path);
    let key = keyed(
        keys,
        KeyUse::NetworkKeys,
        &[network.as_bytes(), path.as_bytes()],
    );
    if counted(txn, &key, window, now).await? || began(txn, &key, window, now).await? {
        return Ok(None);
    }
    // Another server may have begun the window between the two statements.
    if counted(txn, &key, window, now).await? {
        return Ok(None);
    }
    let found = rate_window::Entity::find_by_id(key).one(txn.conn()).await?;
    Ok(Some(found.map_or(1, |row| seconds_left(row.ends_at, now))))
}

/// One more call in a window that has room, or the first of a new one after the old one ended.
async fn counted(
    txn: &Txn,
    key: &[u8],
    window: Window,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    // At the moment of its end a window still holds, as before.
    let has_ended = rate_window::Column::EndsAt.lt(now);
    let next = CaseStatement::new()
        .case(has_ended.clone(), Expr::val(1))
        .finally(Expr::col(rate_window::Column::Count).add(1));
    let has_room = Condition::any()
        .add(has_ended)
        .add(rate_window::Column::Count.lt(window.most));
    let updated = rate_window::Entity::update_many()
        .col_expr(rate_window::Column::Count, next.into())
        .col_expr(rate_window::Column::BeganAt, Expr::val(now))
        .col_expr(rate_window::Column::EndsAt, Expr::val(window.end(now)))
        .filter(rate_window::Column::Key.eq(key.to_vec()))
        .filter(has_room)
        .exec(txn.conn())
        .await?;
    Ok(updated.rows_affected == 1)
}

/// The first call of this network on this path.
async fn began(txn: &Txn, key: &[u8], window: Window, now: OffsetDateTime) -> Result<bool, DbErr> {
    let row = rate_window::ActiveModel {
        key: Set(key.to_vec()),
        count: Set(1),
        began_at: Set(now),
        ends_at: Set(window.end(now)),
    };
    let keep_the_other = OnConflict::column(rate_window::Column::Key)
        .do_nothing()
        .to_owned();
    let inserted = rate_window::Entity::insert(row)
        .on_conflict(keep_the_other)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(inserted == 1)
}

impl Window {
    fn end(self, now: OffsetDateTime) -> OffsetDateTime {
        now + Duration::seconds(self.seconds)
    }
}

/// Whole seconds until the window ends, at least one.
fn seconds_left(ends_at: OffsetDateTime, now: OffsetDateTime) -> u64 {
    let left = ends_at - now;
    let begun_second = i64::from(left.subsec_nanoseconds() > 0);
    let whole = left.whole_seconds() + begun_second;
    Ord::max(u64::try_from(whole).unwrap_or(0), 1)
}

#[cfg(test)]
mod tests;
