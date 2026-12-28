// SPDX-License-Identifier: Apache-2.0
//! The fields a project has of its own. A field exists from the first value on somebody gets in it, or since somebody made
//! it. The value of a person is a fact, `people.own-<key>`, so it says where it is from, and a rule can ask for it.

use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    FactValue, FieldChoice, FieldKind, InText, MAX_CUSTOM, PersonField, Profile, check_details,
    too_many_fields,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{Condition, IntoActiveModel as _, QueryOrder as _};
use time::Date;
use time::format_description::well_known::Iso8601;

use super::{Halt, People};
use crate::tables::field::{self, Choices};
use crate::tables::kinds::ValueKind;

/// What the name of a fact in an own field begins with.
pub(crate) const OWN: &str = "people.own-";

/// The name a fact in this field has. A key of words with one `_` between them has one.
pub(crate) fn fact_name(key: &str) -> Option<DeclName> {
    DeclName::parse(format!("{OWN}{}", key.replace('_', "-"))).ok()
}

/// The key of the field a fact is in, when it is an own one.
pub(crate) fn key_of(name: &str) -> Option<String> {
    let key = name.strip_prefix(OWN)?;
    Some(key.replace('-', "_"))
}

impl field::Model {
    /// The field as a rule and a part read it. Nothing when its key has no name.
    pub(crate) fn declared(&self) -> Option<PersonField> {
        let choice = |word: &String| FieldChoice {
            value: word.clone(),
            label: word.clone(),
        };
        let kind = match self.kind {
            ValueKind::Text => FieldKind::Text,
            ValueKind::Number => FieldKind::Number,
            ValueKind::Day => FieldKind::Day,
            ValueKind::YesOrNo => FieldKind::YesOrNo,
            ValueKind::Choice => FieldKind::Choice(self.choices.0.iter().map(choice).collect()),
        };
        Some(PersonField {
            name: fact_name(&self.key)?,
            label: self.label.clone(),
            phrase: None,
            kind,
            has_about: false,
            in_text: InText::Ask,
        })
    }
}

/// Reads a value from a text, as a form, a file or a program sends it. The refusal goes on from the name of the field.
pub(crate) fn read_value(field: &PersonField, text: &str) -> Result<FactValue, String> {
    let text = text.trim();
    let value = match field.kind {
        FieldKind::Text => Some(FactValue::Text(text.to_owned())),
        FieldKind::Number | FieldKind::Cents | FieldKind::Score => {
            text.parse().ok().map(FactValue::Number)
        }
        FieldKind::Day => Date::parse(text, &Iso8601::DATE).ok().map(FactValue::Day),
        FieldKind::YesOrNo => match text {
            "yes" => Some(FactValue::YesOrNo(true)),
            "no" => Some(FactValue::YesOrNo(false)),
            _ => None,
        },
        FieldKind::Choice(_) | FieldKind::Id => Some(FactValue::Choice(text.to_owned())),
    };
    let Some(value) = value else {
        let words = match field.kind {
            FieldKind::Day => "must be a day, such as 2026-12-01",
            FieldKind::YesOrNo => "must be yes or no",
            _ => "must be a whole number",
        };
        return Err(words.to_owned());
    };
    match field.refuses(&value) {
        Some(why) => Err(why),
        None => Ok(value),
    }
}

/// A value as a text that reads back as the same value.
pub(crate) fn text_of(value: &FactValue) -> String {
    match value {
        FactValue::Text(text) | FactValue::Choice(text) => text.clone(),
        FactValue::Number(number) => number.to_string(),
        FactValue::Day(day) => day.to_string(),
        FactValue::YesOrNo(true) => "yes".to_owned(),
        FactValue::YesOrNo(false) => "no".to_owned(),
    }
}

/// The own fields of a project beside the details of somebody.
pub(super) struct FieldsOfDetails {
    declared: Vec<PersonField>,
    /// The keys of those it gets with these details.
    pub(super) missing: Vec<String>,
}

impl FieldsOfDetails {
    /// The value a detail has as a fact. A field nobody made yet holds a text, and so does every detail that is no own field.
    pub(super) fn value(&self, name: &DeclName, text: String) -> FactValue {
        let field = self.declared.iter().find(|field| field.name == *name);
        let read = field.and_then(|field| read_value(field, &text).ok());
        read.unwrap_or(FactValue::Text(text))
    }
}

fn wrong(path: String, message: String) -> FieldProblem {
    FieldProblem { path, message }
}

impl People<'_> {
    pub(super) fn of_its_fields(&self) -> Condition {
        Condition::all()
            .add(field::Column::WorkspaceId.eq(self.workspace()))
            .add(field::Column::ProjectId.eq(self.project.uuid()))
    }

    /// Every field of the project in the order of the list, and those that were removed at the end.
    pub(crate) async fn fields(&self) -> Result<Vec<field::Model>, DbErr> {
        field::Entity::find()
            .filter(self.of_its_fields())
            .order_by_asc(field::Column::Position)
            .order_by_asc(field::Column::Key)
            .all(self.txn.conn())
            .await
    }

    /// Writes the values of own fields in these details as they are kept, and says which fields the project would get with
    /// them. It refuses a value that does not fit its field, and too many fields. Nothing is written.
    pub(super) async fn fit(&self, profile: &mut Profile) -> Result<FieldsOfDetails, Halt> {
        let known = self.fields().await?;
        let declared = known.iter().filter_map(field::Model::declared);
        let declared: Vec<PersonField> = declared.collect();
        let mut missing = Vec::new();
        let mut errors = Vec::new();
        let filled = profile.custom.iter_mut();
        for (key, value) in filled.filter(|(_, value)| !value.is_empty()) {
            let Some(name) = fact_name(key) else {
                let words = "must have names of words in small letters, with one _ between them";
                errors.push(wrong("profile.custom".to_owned(), words.to_owned()));
                continue;
            };
            match known.iter().find(|field| field.key == *key) {
                Some(field) if !field.is_there() => {
                    // One value would bring back what somebody just took from everybody.
                    let label = &field.label;
                    let words = format!("belongs to the field {label}, which was removed");
                    errors.push(wrong(format!("profile.custom.{key}"), words));
                    continue;
                }
                Some(_) => {}
                None => missing.push(key.clone()),
            }
            let field = declared.iter().find(|field| field.name == name);
            let read = match field {
                Some(field) => read_value(field, value),
                None => Ok(FactValue::Text(value.clone())),
            };
            match read {
                Ok(read) => *value = text_of(&read),
                Err(why) => errors.push(wrong(format!("profile.custom.{key}"), why)),
            }
        }
        if !errors.is_empty() {
            return Err(check_details(errors).into());
        }
        let there = known.iter().filter(|field| field.is_there());
        if missing.len() + there.count() > MAX_CUSTOM {
            return Err(too_many_fields().into());
        }
        Ok(FieldsOfDetails { declared, missing })
    }

    /// Makes these fields, each at the first free place of the list.
    pub(super) async fn add_fields(&self, keys: &[String]) -> Result<(), Halt> {
        for key in keys {
            let new = self.new_field(key, key, ValueKind::Text, Vec::new());
            self.add_field(new).await?;
        }
        Ok(())
    }

    pub(super) fn new_field(
        &self,
        key: &str,
        label: &str,
        kind: ValueKind,
        choices: Vec<String>,
    ) -> field::Model {
        field::Model {
            workspace_id: self.workspace(),
            project_id: self.project.uuid(),
            key: key.to_owned(),
            label: label.to_owned(),
            kind,
            choices: Choices(choices),
            position: None,
            removed_at: None,
        }
    }

    /// Adds a field, and says whether this call did it or somebody else at the same moment.
    pub(super) async fn add_field(&self, new: field::Model) -> Result<bool, Halt> {
        // Somebody else may take the place or make the same field at the same moment. Then this waits for them, writes
        // nothing and looks again.
        for _ in 0..MAX_CUSTOM {
            let known = self.fields().await?;
            let same = known.iter().find(|field| field.key == new.key);
            if same.is_some_and(field::Model::is_there) {
                return Ok(false);
            }
            let place = free_place(&known).ok_or(Halt::Overtaken)?;
            if same.is_some() {
                if self.bring_back(&new.key, place).await? {
                    return Ok(true);
                }
                continue;
            }
            let row = field::Model {
                position: Some(place),
                ..new.clone()
            };
            let once = OnConflict::new().do_nothing().to_owned();
            let added = field::Entity::insert(row.into_active_model().reset_all())
                .on_conflict(once)
                .exec_without_returning(self.txn.conn())
                .await?;
            if added == 1 {
                return Ok(true);
            }
        }
        Err(Halt::Overtaken)
    }

    /// Gives a removed field a place again, and says whether it was still there.
    async fn bring_back(&self, key: &str, place: i32) -> Result<bool, DbErr> {
        let gone = self
            .of_its_fields()
            .add(field::Column::Key.eq(key))
            .add(field::Column::RemovedAt.is_not_null());
        let back = field::Entity::update_many()
            .col_expr(
                field::Column::RemovedAt,
                Expr::value(None::<TimeDateTimeWithTimeZone>),
            )
            .col_expr(field::Column::Position, Expr::value(place))
            .filter(gone)
            .exec(self.txn.conn())
            .await?;
        Ok(back.rows_affected == 1)
    }
}

fn free_place(known: &[field::Model]) -> Option<i32> {
    let most = i32::try_from(MAX_CUSTOM).ok()?;
    (1..=most).find(|place| !known.iter().any(|field| field.position == Some(*place)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(kind: ValueKind) -> PersonField {
        let field = field::Model {
            workspace_id: Uuid::nil(),
            project_id: Uuid::nil(),
            key: "contract_end".to_owned(),
            label: "Contract end".to_owned(),
            kind,
            choices: Choices(vec!["Gold".to_owned(), "Silver".to_owned()]),
            position: Some(1),
            removed_at: None,
        };
        field.declared().expect("a name")
    }

    #[test]
    fn a_field_and_its_facts_have_one_name() {
        for key in ["plan", "contract_end", "seats2_total"] {
            let name = fact_name(key).expect("a name");
            assert_eq!(key_of(name.as_str()).as_deref(), Some(key));
        }
        let ends = field(ValueKind::Day);
        assert_eq!(ends.name.as_str(), "people.own-contract-end");
        for key in ["", "a__b", "end_", "Plan"] {
            assert!(fact_name(key).is_none(), "{key:?}");
        }
        assert_eq!(key_of("people.role"), None);
    }

    #[test]
    fn a_value_reads_back_as_it_was_written() {
        for (kind, text) in [
            (ValueKind::Text, "Team, since May"),
            (ValueKind::Number, "-12"),
            (ValueKind::Day, "2026-12-01"),
            (ValueKind::YesOrNo, "no"),
            (ValueKind::Choice, "Gold"),
        ] {
            let value = read_value(&field(kind), &format!(" {text} ")).expect("a value");
            assert_eq!(text_of(&value), text);
        }
    }

    #[test]
    fn a_value_that_does_not_fit_says_what_would() {
        let long = "x".repeat(501);
        for (kind, text, why) in [
            (
                ValueKind::Text,
                long.as_str(),
                "must be at most 500 characters",
            ),
            (ValueKind::Number, "1.5", "must be a whole number"),
            (ValueKind::Number, "", "must be a whole number"),
            (
                ValueKind::Day,
                "1 December",
                "must be a day, such as 2026-12-01",
            ),
            (
                ValueKind::Day,
                "2026-02-30",
                "must be a day, such as 2026-12-01",
            ),
            (ValueKind::YesOrNo, "maybe", "must be yes or no"),
            (ValueKind::Choice, "Bronze", "must be one of its choices"),
        ] {
            assert_eq!(
                read_value(&field(kind), text),
                Err(why.to_owned()),
                "{text}"
            );
        }
    }
}
