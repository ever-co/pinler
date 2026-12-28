// SPDX-License-Identifier: Apache-2.0
//! What another part of Pinler hands over in its own transaction: a mail that went out, a word somebody noted, a form
//! somebody filled in.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{
    AddMessage, AddedMessage, NoReply, OpenConversation, SentMail, StartFrom, Started,
    ThreadMessage, conversation_not_found, unknown_person,
};
use ever_pinler_module_api::ModuleContext;

use super::save::{NewMessage, Wrote, answered, save};
use super::{Key, OurMail, Said};
use crate::halt::Halt;
use crate::persons::Persons;
use crate::reply;
use crate::store::conversations::{self, Beginning, Place};
use crate::store::messages;
use crate::tables::conversation;
use crate::tables::kinds::{ConversationKind, Way};
use crate::tables::message;
use crate::tables::words::Words;

/// Holds the conversation a mail of ours belongs to, with the mail in it once. Somebody who was erased gets none.
pub(crate) async fn open(
    persons: Persons<'_>,
    asked: OpenConversation,
) -> Result<conversation::Model, Halt> {
    if !persons.is_there(asked.project, asked.contact).await? {
        return Err(unknown_person().into());
    }
    Ok(begin(persons.cx, persons.txn, asked).await?)
}

/// The same for somebody the caller found in this transaction.
pub(crate) async fn begin(
    cx: &ModuleContext,
    txn: &TenantTxn,
    asked: OpenConversation,
) -> Result<conversation::Model, DbErr> {
    let beginning = Beginning {
        place: Place {
            project: asked.project,
            contact: asked.contact,
            record: asked.record,
        },
        kind: ConversationKind::Mail,
        title: Words(asked.title),
        at: asked.sent.at,
    };
    let held = conversations::hold_or_begin(cx, txn, beginning).await?;
    put_mail(cx, txn, held, asked.sent, asked.text.as_deref()).await
}

/// Puts a mail of ours into a conversation the caller holds, unless it is there.
pub(crate) async fn put_mail(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: conversation::Model,
    mail: SentMail,
    text: Option<&str>,
) -> Result<conversation::Model, DbErr> {
    let known = messages::by_sent(txn, Some(held.id), mail.id).await?;
    if known.is_some() {
        return Ok(held);
    }
    let new = NewMessage {
        at: mail.at,
        wrote: Wrote::We {
            mail,
            answers: false,
        },
        way: Way::Delivery,
        said: text.map(Said::text),
        key: None,
    };
    Ok(save(cx, txn, held, new).await?.conversation)
}

/// Adds our answer, or what the person said in another way. The same key is the same message.
pub(crate) async fn add(
    cx: &ModuleContext,
    txn: &TenantTxn,
    asked: AddMessage,
) -> Result<ThreadMessage, Halt> {
    let key = Key::of("add", asked.project, &asked.key, &asked)?;
    if let Some(known) = known(txn, &key).await? {
        return Ok(known);
    }
    let held = conversations::hold(txn, asked.project, asked.conversation).await?;
    let held = held.ok_or_else(conversation_not_found)?;
    // Somebody else may have added it while this waited for the conversation.
    if let Some(known) = known(txn, &key).await? {
        return Ok(known);
    }
    let new = match asked.message {
        AddedMessage::Ours { sent, text } => {
            if let Some(there) = messages::by_sent(txn, Some(held.id), sent.id).await? {
                answered(txn, held).await?;
                return the_one(txn, there).await;
            }
            NewMessage {
                at: sent.at,
                wrote: Wrote::We {
                    mail: sent,
                    answers: true,
                },
                way: Way::Delivery,
                said: Some(Said::text(&text)),
                key: Some(key),
            }
        }
        AddedMessage::Theirs { text, at, noted_by } => {
            let last = messages::last_sent(txn, held.id).await?;
            NewMessage {
                wrote: Wrote::They {
                    number: None,
                    answers: last.map(OurMail::of).transpose()?,
                    automatic: None,
                    noted_by: Some(noted_by),
                    came: None,
                },
                way: Way::ByHand,
                at,
                said: Some(Said::text(&text)),
                key: Some(key),
            }
        }
    };
    Ok(save(cx, txn, held, new).await?.message)
}

async fn known(txn: &TenantTxn, key: &Key) -> Result<Option<ThreadMessage>, Halt> {
    match key.known(txn).await? {
        Some(known) => Ok(Some(the_one(txn, known).await?)),
        None => Ok(None),
    }
}

async fn the_one(txn: &TenantTxn, message: message::Model) -> Result<ThreadMessage, Halt> {
    let found = messages::whole(txn, vec![message]).await?.pop();
    let gone = || DbErr::RecordNotFound("the message that was just read".to_owned());
    Ok(found.ok_or_else(gone)?)
}

/// Begins a conversation with what somebody wrote in a form, or goes on in the one they have about it.
pub(crate) async fn start(persons: Persons<'_>, asked: StartFrom) -> Result<Started, Halt> {
    let (cx, txn) = (persons.cx, persons.txn);
    let key = Key::of("start", asked.project, &asked.key, &asked)?;
    if let Some(known) = key.known(txn).await? {
        let row = conversations::by_ids(txn, Some(asked.project), [known.conversation_id]);
        let row = row.await?.pop().ok_or_else(conversation_not_found)?;
        return started(persons, row).await;
    }
    if !persons.is_there(asked.project, asked.contact).await? {
        return Err(unknown_person().into());
    }
    let place = Place {
        project: asked.project,
        contact: asked.contact,
        record: asked.record,
    };
    let held = conversations::hold_at(txn, &place).await?;
    // It is refused before anything is written. Anybody can write an address into a form, so a form takes no "never again"
    // back.
    let last = match held {
        Some(held) => messages::last_word(txn, held.id).await?,
        None => None,
    };
    let word_at = last.map_or(asked.at, |word| word.happened_at.max(asked.at));
    let never = reply::said_never(persons, asked.project, asked.contact).await?;
    if never.is_some_and(|never| never.holds(word_at)) {
        return Err(NoReply::NeverAgain.problem().into());
    }
    let beginning = Beginning {
        place,
        kind: ConversationKind::Form,
        title: Words(asked.title),
        at: asked.at,
    };
    let held = conversations::hold_or_begin(cx, txn, beginning).await?;
    if key.known(txn).await?.is_some() {
        return started(persons, held).await;
    }
    let new = NewMessage {
        wrote: Wrote::They {
            number: None,
            answers: None,
            automatic: None,
            noted_by: None,
            came: None,
        },
        way: Way::Form,
        at: asked.at,
        said: Some(Said::text(&asked.text)),
        key: Some(key),
    };
    let saved = save(cx, txn, held, new).await?;
    started(persons, saved.conversation).await
}

async fn started(persons: Persons<'_>, row: conversation::Model) -> Result<Started, Halt> {
    let conversation = conversations::whole_one(persons.txn, row).await?;
    let proof = reply::proof(persons, &conversation).await?;
    Ok(Started {
        proof: proof.map_err(NoReply::problem)?,
        conversation,
    })
}
