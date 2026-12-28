// SPDX-License-Identifier: Apache-2.0
//! Two events of a made-up module `letters` that leave: one of a project, and one of the whole workspace.

use ever_pinler_core::name::{EventType, RecordKind};
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::OutsideEventDecl;

/// The kind of record both are about.
pub const LETTER: RecordKind = RecordKind::from_static("letter");

/// Somebody read a letter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetterRead {
    /// The project.
    pub project_id: ProjectId,
    /// The letter, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_id: Option<Uuid>,
}

impl LetterRead {
    /// One that nobody can look up.
    #[must_use]
    pub const fn about_nothing() -> Self {
        Self {
            project_id: ProjectId(Uuid::from_u128(1)),
            letter_id: None,
        }
    }
}

impl Event for LetterRead {
    const TYPE: EventType = EventType::from_static("letters.letter.read.v1");
    const DESCRIPTION: &'static str = "Somebody read a letter.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        self.letter_id
    }
}

/// A letter was lost, one of a project or one that never had any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LetterLost {
    /// The project, when it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// The letter.
    pub letter_id: Uuid,
}

impl Event for LetterLost {
    const TYPE: EventType = EventType::from_static("letters.letter.lost.v1");
    const DESCRIPTION: &'static str = "A letter was lost.";
    const AUDIENCES: &'static [Audience] = &[Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.letter_id)
    }
}

/// How [`LetterRead`] reads outside.
#[must_use]
pub fn letter_read() -> OutsideEventDecl {
    let read = LetterRead {
        letter_id: Some(Uuid::from_u128(2)),
        ..LetterRead::about_nothing()
    };
    OutsideEventDecl::of(&read, LETTER, "Somebody read a letter.")
}

/// How [`LetterLost`] reads outside.
#[must_use]
pub fn letter_lost() -> OutsideEventDecl {
    let lost = LetterLost {
        project_id: None,
        letter_id: Uuid::from_u128(3),
    };
    OutsideEventDecl::of(&lost, LETTER, "A letter was lost on its way.").of_workspace()
}
