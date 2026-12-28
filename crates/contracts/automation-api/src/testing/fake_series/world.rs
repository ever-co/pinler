// SPDX-License-Identifier: Apache-2.0
//! What stands around a series: the texts, the line of the mails, the people and the senders.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::SenderId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::CountedIds;
use serde_json::Value;

use super::{Place, made_up_mark};
use crate::{MailAsItIs, Sends, SeriesMail, StepSender};

#[derive(Debug, Clone, Default)]
pub(super) struct World {
    /// How often each text was written anew.
    pub(super) rewritten: BTreeMap<(WorkspaceId, String), u32>,
    /// How often the mail with each text got another audience.
    pub(super) moved: BTreeMap<(WorkspaceId, String), u64>,
    /// How often the sender of each project was changed.
    pub(super) senders: BTreeMap<Place, u32>,
    /// How many hours the mails to somebody wait in the line.
    pub(super) lines: BTreeMap<ContactId, u32>,
    /// The ids that went in a merge, each with the one that stayed.
    pub(super) merged: BTreeMap<(WorkspaceId, ContactId), ContactId>,
    /// The projects whose sender stopped.
    pub(super) stopped: BTreeSet<Place>,
}

impl World {
    /// What the step `emails.send` says it sends with the settings of this mail, which name a `text`.
    pub(super) fn sends(&self, place: Place, mail: &SeriesMail) -> Option<Sends> {
        let text = mail.with.get("text").and_then(Value::as_str)?;
        let name = (place.0, text.to_owned());
        let version = self.rewritten.get(&name);
        let audience = self.moved.get(&name).copied().unwrap_or_default();
        let sender = StepSender {
            id: SenderId(CountedIds::nth(0x5E_0001)),
            mark: made_up_mark(&("the sender", self.senders.get(&place))),
        };
        Some(Sends {
            purpose: PurposeKind::Marketing,
            texts: vec![made_up_mark(&(text, version))],
            sender,
            audience: Some(AudienceId(CountedIds::nth(0xA0_0001 + audience))),
        })
    }

    pub(super) fn as_it_is(
        &self,
        place: Place,
        record: &RecordRef,
        mail: &SeriesMail,
    ) -> Option<MailAsItIs> {
        let sends = self.sends(place, mail)?;
        let mark = made_up_mark(&MailAsItIs::marked(record, &mail.id, &sends));
        Some(MailAsItIs { mark, sends })
    }

    /// The id somebody has now.
    pub(super) fn now(&self, workspace: WorkspaceId, contact: ContactId) -> ContactId {
        let stays = self.merged.get(&(workspace, contact));
        stays.copied().unwrap_or(contact)
    }
}
