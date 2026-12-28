// SPDX-License-Identifier: Apache-2.0
//! A record of some module, named without knowing the module.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::name::ModuleId;
pub use crate::name::RecordKind;

/// One record of one module: the pitch a message belongs to, the e-mail a row in Your turn is about. Only the module that
/// owns it can open it. It holds nothing about a person, so an event may carry it.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct RecordRef {
    /// The module that owns it.
    #[schemars(with = "String", extend("x-public" = "the ids of modules are in the documentation"))]
    pub module: ModuleId,
    /// What kind of record it is there.
    #[schemars(with = "String", extend("x-public" = "the kinds of records are names in the code"))]
    pub kind: RecordKind,
    /// Its id.
    pub id: Uuid,
}

impl RecordRef {
    /// The record with this id.
    #[must_use]
    pub const fn new(module: ModuleId, kind: RecordKind, id: Uuid) -> Self {
        Self { module, kind, id }
    }

    /// The record of this text, as an address carries it: `mentions:pitch:<id>`. Nothing when it names none.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, ':');
        let module = ModuleId::parse(parts.next()?).ok()?;
        let kind = RecordKind::parse(parts.next()?).ok()?;
        let id = Uuid::parse_str(parts.next()?).ok()?;
        Some(Self { module, kind, id })
    }
}

/// The record behind a change that no person made: an automation that set a tag, for example. The events of that change
/// carry it, so whoever starts something at an event can tell that it started this one itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Cause {
    /// The record.
    pub record: RecordRef,
    /// How many of them stand in a row, this one with them. One that a person or the time began has 1.
    pub depth: u16,
}

impl Cause {
    /// This record is the cause now, one deeper than what caused it, if anything did.
    #[must_use]
    pub fn by(record: RecordRef, before: Option<&Self>) -> Self {
        let depth = before.map_or(0, |before| before.depth).saturating_add(1);
        Self { record, depth }
    }
}

impl std::fmt::Display for RecordRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}:{}:{}", self.module, self.kind, self.id)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_cause_is_one_deeper_than_the_one_before() {
        let automation = |number| {
            let (module, kind) = ("automation", "automation");
            let (module, kind) = (ModuleId::from_static(module), RecordKind::from_static(kind));
            RecordRef::new(module, kind, Uuid::from_u128(number))
        };
        let first = Cause::by(automation(1), None);
        let second = Cause::by(automation(2), Some(&first));
        assert_eq!((first.depth, second.depth), (1, 2));
        assert_eq!(second.record, automation(2));
        let deepest = Cause {
            depth: u16::MAX,
            ..first
        };
        assert_eq!(Cause::by(automation(1), Some(&deepest)), deepest);
    }

    #[test]
    fn a_record_is_its_module_its_kind_and_its_id() {
        let id = Uuid::from_u128(7);
        let pitch = RecordRef::new(
            ModuleId::from_static("mentions"),
            RecordKind::from_static("pitch"),
            id,
        );
        let json = json!({ "module": "mentions", "kind": "pitch", "id": id });
        assert_eq!(serde_json::to_value(&pitch).expect("JSON"), json);
        let back: RecordRef = serde_json::from_value(json).expect("a record");
        assert_eq!(back, pitch);
        assert_eq!(pitch.to_string(), format!("mentions:pitch:{id}"));
        assert_eq!(RecordRef::read(&pitch.to_string()), Some(pitch));
        for text in [
            "",
            "mentions:pitch",
            "mentions:A Pitch:7",
            "mentions:pitch:seven",
        ] {
            assert_eq!(RecordRef::read(text), None, "{text}");
        }
        let wrong = json!({ "module": "mentions", "kind": "A Pitch", "id": id });
        assert!(serde_json::from_value::<RecordRef>(wrong).is_err());
    }
}
