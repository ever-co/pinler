// SPDX-License-Identifier: Apache-2.0
//! An attempt to sign in or to connect at another server: what this server keeps between the start and the return of
//! the browser. The state the browser carries is stored as a keyed hash, the proof key and the nonce sealed, and the
//! attempt is good for one return within ten minutes.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_auth::derive::{DerivedKeys, KeyUse};
use ever_pinler_core::id::PersonId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_identity_provider_api::Token;
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};

use crate::formats::{keyed, new_token};
use crate::sealing;
use crate::tables::attempt::{self, Purpose};

/// How long a return is taken after its start.
pub(crate) const ATTEMPT_LASTS: Duration = Duration::minutes(10);

/// The values a start sends to the provider.
pub(crate) struct Values {
    pub(crate) state: Token,
    pub(crate) nonce: Token,
    pub(crate) proof_key: Token,
}

impl Values {
    /// New random values.
    pub(crate) fn new() -> Result<Self, DbErr> {
        Ok(Self {
            state: Token::new(random()?),
            nonce: Token::new(random()?),
            proof_key: Token::new(random()?),
        })
    }

    /// The SHA-256 of the proof key in base64url, as the start tells it.
    pub(crate) fn challenge(&self) -> String {
        let digest = Sha256::digest(self.proof_key.reveal().as_bytes());
        URL_SAFE_NO_PAD.encode(digest)
    }
}

/// What a start keeps beside its values.
pub(crate) struct Begun<'a> {
    pub(crate) provider: &'a str,
    pub(crate) purpose: Purpose,
    /// Who connects, and the session they connect in.
    pub(crate) person: Option<(PersonId, Uuid)>,
    pub(crate) return_to: &'a str,
    pub(crate) error_to: Option<&'a str>,
}

/// An attempt that came back, taken from the table.
#[derive(Debug)]
pub(crate) struct Taken {
    pub(crate) provider: String,
    pub(crate) purpose: Purpose,
    pub(crate) person: Option<(PersonId, Uuid)>,
    pub(crate) nonce: Token,
    pub(crate) proof_key: Token,
    pub(crate) return_to: String,
    pub(crate) error_to: Option<String>,
    pub(crate) ends_at: OffsetDateTime,
}

/// Keeps an attempt for ten minutes.
pub(crate) async fn keep(
    txn: &Txn,
    cx: &ModuleContext,
    keys: &DerivedKeys,
    values: &Values,
    begun: Begun<'_>,
) -> Result<(), DbErr> {
    let id = cx.ids().next();
    let now = cx.now();
    let sealed = |value: &Token| sealing::seal(keys, KeyUse::Attempts, id, value.reveal());
    let proof_key = sealed(&values.proof_key).ok_or_else(not_sealed)?;
    let nonce = sealed(&values.nonce).ok_or_else(not_sealed)?;
    let row = attempt::ActiveModel {
        id: Set(id),
        state_digest: Set(state_digest(keys, values.state.reveal())),
        provider: Set(begun.provider.to_owned()),
        purpose: Set(begun.purpose),
        person_id: Set(begun.person.map(|(person, _)| person.uuid())),
        session_id: Set(begun.person.map(|(_, session)| session)),
        proof_key: Set(Some(proof_key)),
        nonce: Set(Some(nonce)),
        return_to: Set(begun.return_to.to_owned()),
        error_to: Set(begun.error_to.map(str::to_owned)),
        created_at: Set(now),
        ends_at: Set(now + ATTEMPT_LASTS),
    };
    row.insert(txn.conn()).await?;
    Ok(())
}

/// The attempt of this state, which is gone from the table afterwards. None for a state nobody started here, or one
/// whose sealed values no longer open.
pub(crate) async fn take(
    txn: &Txn,
    keys: &DerivedKeys,
    state: &str,
) -> Result<Option<Taken>, DbErr> {
    let found = attempt::Entity::find()
        .filter(attempt::Column::StateDigest.eq(state_digest(keys, state)))
        .one(txn.conn())
        .await?;
    let Some(found) = found else {
        return Ok(None);
    };
    attempt::Entity::delete_by_id(found.id)
        .exec(txn.conn())
        .await?;
    let opened = |sealed: Option<&Vec<u8>>| {
        let sealed = sealed?;
        sealing::open(keys, KeyUse::Attempts, found.id, sealed).map(Token::new)
    };
    let Some(proof_key) = opened(found.proof_key.as_ref()) else {
        return Ok(None);
    };
    let Some(nonce) = opened(found.nonce.as_ref()) else {
        return Ok(None);
    };
    let person = found.person_id.map(PersonId).zip(found.session_id);
    Ok(Some(Taken {
        provider: found.provider,
        purpose: found.purpose,
        person,
        nonce,
        proof_key,
        return_to: found.return_to,
        error_to: found.error_to,
        ends_at: found.ends_at,
    }))
}

fn state_digest(keys: &DerivedKeys, state: &str) -> Vec<u8> {
    keyed(keys, KeyUse::Attempts, &[state.as_bytes()])
}

fn random() -> Result<String, DbErr> {
    new_token().map_err(|error| DbErr::Custom(error.to_string()))
}

fn not_sealed() -> DbErr {
    DbErr::Custom("an attempt could not be sealed".to_owned())
}
