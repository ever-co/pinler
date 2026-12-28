// SPDX-License-Identifier: Apache-2.0
//! The accounts of other servers a person connected, with what those servers handed out, sealed.

use ever_pinler_auth::derive::{DerivedKeys, KeyUse};
use ever_pinler_core::id::PersonId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_identity_provider_api::{Profile, ProviderTokens, Token};
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;

use crate::sealing;
use crate::tables::connection;

/// The connection of this person at this provider.
pub(crate) async fn of_subject(
    txn: &Txn,
    provider: &str,
    subject: &str,
) -> Result<Option<connection::Model>, DbErr> {
    connection::Entity::find()
        .filter(connection::Column::Provider.eq(provider))
        .filter(connection::Column::Subject.eq(subject))
        .one(txn.conn())
        .await
}

/// Connects the account of a person at a provider.
pub(crate) async fn add(
    txn: &Txn,
    cx: &ModuleContext,
    keys: &DerivedKeys,
    person: PersonId,
    provider: &str,
    profile: &Profile,
) -> Result<(), DbErr> {
    let id = cx.ids().next();
    let now = cx.now();
    let tokens = Sealed::of(keys, id, &profile.tokens)?;
    let row = connection::ActiveModel {
        id: Set(id),
        person_id: Set(person.uuid()),
        provider: Set(provider.to_owned()),
        subject: Set(profile.subject.clone()),
        scope: Set(profile.tokens.scope.clone()),
        access_token: Set(Some(tokens.access)),
        refresh_token: Set(tokens.refresh),
        id_token: Set(tokens.identity),
        access_ends_at: Set(profile.tokens.access_ends_at),
        refresh_ends_at: Set(profile.tokens.refresh_ends_at),
        created_at: Set(now),
        updated_at: Set(now),
    };
    row.insert(txn.conn()).await?;
    Ok(())
}

/// Keeps what the provider handed out at this sign-in, in place of what it handed out before.
pub(crate) async fn renew(
    txn: &Txn,
    cx: &ModuleContext,
    keys: &DerivedKeys,
    found: connection::Model,
    tokens: &ProviderTokens,
) -> Result<(), DbErr> {
    let sealed = Sealed::of(keys, found.id, tokens)?;
    let mut row: connection::ActiveModel = found.into();
    row.scope = Set(tokens.scope.clone());
    row.access_token = Set(Some(sealed.access));
    row.refresh_token = Set(sealed.refresh);
    row.id_token = Set(sealed.identity);
    row.access_ends_at = Set(tokens.access_ends_at);
    row.refresh_ends_at = Set(tokens.refresh_ends_at);
    row.updated_at = Set(cx.now());
    row.update(txn.conn()).await?;
    Ok(())
}

/// The signed token the provider gave this person at their last sign-in there, when it gave one.
pub(crate) async fn identity_token(
    txn: &Txn,
    keys: &DerivedKeys,
    person: PersonId,
    provider: &str,
) -> Result<Option<Token>, DbErr> {
    let found = connection::Entity::find()
        .filter(connection::Column::PersonId.eq(person.uuid()))
        .filter(connection::Column::Provider.eq(provider))
        .one(txn.conn())
        .await?;
    let sealed = found.and_then(|found| Some((found.id, found.id_token?)));
    let opened =
        sealed.and_then(|(id, sealed)| sealing::open(keys, KeyUse::ProviderTokens, id, &sealed));
    Ok(opened.map(Token::new))
}

/// The tokens of a connection, each sealed for it.
struct Sealed {
    access: Vec<u8>,
    refresh: Option<Vec<u8>>,
    identity: Option<Vec<u8>>,
}

impl Sealed {
    fn of(keys: &DerivedKeys, row: Uuid, tokens: &ProviderTokens) -> Result<Self, DbErr> {
        let seal = |token: &Token| {
            let sealed = sealing::seal(keys, KeyUse::ProviderTokens, row, token.reveal());
            sealed.ok_or_else(|| DbErr::Custom("a token could not be sealed".to_owned()))
        };
        Ok(Self {
            access: seal(&tokens.access)?,
            refresh: tokens.refresh.as_ref().map(seal).transpose()?,
            identity: tokens.identity.as_ref().map(seal).transpose()?,
        })
    }
}
