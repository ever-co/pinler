// SPDX-License-Identifier: Apache-2.0
//! A row.

use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::{ContactId, PersonId};
use ever_pinler_core::name::{AreaId, TurnKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::form::OrderGroup;

ever_pinler_core::id_type!(
    /// A row in "Your turn".
    TurnId
);

/// How the waiting ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HowClosed {
    /// Somebody decided.
    Done,
    /// A person said that nobody has to. The row stays away until its values change.
    NotNeeded,
    /// The reason is gone.
    Gone,
}

/// The end of a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Closed {
    /// How.
    pub how: HowClosed,
    /// Who closed it.
    pub by: Actor,
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// One decision that waits for a person, or waited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Turn {
    /// Its id.
    pub id: TurnId,
    /// Its kind.
    pub kind: TurnKind,
    /// The project it belongs to.
    pub project: ProjectId,
    /// What it is about.
    pub record: RecordRef,
    /// The words that stand in its sentence. One may name a person, so none is ever in an event.
    pub values: BTreeMap<String, String>,
    /// What a person reads.
    pub sentence: String,
    /// The words on its button.
    pub button: String,
    /// The page the button opens, below the address of the project.
    pub address: String,
    /// Where it stands in the list.
    pub group: OrderGroup,
    /// The area of the menu it belongs to.
    pub area: AreaId,
    /// When it has to be decided, if it has a time.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub due_at: Option<OffsetDateTime>,
    /// Who it is about, when it is about one person outside the workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// Whom it is meant for. Everybody who may decide it sees it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub for_whom: Option<PersonId>,
    /// Since when it waits.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub opened_at: OffsetDateTime,
    /// Until when a person put it off.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub put_off_until: Option<OffsetDateTime>,
    /// How it ended, or nothing while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<Closed>,
}

impl Turn {
    /// What the list is ordered by: the group, then the earliest time, then the row that waits longest.
    #[must_use]
    pub fn place(&self) -> impl Ord + use<> {
        let without_time = self.due_at.is_none();
        (
            self.group,
            without_time,
            self.due_at,
            self.opened_at,
            self.id,
        )
    }
}
