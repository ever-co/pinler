// SPDX-License-Identifier: Apache-2.0
//! Whether a mail answers one of ours. Three questions, each only when the one before found nothing: which mail it names,
//! which one the address it went to belongs to, and whether we write with this person. Only the head of a mail is needed,
//! so nothing else of a mail that is not ours is ever read.

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_delivery_api::{
    DeliverySend, FindMessages, FoundMail, FoundMessage, MAX_LOOKED_FOR, WhichMail,
};
use ever_pinler_mail_api::Address;
use ever_pinler_mailbox_api::{Head, SenderProof};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::prelude::Uuid;
use time::Duration;

use super::OurMail;
use crate::addresses::if_there;
use crate::domain::signed::{self, Sign};
use crate::keys;
use crate::persons::Persons;
use crate::store::{conversations, messages};
use crate::tables::message;

/// How long after the last message somebody who names no mail still goes on in their conversation.
const GOES_ON_FOR: Duration = Duration::days(180);

/// Where a mail belongs.
#[derive(Debug)]
pub(crate) enum Belongs {
    /// Into a conversation that is here.
    Here {
        project: ProjectId,
        conversation: Uuid,
        /// The mail of ours it answers. Nothing when it names none.
        answers: Option<OurMail>,
    },
    /// To a mail of ours no conversation holds yet.
    ToMail(Box<FoundMessage>),
    /// Nobody can say it yet: a mail of ours is on its way and has no number.
    NotKnownYet,
    /// To nothing of ours.
    Nowhere,
}

impl Belongs {
    /// To the mail of ours that `delivery` found. A mail for a project the mailbox is not read for is not ours: nobody asked
    /// us to read it.
    fn to(found: Box<FoundMessage>, served: &[ProjectId]) -> Self {
        if served.contains(&found.project) {
            Self::ToMail(found)
        } else {
            Self::Nowhere
        }
    }

    /// To a mail of ours that is in a conversation. The same holds here.
    fn answers(message: message::Model, served: &[ProjectId]) -> Result<Self, DbErr> {
        if !served.contains(&ProjectId(message.project_id)) {
            return Ok(Self::Nowhere);
        }
        Ok(Self::Here {
            project: ProjectId(message.project_id),
            conversation: message.conversation_id,
            answers: Some(OurMail::of(message)?),
        })
    }
}

/// Where a mail with this head belongs, when the mailbox it came to is read for these projects. The first mail of ours it
/// names decides, also when that one went out for a project the mailbox is not read for.
pub(crate) async fn decide(
    cx: &ModuleContext,
    call: &Call,
    head: &Head,
    served: &[ProjectId],
) -> Answer<Belongs> {
    let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
    let mine = messages::ours_by_number(&txn, &head.answers).await;
    let mut mine = mine.map_err(unanswered)?;
    let hashes: Vec<Vec<u8>> = head.answers.iter().map(messages::number_hash).collect();
    let first = hashes.iter().position(|hash| mine.contains_key(hash));
    let nearest = first.and_then(|place| mine.remove(&hashes[place]));
    let signs = signs_of(cx, &txn, &head.recipients).await?;
    txn.commit().await.map_err(unanswered)?;

    // The numbers are in the order of the mail, the nearest first. What stands before the first one that is known here may
    // still be a mail of ours whose conversation is not here.
    let before = &head.answers[..first.unwrap_or(head.answers.len())];
    let before = before.iter().cloned().map(WhichMail::Number).collect();
    let (found, mut not_yet) = ask_delivery(cx, call, before).await?;
    if let Some(found) = found {
        return Ok(Belongs::to(found, served));
    }
    if let Some(nearest) = nearest {
        return Belongs::answers(nearest, served).map_err(unanswered);
    }
    for sign in signs {
        let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
        let mine = messages::by_sent(&txn, None, sign.sent).await;
        txn.commit().await.map_err(unanswered)?;
        if let Some(mine) = mine.map_err(unanswered)? {
            return Belongs::answers(mine, served).map_err(unanswered);
        }
        let (found, not_yet_either) =
            ask_delivery(cx, call, vec![WhichMail::Message(sign.sent)]).await?;
        if let Some(found) = found {
            return Ok(Belongs::to(found, served));
        }
        not_yet |= not_yet_either;
    }
    if not_yet {
        return Ok(Belongs::NotKnownYet);
    }
    by_address(cx, call, head, served).await
}

/// The signs in the addresses a mail went to that are really ours.
async fn signs_of(
    cx: &ModuleContext,
    txn: &TenantTxn,
    recipients: &[Address],
) -> Answer<Vec<Sign>> {
    let mut signs: Vec<Sign> = recipients.iter().filter_map(signed::read).collect();
    let numbers = signs.iter().map(|sign| sign.key);
    let keys = keys::with_numbers(cx, txn, numbers).await;
    let keys = keys.map_err(unanswered)?;
    signs.retain(|sign| keys.iter().any(|key| sign.is_by(key)));
    Ok(signs)
}

/// The first of these mails that is ours, and whether one of them is not known yet.
async fn ask_delivery(
    cx: &ModuleContext,
    call: &Call,
    mut mails: Vec<WhichMail>,
) -> Answer<(Option<Box<FoundMessage>>, bool)> {
    mails.truncate(MAX_LOOKED_FOR);
    if mails.is_empty() {
        return Ok((None, false));
    }
    let Some(delivery) = if_there::<dyn DeliverySend>(cx, call).await? else {
        return Ok((None, false));
    };
    let mut not_yet = false;
    for found in delivery.find(call, FindMessages { mails }).await? {
        match found {
            // A test to oneself has no person, and one who was erased is not written with any more.
            FoundMail::Ours(found) if found.contact.is_some() => return Ok((Some(found), not_yet)),
            FoundMail::NotKnownYet => not_yet = true,
            FoundMail::Ours(_) | FoundMail::NotOurs => {}
        }
    }
    Ok((None, not_yet))
}

/// The conversation we have with whoever wrote it. An address can be written by anybody, so this counts only for a mail
/// nobody shows to be forged, and only where one project reads the mailbox: with two, it would be a guess whose it is.
async fn by_address(
    cx: &ModuleContext,
    call: &Call,
    head: &Head,
    served: &[ProjectId],
) -> Answer<Belongs> {
    let from = head.from.as_ref();
    let from = from.filter(|_| head.sender_proof != SenderProof::Forged);
    let (Some(from), [project]) = (from, served) else {
        return Ok(Belongs::Nowhere);
    };
    let txn = cx.txn(&call.scope()?).await.map_err(unanswered)?;
    let persons = Persons {
        cx,
        call,
        txn: &txn,
    };
    let Some(person) = persons.with_address(*project, from).await? else {
        return Ok(Belongs::Nowhere);
    };
    let since = cx.now() - GOES_ON_FOR;
    let found = conversations::newest_open(&txn, &person, since).await;
    let found = found.map_err(unanswered)?;
    txn.commit().await.map_err(unanswered)?;
    Ok(
        found.map_or(Belongs::Nowhere, |conversation| Belongs::Here {
            project: *project,
            conversation: conversation.id,
            answers: None,
        }),
    )
}
