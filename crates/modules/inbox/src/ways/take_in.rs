// SPDX-License-Identifier: Apache-2.0
//! A whole mail that a mail service hands over. It is in memory only until it is known whose it is. Of one that answers
//! nothing of ours nothing stays, and no log names it.

use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_inbox_api::{TakeIn, TakenIn};
use ever_pinler_mailbox_api::{Content, Head};
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::Duration;

use super::Key;
use super::decide::{Belongs, decide};
use super::keep::{Arrived, Kept, keep, read_words};
use crate::halt::Halt;
use crate::persons::Persons;
use crate::store::{covered, messages, workspace};
use crate::tables::kinds::Way;
use crate::tables::not_known;

/// How long the service brings a mail again while one of ours has no number yet. After that the mail counts as not ours.
const ASKED_FOR: Duration = Duration::minutes(30);
/// How long the hash of a mail stays that the service never brought again.
const KEPT_FOR: Duration = Duration::WEEK;

/// Takes in a mail, or says that it is not ours.
pub(crate) async fn take_in(cx: &ModuleContext, call: &Call, asked: TakeIn) -> Answer<TakenIn> {
    let key = Key::of_mail(asked.account, &asked.key);
    let mail = asked.mail.fitted();
    let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
    let known = messages::by_key(&txn, &key.name).await;
    let known = known.map_err(unanswered)?;
    let served = covered::served(&txn, asked.account).await;
    let served = served.map_err(unanswered)?;
    txn.commit().await.map_err(unanswered)?;
    if known.is_some() {
        return Ok(TakenIn::Taken);
    }
    let Some(served) = served else {
        return Ok(TakenIn::NotOurs);
    };
    match mail.content {
        Content::Report(report) => {
            // Only the mail it brings back counts. The report itself is no message to anybody.
            let returned = Head {
                answers: report.returned.into_iter().collect(),
                recipients: Vec::new(),
                from: None,
                ..mail.head
            };
            match decide(cx, call, &returned, &served.projects).await? {
                Belongs::Here { .. } | Belongs::ToMail(_) => Ok(TakenIn::Taken),
                Belongs::NotKnownYet => again_or_not_ours(cx, call, &key).await,
                Belongs::Nowhere => Ok(TakenIn::NotOurs),
            }
        }
        Content::Text(text) => match decide(cx, call, &mail.head, &served.projects).await? {
            Belongs::NotKnownYet => again_or_not_ours(cx, call, &key).await,
            Belongs::Nowhere => Ok(TakenIn::NotOurs),
            belongs => {
                let arrived = Arrived {
                    head: mail.head,
                    said: read_words(text).await?,
                    way: Way::Service,
                    mailbox: served.mailbox,
                    was_spam: false,
                    key: Some(key),
                };
                match Halt::answer(brought(cx, call, arrived, belongs).await)? {
                    Ok(taken) => Ok(taken),
                    Err(refused) => Err(CallError::permanent("refused", refused.code)),
                }
            }
        },
    }
}

/// Writes it into its conversation, and asks about it no more.
async fn brought(
    cx: &ModuleContext,
    call: &Call,
    arrived: Arrived,
    belongs: Belongs,
) -> Result<TakenIn, Halt> {
    let txn = cx.txn(&call.scope()?).await?;
    if let Some(key) = &arrived.key {
        forget(&txn, key).await?;
    }
    let persons = Persons {
        cx,
        call,
        txn: &txn,
    };
    let kept = keep(persons, arrived, belongs).await?;
    txn.commit().await?;
    Ok(match kept {
        Kept::New | Kept::Before => TakenIn::Taken,
        Kept::Nowhere => TakenIn::NotOurs,
    })
}

/// The service brings the mail again while one of ours may still get its number, for half an hour from the first time.
/// Until then only a hash of what the service calls the mail is kept.
async fn again_or_not_ours(cx: &ModuleContext, call: &Call, key: &Key) -> Answer<TakenIn> {
    use not_known::Column as C;
    let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
    let now = cx.now();
    let row = not_known::ActiveModel {
        workspace_id: Set(workspace(&txn)),
        key_hash: Set(key.content.clone()),
        first_at: Set(now),
    };
    let first = async {
        // One that never comes again would leave its hash here for good.
        not_known::Entity::delete_many()
            .filter(C::WorkspaceId.eq(workspace(&txn)))
            .filter(C::FirstAt.lt(now - KEPT_FOR))
            .exec(txn.conn())
            .await?;
        not_known::Entity::insert(row)
            .on_conflict(OnConflict::new().do_nothing().to_owned())
            .exec_without_returning(txn.conn())
            .await?;
        let first = not_known::Entity::find()
            .filter(C::WorkspaceId.eq(workspace(&txn)))
            .filter(C::KeyHash.eq(key.content.clone()))
            .one(txn.conn())
            .await?;
        let is_over = first.is_none_or(|row| now - row.first_at >= ASKED_FOR);
        if is_over {
            forget(&txn, key).await?;
        }
        Ok::<bool, DbErr>(is_over)
    };
    let is_over = first.await.map_err(unanswered)?;
    txn.commit().await.map_err(unanswered)?;
    if is_over {
        return Ok(TakenIn::NotOurs);
    }
    let log = "a mail of ours has no number yet, so nobody can say what this one answers";
    Err(CallError::retry("not_known_yet", log))
}

async fn forget(txn: &TenantTxn, key: &Key) -> Result<(), DbErr> {
    use not_known::Column as C;
    not_known::Entity::delete_many()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::KeyHash.eq(key.content.clone()))
        .exec(txn.conn())
        .await
        .map(drop)
}
