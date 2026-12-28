// SPDX-License-Identifier: Apache-2.0
//! What is known about a person or a company, one row for each value. One of each field stands, and the ones before it stay
//! to be read.

use ever_pinler_audience_rule::compared;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{Fact, FactId, FactValue, NewFact, Source};
use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use super::kinds::{FactState, Subject, ValueKind};
use super::source::By;

/// Where a value was seen, as a column keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct SeenAt(pub(crate) Source);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_facts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) subject: Subject,
    /// The id of the person or the company.
    pub(crate) subject_id: Uuid,
    /// Which field, as a part declared it.
    pub(crate) name: String,
    /// What it is about, when there can be several.
    pub(crate) about: Option<Uuid>,
    pub(crate) kind: ValueKind,
    /// A text or a choice.
    pub(crate) text: Option<String>,
    /// The same as it is compared.
    pub(crate) form: Option<String>,
    pub(crate) number: Option<i64>,
    pub(crate) day: Option<Date>,
    pub(crate) flag: Option<bool>,
    pub(crate) state: FactState,
    pub(crate) source: SeenAt,
    pub(crate) set_by: By,
    pub(crate) observed_at: OffsetDateTime,
    /// After this it no longer counts.
    pub(crate) ends_at: Option<OffsetDateTime>,
    pub(crate) written_at: OffsetDateTime,
    /// When somebody took it away without another value. What was seen before that brings none back.
    pub(crate) cleared_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// The value, or nothing in a row the rules of the table do not let in.
    pub(crate) fn value(&self) -> Option<FactValue> {
        match self.kind {
            ValueKind::Text => self.text.clone().map(FactValue::Text),
            ValueKind::Choice => self.text.clone().map(FactValue::Choice),
            ValueKind::Number => self.number.map(FactValue::Number),
            ValueKind::Day => self.day.map(FactValue::Day),
            ValueKind::YesOrNo => self.flag.map(FactValue::YesOrNo),
        }
    }

    /// Writes a value into the columns of its kind and empties the others.
    pub(crate) fn hold(&mut self, value: &FactValue) {
        (self.text, self.form) = (None, None);
        (self.number, self.day, self.flag) = (None, None, None);
        match value {
            FactValue::Text(text) => {
                self.kind = ValueKind::Text;
                self.text = Some(text.clone());
                self.form = Some(compared(text));
            }
            // A choice is a word of a list and is compared as it stands there.
            FactValue::Choice(chosen) => {
                self.kind = ValueKind::Choice;
                self.text = Some(chosen.clone());
                self.form = Some(chosen.clone());
            }
            FactValue::Number(number) => {
                self.kind = ValueKind::Number;
                self.number = Some(*number);
            }
            FactValue::Day(day) => {
                self.kind = ValueKind::Day;
                self.day = Some(*day);
            }
            FactValue::YesOrNo(answer) => {
                self.kind = ValueKind::YesOrNo;
                self.flag = Some(*answer);
            }
        }
    }

    /// The fact as other modules read it.
    pub(crate) fn fact(&self) -> Option<Fact> {
        Some(Fact {
            id: FactId(self.id),
            fact: NewFact {
                name: DeclName::parse(self.name.as_str()).ok()?,
                value: self.value()?,
                about: self.about,
                source: self.source.0.clone(),
                observed_at: self.observed_at,
                ends_at: self.ends_at,
            },
        })
    }
}
