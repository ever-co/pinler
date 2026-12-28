// SPDX-License-Identifier: Apache-2.0
//! Two people of a project who were made one, and what it takes to make them two again. The one who goes keeps their own
//! row and everything about them, so this holds only what the merge changed about the one who stays.
//!
//! No answer shows a moment of these. They are kept in whole microseconds, as every column keeps one, so an undo gives back
//! exactly what was there.

use ever_pinler_people_api::Source;
use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use super::kinds::{AddressState, Subject};
use super::source::By;

/// The address the one who stays had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AddressBefore {
    pub(crate) address: Option<String>,
    /// What a look at its mail server found, as the column says it.
    state: String,
    #[serde(with = "time::serde::timestamp::microseconds::option")]
    pub(crate) checked_at: Option<OffsetDateTime>,
    pub(crate) told_by: Option<Date>,
    /// Their own places that gave it.
    pub(crate) from: Vec<Uuid>,
}

impl AddressBefore {
    pub(crate) fn new(
        address: Option<String>,
        state: AddressState,
        checked_at: Option<OffsetDateTime>,
        told_by: Option<Date>,
        from: Vec<Uuid>,
    ) -> Self {
        Self {
            address,
            state: state.to_value(),
            checked_at,
            told_by,
            from,
        }
    }

    pub(crate) fn state(&self) -> AddressState {
        AddressState::try_from_value(&self.state).unwrap_or(AddressState::NotChecked)
    }
}

/// Where they worked, when the merge changed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WorkplaceBefore {
    pub(crate) company: Option<Uuid>,
    pub(crate) since: Option<Date>,
}

/// One of their facts that the other one had with the same value, seen later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SeenBefore {
    pub(crate) fact: Uuid,
    pub(crate) source: Source,
    pub(crate) by: By,
    #[serde(with = "time::serde::timestamp::microseconds")]
    pub(crate) observed_at: OffsetDateTime,
    #[serde(with = "time::serde::timestamp::microseconds::option")]
    pub(crate) ends_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::timestamp::microseconds")]
    pub(crate) written_at: OffsetDateTime,
}

/// What the merge gave to the one who stays, and what they had before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Gave {
    /// The tags they did not have.
    pub(crate) tags: Vec<Uuid>,
    /// The facts that were written about them.
    pub(crate) facts: Vec<Uuid>,
    /// Their own facts whose place one of those took.
    pub(crate) ended: Vec<Uuid>,
    /// What says that a field was emptied, taken over from the one who went.
    pub(crate) emptied: Vec<Uuid>,
    pub(crate) again: Vec<SeenBefore>,
    pub(crate) address: AddressBefore,
    pub(crate) workplace: Option<WorkplaceBefore>,
    /// What came along with them from a form or a file.
    pub(crate) note: Option<String>,
    #[serde(with = "time::serde::timestamp::microseconds")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "time::serde::timestamp::microseconds::option")]
    pub(crate) last_heard_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::timestamp::microseconds::option")]
    pub(crate) last_written_at: Option<OffsetDateTime>,
    pub(crate) example: bool,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_merges")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) subject: Subject,
    /// The one whose id stays.
    pub(crate) stays: Uuid,
    /// The one whose id leads to the other one since.
    pub(crate) goes: Uuid,
    /// Nothing once it was taken back or cannot be taken back any more: old values stay no longer than somebody needs them.
    pub(crate) gave: Option<Gave>,
    pub(crate) by: By,
    pub(crate) at: OffsetDateTime,
    pub(crate) undone_by: Option<By>,
    pub(crate) undone_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_moment_comes_back_to_the_microsecond() {
        let checked = datetime!(2026-03-02 09:00:00.123_456 UTC);
        let before =
            AddressBefore::new(None, AddressState::NotChecked, Some(checked), None, vec![]);
        let kept = serde_json::to_value(&before).expect("JSON");
        assert_eq!(kept["checked_at"], json!(1_772_442_000_123_456_i64));
        let again: AddressBefore = serde_json::from_value(kept).expect("what was kept");
        assert_eq!(again, before);
    }
}
