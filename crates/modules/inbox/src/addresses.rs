// SPDX-License-Identifier: Apache-2.0
//! Where the answers to a mail go: to the address of its sender with a sign in it, so that an answer that names no mail
//! still finds its conversation.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError, Contract};
use ever_pinler_db::unanswered;
use ever_pinler_delivery_api::{DeliverySenders, ListSenders};
use ever_pinler_inbox_api::AskReplyAddresses;
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::{ModuleContext, Unavailable};

use crate::domain::signed::sign;
use crate::halt::no_keys;
use crate::keys;
use crate::store::covered::signed_arrive;

/// A part this one goes on without: nothing when it is not here, or the workspace switched it off.
pub(crate) async fn if_there<C: Contract + ?Sized>(
    cx: &ModuleContext,
    call: &Call,
) -> Answer<Option<Arc<C>>> {
    match cx.service::<C>(&call.scope()?).await {
        Ok(service) => Ok(Some(service)),
        Err(Unavailable::Failed(error)) => Err(CallError::retry("not_available", error)),
        Err(_) => Ok(None),
    }
}

/// For each message the address its answers go to, or nothing where the sender's own address is the right one.
pub(crate) async fn reply_addresses(
    cx: &ModuleContext,
    call: &Call,
    asked: AskReplyAddresses,
) -> Answer<Vec<Option<Address>>> {
    let plain = vec![None; asked.messages.len()];
    let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
    let arrive = signed_arrive(&txn, asked.project, asked.sender).await;
    txn.commit().await.map_err(unanswered)?;
    if !arrive.map_err(unanswered)? {
        return Ok(plain);
    }
    let Some(senders) = if_there::<dyn DeliverySenders>(cx, call).await? else {
        return Ok(plain);
    };
    let project = asked.project;
    let senders = senders.list(call, ListSenders { project }).await?;
    let Some(sender) = senders.into_iter().find(|one| one.id == asked.sender) else {
        return Ok(plain);
    };
    let own = sender.face.reply_to.unwrap_or(sender.face.address);
    // The key may be made here, so this transaction is kept.
    let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
    let key = keys::for_new(cx, &txn).await.map_err(no_keys)?;
    txn.commit().await.map_err(unanswered)?;
    let messages = asked.messages.into_iter();
    Ok(messages.map(|sent| sign(&own, &key, sent)).collect())
}
