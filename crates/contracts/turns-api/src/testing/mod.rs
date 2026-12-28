// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, five made-up kinds of row, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

use std::collections::BTreeMap;

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{AreaId, ModuleId, PermissionName, RecordKind, TurnKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;

pub use fake::FakeTurns;

use crate::{OpenTurn, OrderGroup, TurnForm};

/// The permission of every kind here.
pub const DECIDE: PermissionName = PermissionName::from_static("notes.decide");

/// A person wrote and waits. Its sentence has two places, and one of them names the person.
pub const NEEDS_ANSWER: TurnKind = TurnKind::from_static("notes.needs-answer");

/// Something has a time.
pub const DUE: TurnKind = TurnKind::from_static("notes.due");

/// Something stopped.
pub const STOPPED: TurnKind = TurnKind::from_static("notes.stopped");

/// Something to do by hand.
pub const TO_DO: TurnKind = TurnKind::from_static("notes.to-do");

/// Advice.
pub const ADVICE: TurnKind = TurnKind::from_static("notes.advice");

/// A kind of row of a made-up module `notes`, one for each group, in the order of the list.
#[must_use]
pub fn forms() -> [TurnForm; 5] {
    [
        form(
            NEEDS_ANSWER,
            "{name} asks: {question}",
            OrderGroup::PersonWaits,
        ),
        form(DUE, "{name} ends soon", OrderGroup::HasTime),
        form(STOPPED, "{name} stopped", OrderGroup::Stopped),
        form(TO_DO, "Send {name} by hand", OrderGroup::ByHand),
        form(ADVICE, "Look at {name}", OrderGroup::Advice),
    ]
}

fn form(kind: TurnKind, sentence: &str, group: OrderGroup) -> TurnForm {
    TurnForm {
        names_a_person: kind == NEEDS_ANSWER,
        kind,
        record: RecordKind::from_static("note"),
        sentence: sentence.to_owned(),
        button: "Open".to_owned(),
        address: "/notes/{record}".to_owned(),
        group,
        permission: DECIDE,
        may_wait: true,
        area: AreaId::from_static("notes"),
    }
}

/// The made-up note with this number.
#[must_use]
pub const fn note(count: u64) -> RecordRef {
    let module = ModuleId::from_static("notes");
    let kind = RecordKind::from_static("note");
    RecordRef::new(module, kind, CountedIds::nth(0x0DE_0000 + count))
}

/// A row of one of these kinds about a note, with values for its sentence.
#[must_use]
pub fn open_about(kind: &TurnKind, project: ProjectId, count: u64) -> OpenTurn {
    let mut values = BTreeMap::from([("name".to_owned(), format!("Note {count}"))]);
    let names_a_person = *kind == NEEDS_ANSWER;
    if names_a_person {
        values.insert("question".to_owned(), "How much is it?".to_owned());
    }
    OpenTurn {
        kind: kind.clone(),
        record: note(count),
        project,
        values,
        due_at: None,
        contact: names_a_person.then_some(ContactId(CountedIds::nth(0xC1_0000 + count))),
        for_whom: None,
    }
}
