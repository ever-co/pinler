// SPDX-License-Identifier: Apache-2.0
//! The own fields of a project as a list: how many people have a value in each, a new one, another label, and one that
//! goes. A field that was removed keeps its values for a week, and nobody sees them meanwhile. None of it is a change of a
//! person, so nobody is told about each of them.

use std::collections::BTreeMap;

use deunicode::deunicode;
use ever_pinler_audience_rule::compared;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_jobs::NewJob;
use ever_pinler_people_api::{LABEL_LENGTH, MAX_CUSTOM};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::ExprTrait as _;
use sea_orm::{QuerySelect as _, QueryTrait as _};
use time::{Duration, OffsetDateTime};

use super::fields::fact_name;
use super::{Halt, People};
use crate::jobs::FORGET_FIELDS;
use crate::tables::field::{self, Choices};
use crate::tables::kinds::{FactState, Subject, ValueKind};
use crate::tables::{fact, person};

/// How long the values of a removed field stay.
const KEPT: Duration = Duration::days(7);

/// How many choices a field has at most.
const MOST_CHOICES: usize = 100;

/// The longest key made from a label. A number may follow it.
const KEY_LENGTH: usize = 50;

/// What a field is from now on. A member that is left out stays as it is.
#[derive(Debug, Default)]
pub(crate) struct FieldChange {
    pub(crate) label: Option<String>,
    pub(crate) choices: Option<Vec<String>>,
}

/// What happens to the values of a removed field.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Removed {
    /// How many people have a value in it.
    pub(crate) people: u64,
    /// Until when the values are kept.
    pub(crate) kept_until: OffsetDateTime,
}

fn field_not_found() -> Halt {
    Problem::not_found("Field was not found.").into()
}

fn check_field(path: &str, message: impl Into<String>) -> Problem {
    let path = path.to_owned();
    let message = message.into();
    Problem::invalid("Check this field.", vec![FieldProblem { path, message }])
}

fn label_taken() -> Problem {
    check_field("label", "is the name of another field here")
}

/// A label without the spaces around and between its words that nobody meant.
fn checked_label(label: &str) -> Result<String, Problem> {
    let label = label.split_whitespace().collect::<Vec<&str>>().join(" ");
    if label.is_empty() || label.chars().count() > LABEL_LENGTH {
        let message = format!("must be 1 to {LABEL_LENGTH} characters");
        return Err(check_field("label", message));
    }
    Ok(label)
}

fn checked_choices(kind: ValueKind, choices: &[String]) -> Result<Vec<String>, Problem> {
    let wrong = |message: String| Err(check_field("choices", message));
    if kind != ValueKind::Choice {
        return if choices.is_empty() {
            Ok(Vec::new())
        } else {
            wrong("are only for a field of the kind choice".to_owned())
        };
    }
    if choices.is_empty() || choices.len() > MOST_CHOICES {
        return wrong(format!("must be 1 to {MOST_CHOICES}"));
    }
    let mut checked: Vec<String> = Vec::new();
    for choice in choices {
        let choice = choice.trim();
        if choice.is_empty() || choice.chars().count() > LABEL_LENGTH {
            return wrong(format!("must each be 1 to {LABEL_LENGTH} characters"));
        }
        if checked.iter().any(|one| compared(one) == compared(choice)) {
            return wrong(format!("name {choice} twice"));
        }
        checked.push(choice.to_owned());
    }
    Ok(checked)
}

/// The key a field with this label gets: the words of the label in small letters, with one `_` between them.
fn key_from(label: &str) -> String {
    let letters = deunicode(label).to_ascii_lowercase();
    let words = letters.split(|letter: char| !letter.is_ascii_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let mut key = words.join("_");
    if !key.starts_with(|first: char| first.is_ascii_lowercase()) {
        key = format!("field_{key}");
    }
    key.truncate(KEY_LENGTH);
    key.trim_end_matches('_').to_owned()
}

/// The key of a removed field with this label and kind, which comes back with it, or else the first one of this form that
/// no field has. A field can have had another label than its key says, so the key of a removed one is not free.
fn free_key(label: &str, kind: ValueKind, known: &[field::Model]) -> Option<String> {
    let removed = known
        .iter()
        .filter(|field| !field.is_there() && field.kind == kind);
    let same = removed.filter(|field| compared(&field.label) == compared(label));
    if let Some(field) = same.max_by_key(|field| field.removed_at) {
        return Some(field.key.clone());
    }
    let key = key_from(label);
    let is_free = |key: &String| !known.iter().any(|field| field.key == *key);
    let numbered = (2..=known.len() + 2).map(|number| format!("{key}_{number}"));
    std::iter::once(key.clone()).chain(numbered).find(is_free)
}

impl People<'_> {
    /// The fields the project has of its own in the order they were made, each with the number of people who have a value in
    /// it. The made-up ones are not counted.
    pub(crate) async fn field_list(&self) -> Result<Vec<(field::Model, u64)>, DbErr> {
        let mut counts = self.people_by_field().await?;
        let fields = self.fields().await?.into_iter();
        let there = fields.filter(field::Model::is_there);
        let with_count = there.map(|field| {
            let name = fact_name(&field.key).map(String::from);
            let count = name.and_then(|name| counts.remove(&name));
            (field, count.unwrap_or_default().unsigned_abs())
        });
        Ok(with_count.collect())
    }

    async fn people_by_field(&self) -> Result<BTreeMap<String, i64>, DbErr> {
        use fact::Column as C;
        let here = person::Entity::find()
            .select_only()
            .column(person::Column::ContactId)
            .filter(self.here().add(person::Column::Example.eq(false)))
            .into_query();
        let is_own = C::Name.starts_with("people.own-");
        let counts: Vec<(String, i64)> = fact::Entity::find()
            .select_only()
            .column(C::Name)
            .column_as(C::SubjectId.count(), "people")
            .filter(self.facts(Subject::Person, FactState::Current).add(is_own))
            .filter(C::SubjectId.in_subquery(here))
            .group_by(C::Name)
            .into_tuple()
            .all(self.txn.conn())
            .await?;
        Ok(counts.into_iter().collect())
    }

    /// Every field of the project, held for the rest of the transaction.
    async fn hold_fields(&self) -> Result<Vec<field::Model>, DbErr> {
        field::Entity::update_many()
            .col_expr(field::Column::Label, Expr::col(field::Column::Label))
            .filter(self.of_its_fields())
            .exec(self.txn.conn())
            .await?;
        self.fields().await
    }

    /// Makes a field. One that was removed this week with the same name and kind comes back with its values.
    pub(crate) async fn make_field(
        &self,
        label: &str,
        kind: ValueKind,
        choices: &[String],
    ) -> Result<String, Halt> {
        let label = checked_label(label)?;
        let choices = checked_choices(kind, choices)?;
        let known = self.hold_fields().await?;
        let there = known.iter().filter(|field| field.is_there());
        if there
            .clone()
            .any(|field| compared(&field.label) == compared(&label))
        {
            return Err(label_taken().into());
        }
        if there.count() >= MAX_CUSTOM {
            let message = format!("would give the project more than {MAX_CUSTOM} fields");
            return Err(check_field("label", message).into());
        }
        let key = free_key(&label, kind, &known).ok_or(Halt::Overtaken)?;
        let new = self.new_field(&key, &label, kind, choices.clone());
        if !self.add_field(new).await? {
            // Somebody else made a field with the same name at the same moment.
            return Err(label_taken().into());
        }
        // One that came back has the label and the choices it had.
        self.write_field(&key, label, choices).await?;
        Ok(key)
    }

    async fn write_field(
        &self,
        key: &str,
        label: String,
        choices: Vec<String>,
    ) -> Result<(), DbErr> {
        field::Entity::update_many()
            .col_expr(field::Column::Label, Expr::value(label))
            .col_expr(field::Column::Choices, Expr::value(Choices(choices)))
            .filter(self.of_its_fields().add(field::Column::Key.eq(key)))
            .exec(self.txn.conn())
            .await
            .map(drop)
    }

    /// Gives a field another label or other choices. A value that is no choice any more stays with whoever has it.
    pub(crate) async fn change_field(&self, key: &str, change: FieldChange) -> Result<(), Halt> {
        let known = self.hold_fields().await?;
        let there = known.iter().filter(|field| field.is_there());
        let (same, others): (Vec<_>, Vec<_>) = there.partition(|field| field.key == key);
        let field = same.first().ok_or_else(field_not_found)?;
        let label = match change.label {
            Some(label) => checked_label(&label)?,
            None => field.label.clone(),
        };
        let mut others = others.iter();
        if others.any(|field| compared(&field.label) == compared(&label)) {
            return Err(label_taken().into());
        }
        let choices = match change.choices {
            Some(choices) => checked_choices(field.kind, &choices)?,
            None => field.choices.0.clone(),
        };
        Ok(self.write_field(key, label, choices).await?)
    }

    /// Takes a field out of the project. Its values are hidden at once, and go for good after a week.
    pub(crate) async fn remove_field(&self, key: &str) -> Result<Removed, Halt> {
        let known = self.hold_fields().await?;
        let mut there = known.iter().filter(|field| field.is_there());
        if !there.any(|field| field.key == key) {
            return Err(field_not_found());
        }
        let mut counts = self.people_by_field().await?;
        let count = fact_name(key).and_then(|name| counts.remove(name.as_str()));
        let now = self.now();
        field::Entity::update_many()
            .col_expr(field::Column::RemovedAt, Expr::value(now))
            .col_expr(field::Column::Position, Expr::value(None::<i32>))
            .filter(self.of_its_fields().add(field::Column::Key.eq(key)))
            .exec(self.txn.conn())
            .await?;
        let kept_until = now + KEPT;
        let project = self.project.uuid();
        // The key of the job names the moment and not the field: what a project calls its fields is its own.
        let once = format!("{project}:{}", kept_until.unix_timestamp_nanos());
        let job = NewJob::about(FORGET_FIELDS, project).key(once);
        self.cx.jobs().add(self.txn, job.at(kept_until)).await?;
        Ok(Removed {
            people: count.unwrap_or_default().unsigned_abs(),
            kept_until,
        })
    }

    /// Forgets the fields that were removed long enough ago, with every value in them.
    pub(crate) async fn forget_removed_fields(&self) -> Result<(), Halt> {
        let until = self.now() - KEPT;
        for field in self.fields().await? {
            if field.removed_at.is_some_and(|removed| removed <= until) {
                self.forget_field(&field.key, until).await?;
            }
        }
        Ok(())
    }

    async fn forget_field(&self, key: &str, until: OffsetDateTime) -> Result<(), Halt> {
        let Some(name) = fact_name(key) else {
            return Ok(());
        };
        let conn = self.txn.conn();
        let values = fact::Column::WorkspaceId
            .eq(self.workspace())
            .and(fact::Column::ProjectId.eq(self.project.uuid()))
            .and(fact::Column::Name.eq(name.as_str()));
        let with_value = fact::Entity::find()
            .select_only()
            .column(fact::Column::SubjectId)
            .filter(values.clone())
            .into_query();
        // The people first, as everywhere, so that two never wait for each other.
        let copies = Expr::col(person::Column::OwnFields);
        person::Entity::update_many()
            .col_expr(person::Column::OwnFields, copies.sub(key))
            .filter(self.persons())
            .filter(person::Column::ContactId.in_subquery(with_value))
            .exec(conn)
            .await?;
        fact::Entity::delete_many()
            .filter(values)
            .exec(conn)
            .await?;
        let gone = field::Entity::delete_many()
            .filter(self.of_its_fields())
            .filter(field::Column::Key.eq(key))
            .filter(field::Column::RemovedAt.lte(until))
            .exec(conn)
            .await?;
        if gone.rows_affected == 0 {
            // Somebody brought it back meanwhile. Then nothing of this may stay.
            return Err(Halt::Overtaken);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(key: &str, label: &str, kind: ValueKind, is_there: bool) -> field::Model {
        field::Model {
            workspace_id: Uuid::nil(),
            project_id: Uuid::nil(),
            key: key.to_owned(),
            label: label.to_owned(),
            kind,
            choices: Choices::default(),
            position: is_there.then_some(1),
            removed_at: (!is_there).then_some(OffsetDateTime::UNIX_EPOCH),
        }
    }

    #[test]
    fn a_label_in_any_script_gives_a_key() {
        let long = "word ".repeat(20);
        for (label, key) in [
            ("Contract end", "contract_end"),
            ("Größe (m²)", "grosse_m2"),
            ("2nd phone", "field_2nd_phone"),
            ("Тариф", "tarif"),
            ("—", "field"),
            (
                long.as_str(),
                "word_word_word_word_word_word_word_word_word_word",
            ),
        ] {
            assert_eq!(key_from(label), key);
            assert!(fact_name(&key_from(label)).is_some(), "{label}");
        }
    }

    #[test]
    fn a_removed_field_comes_back_only_with_its_name_and_kind() {
        let known = [
            field("plan", "Plan", ValueKind::Text, true),
            field("plan_2", "plan", ValueKind::Day, false),
        ];
        let key = |kind| free_key("Plan", kind, &known);
        assert_eq!(key(ValueKind::Day).as_deref(), Some("plan_2"));
        assert_eq!(key(ValueKind::Text).as_deref(), Some("plan_3"));
        assert_eq!(
            free_key("Seats", ValueKind::Text, &known).as_deref(),
            Some("seats")
        );

        // Plan was called Product when it was removed.
        let known = [field("plan", "Product", ValueKind::Text, false)];
        let key = |label| free_key(label, ValueKind::Text, &known);
        assert_eq!(key("Plan").as_deref(), Some("plan_2"));
        assert_eq!(key("PRODUCT").as_deref(), Some("plan"));
    }

    #[test]
    fn choices_belong_to_a_choice_and_each_is_there_once() {
        let given = |choices: &[&str]| -> Vec<String> {
            choices.iter().map(|one| (*one).to_owned()).collect()
        };
        let wrong = |kind, choices: &[&str]| {
            let refused = checked_choices(kind, &given(choices)).expect_err("a refusal");
            refused.errors[0].message.clone()
        };
        let right = checked_choices(ValueKind::Choice, &given(&[" Gold ", "Silver"]));
        assert_eq!(right, Ok(given(&["Gold", "Silver"])));
        assert_eq!(checked_choices(ValueKind::Day, &[]), Ok(Vec::new()));
        assert_eq!(
            wrong(ValueKind::Text, &["Gold"]),
            "are only for a field of the kind choice"
        );
        assert_eq!(wrong(ValueKind::Choice, &[]), "must be 1 to 100");
        assert_eq!(
            wrong(ValueKind::Choice, &["Gold", " "]),
            "must each be 1 to 80 characters"
        );
        assert_eq!(
            wrong(ValueKind::Choice, &["Gold", "gold"]),
            "name gold twice"
        );
    }
}
