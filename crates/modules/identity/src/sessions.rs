// SPDX-License-Identifier: Apache-2.0
//! The sessions of browsers: one begins at a sign-in, is read on every request, and ends at a sign-out or at its end.

use axum::http::{HeaderMap, header};
use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_core::id::PersonId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_http::ClientAddress;
use ever_pinler_identity_api::{EndedKeySession, Session, SessionDigest};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::{Duration, OffsetDateTime};

use crate::formats::new_token;
use crate::people::{self, Bindings};
use crate::tables::{ended_key_session, session};

/// How long a session lasts whose cookie the browser keeps.
pub(crate) const REMEMBERED_FOR: Duration = Duration::hours(8);
/// How long a session lasts whose cookie goes when the browser closes, as the old server kept it.
pub(crate) const FORGOTTEN_FOR: Duration = Duration::DAY;
/// The longest description of a browser that is kept.
const LONGEST_BROWSER: usize = 512;

/// Where a sign-in came from, kept with its session.
#[derive(Debug, Clone, Default)]
pub(crate) struct Client {
    pub(crate) address: Option<String>,
    pub(crate) browser: Option<String>,
}

impl Client {
    pub(crate) fn of(headers: &HeaderMap, address: Option<ClientAddress>) -> Self {
        let browser = headers.get(header::USER_AGENT);
        let browser = browser.and_then(|value| value.to_str().ok());
        let browser = browser.map(|text| text.chars().take(LONGEST_BROWSER).collect());
        Self {
            address: address.map(|address| address.0.to_string()),
            browser,
        }
    }
}

/// A session that just began, with the value its cookie carries.
pub(crate) struct Opened {
    pub(crate) token: String,
    pub(crate) remembered: bool,
    /// How long it lasts from now.
    pub(crate) lasts: Duration,
}

/// What a new session needs.
pub(crate) struct Opening<'a> {
    pub(crate) id: Uuid,
    pub(crate) person: PersonId,
    pub(crate) remembered: bool,
    pub(crate) now: OffsetDateTime,
    pub(crate) client: &'a Client,
}

/// Begins a session. The token is in the cookie only; the table keeps its digest.
pub(crate) async fn open(
    txn: &Txn,
    keys: &DerivedKeys,
    opening: Opening<'_>,
) -> Result<Opened, DbErr> {
    let lasts = if opening.remembered {
        REMEMBERED_FOR
    } else {
        FORGOTTEN_FOR
    };
    open_for(txn, keys, opening, lasts).await
}

/// Begins a session that lasts this long, kept by the browser for as long.
pub(crate) async fn open_for(
    txn: &Txn,
    keys: &DerivedKeys,
    opening: Opening<'_>,
    lasts: Duration,
) -> Result<Opened, DbErr> {
    let token = new_token().map_err(|error| DbErr::Custom(error.to_string()))?;
    let digest = digest_of(keys, &token)?;
    let row = session::ActiveModel {
        id: Set(opening.id),
        person_id: Set(opening.person.uuid()),
        token_digest: Set(digest.0.to_vec()),
        remembered: Set(opening.remembered),
        network_address: Set(opening.client.address.clone()),
        browser: Set(opening.client.browser.clone()),
        created_at: Set(opening.now),
        ends_at: Set(opening.now + lasts),
    };
    row.insert(txn.conn()).await?;
    Ok(Opened {
        token,
        remembered: opening.remembered,
        lasts,
    })
}

/// The session with this digest, with its person, also after its end. None after a sign-out, and none for a person who
/// has no workspace.
pub(crate) async fn find(
    txn: &Txn,
    bindings: &Bindings,
    digest: &SessionDigest,
) -> Result<Option<Session>, DbErr> {
    let found = session::Entity::find()
        .filter(session::Column::TokenDigest.eq(digest.0.to_vec()))
        .one(txn.conn())
        .await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let person = PersonId(found.person_id);
    let mut people = people::with_ids(txn, bindings, &[person]).await?;
    Ok(people.remove(&person).map(|person| Session {
        person,
        started_at: found.created_at,
        ends_at: found.ends_at,
    }))
}

/// Whether a session still holds. At the moment of its end it still does, as the old server read it.
pub(crate) fn lives_at(session: &Session, now: OffsetDateTime) -> bool {
    now <= session.ends_at
}

/// The id of the session with this cookie value.
pub(crate) async fn id_of(
    txn: &Txn,
    keys: &DerivedKeys,
    value: &str,
) -> Result<Option<Uuid>, DbErr> {
    let digest = digest_of(keys, value)?;
    let found = session::Entity::find()
        .filter(session::Column::TokenDigest.eq(digest.0.to_vec()))
        .one(txn.conn())
        .await?;
    Ok(found.map(|found| found.id))
}

/// The person of the session with this cookie value, also after its end.
pub(crate) async fn person_of(
    txn: &Txn,
    keys: &DerivedKeys,
    value: &str,
) -> Result<Option<PersonId>, DbErr> {
    let digest = digest_of(keys, value)?;
    let found = session::Entity::find()
        .filter(session::Column::TokenDigest.eq(digest.0.to_vec()))
        .one(txn.conn())
        .await?;
    Ok(found.map(|found| PersonId(found.person_id)))
}

/// Whether the session of this id is there and holds.
pub(crate) async fn lives_by_id(txn: &Txn, id: Uuid, now: OffsetDateTime) -> Result<bool, DbErr> {
    let found = session::Entity::find_by_id(id).one(txn.conn()).await?;
    Ok(found.is_some_and(|found| now <= found.ends_at))
}

/// Ends the session with this cookie value. Nothing happens for one that is not there.
pub(crate) async fn end(txn: &Txn, keys: &DerivedKeys, value: &str) -> Result<(), DbErr> {
    let digest = digest_of(keys, value)?;
    session::Entity::delete_many()
        .filter(session::Column::TokenDigest.eq(digest.0.to_vec()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Ends every session of a person, as a new password does, but the one with this cookie value: the browser that chose
/// the password stays signed in.
pub(crate) async fn end_all_but(
    txn: &Txn,
    keys: &DerivedKeys,
    person: PersonId,
    kept: Option<&str>,
) -> Result<(), DbErr> {
    let mut ending =
        session::Entity::delete_many().filter(session::Column::PersonId.eq(person.uuid()));
    if let Some(kept) = kept {
        let digest = digest_of(keys, kept)?;
        ending = ending.filter(session::Column::TokenDigest.ne(digest.0.to_vec()));
    }
    ending.exec(txn.conn()).await?;
    Ok(())
}

/// Remembers a key session as ended. Whoever signs out twice changes nothing.
pub(crate) async fn end_key_session(txn: &Txn, ended: &EndedKeySession) -> Result<(), DbErr> {
    let row = ended_key_session::ActiveModel {
        digest: Set(ended.digest.0.to_vec()),
        ends_at: Set(ended.ends_at),
    };
    ended_key_session::Entity::insert(row)
        .on_conflict_do_nothing()
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Whether somebody signed out of the key session with this digest.
pub(crate) async fn key_session_has_ended(
    txn: &Txn,
    digest: &SessionDigest,
) -> Result<bool, DbErr> {
    let found = ended_key_session::Entity::find_by_id(digest.0.to_vec());
    Ok(found.one(txn.conn()).await?.is_some())
}

fn digest_of(keys: &DerivedKeys, value: &str) -> Result<SessionDigest, DbErr> {
    let digest = keys.session_digest(value);
    digest.ok_or_else(|| DbErr::Custom("the key of sessions takes no value".to_owned()))
}
