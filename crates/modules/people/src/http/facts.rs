// SPDX-License-Identifier: Apache-2.0
//! What is known about a person, value by value, with where each is from.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{ContactId, FieldKind, PersonField};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::fields::FieldKindView;
use super::views::SourceKindView;
use super::writers::{WriterView, Writers};
use super::{Opened, named, open, who};
use crate::people::AllFacts;
use crate::people::fields::text_of;
use crate::tables::fact;
use crate::tables::kinds::SourceKind;

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_person_facts"))
        .description("List what is known about a person, field by field: the value, where and when it was seen, and who wrote it. A field without a value has null. Values that were there before are in earlier. What other parts noted says which part it is of.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("save_person_facts"))
        .changes(named::person("Writes these values into the fields of this person. The ones before them stay readable."))
        .description("Write values into the fields of a person, by the names list_person_facts gives. Only fields of the part people can be written. What you write stands from now on, and the value before it stays readable. Null empties a field. Write only what somebody told you or what you read, never a guess.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// A value for a field of a person.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonFactInput)]
struct FactInput {
    /// The field, such as `people.role` or `people.own-plan`.
    name: String,
    /// The value as a text: a number in digits, a day as 2026-12-01, `yes` or `no`, or one of the choices. Null empties the
    /// field.
    #[schema(required = true)]
    value: Option<String>,
}

/// Values for fields of a person.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonFactsInput)]
pub(crate) struct FactsInput {
    /// Up to 50. What is left out stays as it is.
    facts: Vec<FactInput>,
}

/// Where and when a value was seen.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = KnownFactSeen)]
struct SeenView {
    kind: SourceKindView,
    /// Where exactly: the name of a file, a form, a page. Null when nobody said.
    #[schema(required = true)]
    place: Option<String>,
    /// The site it was read at.
    #[schema(required = true)]
    site: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    at: OffsetDateTime,
    by: WriterView,
}

/// A value of a field that has choices.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = KnownFactChoice)]
struct ChoiceView {
    value: String,
    /// What people read.
    label: String,
}

/// A field of a person or a company with the value in it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = KnownFact)]
pub(super) struct FactView {
    /// The name of the field.
    name: String,
    /// What people read, as it stands within a sentence.
    label: String,
    /// The part of Pinler the field belongs to. Only those of `people` can be written here.
    part: String,
    kind: FieldKindView,
    /// What can be chosen, for a field of the kind choice.
    choices: Vec<ChoiceView>,
    /// What it is about, when there can be several, such as one for each product or for each technology.
    #[schema(required = true)]
    about: Option<Uuid>,
    /// The value as a text. Null when none is known.
    #[schema(required = true)]
    value: Option<String>,
    /// Where it is from. Null when there is no value.
    #[schema(required = true)]
    seen: Option<SeenView>,
    /// After this it no longer counts.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    ends_at: Option<OffsetDateTime>,
}

/// Everything known about a person.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonFacts)]
pub(crate) struct FactsView {
    /// The fields of the person, also the empty ones, and then what other parts noted.
    pub(super) facts: Vec<FactView>,
    /// The values that were there before, the latest first. Of each field the last ten are kept.
    pub(super) earlier: Vec<FactView>,
}

fn choices_of(kind: &FieldKind) -> Vec<ChoiceView> {
    let FieldKind::Choice(choices) = kind else {
        return Vec::new();
    };
    let choices = choices.iter().map(|choice| ChoiceView {
        value: choice.value.clone(),
        label: choice.label.clone(),
    });
    choices.collect()
}

/// A field with the value somebody has in it, or without one.
fn view(field: &PersonField, fact: Option<&fact::Model>, writers: &Writers) -> FactView {
    let seen = fact.map(|fact| {
        let source = &fact.source.0;
        SeenView {
            kind: SourceKind::from(source.kind).into(),
            place: Some(source.place.clone()).filter(|place| !place.is_empty()),
            site: source.host.clone(),
            at: fact.observed_at,
            by: writers.view(&fact.set_by.0),
        }
    });
    FactView {
        name: field.name.to_string(),
        label: field.label.clone(),
        part: field.name.module().to_owned(),
        kind: FieldKindView::of(&field.kind),
        choices: choices_of(&field.kind),
        about: fact.and_then(|fact| fact.about),
        value: fact.and_then(fact::Model::value).as_ref().map(text_of),
        seen,
        ends_at: fact.and_then(|fact| fact.ends_at),
    }
}

async fn shown(
    cx: &ModuleContext,
    caller: &Principal,
    opened: &Opened,
    person: ContactId,
) -> ApiResult<FactsView> {
    let known = opened.people(cx).everything_about(person).await?;
    all_of(cx, caller, &known).await
}

/// Everything known about one person or company, with the names of whoever wrote it.
pub(super) async fn all_of(
    cx: &ModuleContext,
    caller: &Principal,
    known: &AllFacts,
) -> ApiResult<FactsView> {
    let current = known.fields.iter().filter_map(|(_, fact)| fact.as_ref());
    let all = current.chain(&known.others).chain(&known.earlier);
    let writers = Writers::of(cx, caller, all.map(|fact| &fact.set_by.0)).await?;

    let scope = TenantScope::of(caller);
    let said = cx.declared::<PersonField>(&scope).all().await?.into_iter();
    let own = known.fields.iter().map(|(field, _)| field.clone());
    let declared: Vec<PersonField> = own.chain(said.map(|said| said.what)).collect();
    // A part that is not here any more leaves what it noted, and nobody says what that means.
    let with_field = |fact: &fact::Model| {
        let field = declared
            .iter()
            .find(|field| field.name.as_str() == fact.name);
        field.map(|field| view(field, Some(fact), &writers))
    };
    let own = known.fields.iter();
    let own = own.map(|(field, fact)| view(field, fact.as_ref(), &writers));
    Ok(FactsView {
        facts: own
            .chain(known.others.iter().filter_map(with_field))
            .collect(),
        earlier: known.earlier.iter().filter_map(with_field).collect(),
    })
}

/// List what is known about a person
///
/// Every field with its value, where and when it was seen, and who wrote it. Of each field the ten values before it are
/// kept.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/{personId}/facts",
    operation_id = "listPersonFacts",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    responses((status = 200, description = "Successful response.", body = FactsView))
)]
pub(crate) async fn list_person_facts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<FactsView>> {
    let opened = open(&cx, &caller, id).await?;
    let view = shown(&cx, &caller, &opened, ContactId(person)).await?;
    Ok(Json(view))
}

/// Write values into the fields of a person
///
/// All of them are written, or none. What is written stands from now on, and the value before it stays as an earlier one.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/people/{personId}/facts",
    operation_id = "savePersonFacts",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = FactsInput,
    responses((status = 200, description = "Successful response.", body = FactsView))
)]
pub(crate) async fn save_person_facts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<FactsInput>,
) -> ApiResult<Json<FactsView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let person = ContactId(person);
    let given = input.facts.into_iter();
    let given = given.map(|one| (one.name, one.value)).collect();
    opened.people(&cx).save_facts(person, given, actor).await?;
    let view = shown(&cx, &caller, &opened, person).await?;
    opened.txn.commit().await?;
    Ok(Json(view))
}
