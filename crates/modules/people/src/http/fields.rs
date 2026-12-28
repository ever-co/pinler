// SPDX-License-Identifier: Apache-2.0
//! The fields a project has of its own.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::FieldKind;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, named, open};
use crate::people::field_list::FieldChange;
use crate::people::fields::fact_name;
use crate::tables::kinds::ValueKind;

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_people_fields"))
        .description("List the fields this project has of its own for people, each with its kind, its choices, and how many people have a value in it.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_people_field"))
        .undone_by(Undo::by(ToolName::from_static("remove_people_field")).answer("field", "key"))
        .description("Add a field of its own to this project, such as Plan or Contract end. A project has at most 50, and the kind of one cannot be changed later. A field with the same name that was removed within a week comes back with its values.")
        .hints(ToolHints::writes().destructive(false).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_people_field"))
        .changes(named::field("Gives this field another label, or other choices."))
        .description("Give a field of this project another label, or other choices. People keep the values they have.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn remove_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("remove_people_field"))
        .changes(named::field("Removes this field from the project. After a week its values are gone for good."))
        .description("Remove a field from this project. Nobody sees its values any more or can write new ones, and after a week they are gone for good. Say first how many people have a value in it.")
        .hints(ToolHints::writes().destructive(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = PeopleFieldKind)]
pub(crate) enum FieldKindView {
    /// A text of up to 500 characters.
    Text,
    /// A whole number.
    Number,
    /// A day.
    Day,
    /// Yes or no.
    YesOrNo,
    /// One of its choices.
    Choice,
}

impl FieldKindView {
    pub(super) const fn of(kind: &FieldKind) -> Self {
        match kind {
            FieldKind::Text => Self::Text,
            FieldKind::Number | FieldKind::Cents | FieldKind::Score => Self::Number,
            FieldKind::Day => Self::Day,
            FieldKind::YesOrNo => Self::YesOrNo,
            FieldKind::Choice(_) | FieldKind::Id => Self::Choice,
        }
    }
}

impl From<FieldKindView> for ValueKind {
    fn from(kind: FieldKindView) -> Self {
        match kind {
            FieldKindView::Text => Self::Text,
            FieldKindView::Number => Self::Number,
            FieldKindView::Day => Self::Day,
            FieldKindView::YesOrNo => Self::YesOrNo,
            FieldKindView::Choice => Self::Choice,
        }
    }
}

impl From<ValueKind> for FieldKindView {
    fn from(kind: ValueKind) -> Self {
        match kind {
            ValueKind::Text => Self::Text,
            ValueKind::Number => Self::Number,
            ValueKind::Day => Self::Day,
            ValueKind::YesOrNo => Self::YesOrNo,
            ValueKind::Choice => Self::Choice,
        }
    }
}

/// A new field.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = NewPeopleField)]
pub(crate) struct NewField {
    /// What people read. Up to 80 characters.
    label: String,
    kind: FieldKindView,
    /// What can be chosen, for a field of the kind choice: up to 100.
    #[schema(required = false)]
    choices: Option<Vec<String>>,
}

/// What changes about a field. A member that is left out stays as it is.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PeopleFieldChange)]
pub(crate) struct ChangedField {
    #[schema(required = false)]
    label: Option<String>,
    /// Every choice from now on. Somebody who has one that is not in the list keeps it.
    #[schema(required = false)]
    choices: Option<Vec<String>>,
}

/// A field a project has of its own.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeopleField)]
pub(crate) struct FieldView {
    /// Its key among the own fields of a person.
    key: String,
    /// Its name among everything known about a person, and in a rule.
    #[schema(required = true)]
    name: Option<String>,
    label: String,
    kind: FieldKindView,
    choices: Vec<String>,
    /// How many people have a value in it. Made-up people are not counted.
    people: u64,
}

/// What happens to the values of a field that was removed.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = RemovedPeopleField)]
pub(crate) struct RemovedView {
    /// How many people have a value in it.
    people: u64,
    /// Until then a field with the same name and kind gets them back.
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    kept_until: OffsetDateTime,
}

async fn listed(cx: &ModuleContext, opened: &Opened) -> ApiResult<Vec<FieldView>> {
    let fields = opened.people(cx).field_list().await?.into_iter();
    let fields = fields.map(|(field, people)| FieldView {
        name: fact_name(&field.key).map(String::from),
        key: field.key,
        label: field.label,
        kind: field.kind.into(),
        choices: field.choices.0,
        people,
    });
    Ok(fields.collect())
}

async fn one(cx: &ModuleContext, opened: &Opened, key: &str) -> ApiResult<Json<FieldView>> {
    let fields = listed(cx, opened).await?.into_iter();
    let found = fields.into_iter().find(|field| field.key == key);
    Ok(Json(found.ok_or_else(Problem::internal)?))
}

/// List the fields a project has of its own
///
/// Each with how many people have a value in it. A project has at most 50.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/fields",
    operation_id = "listPeopleFields",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = Vec<FieldView>))
)]
pub(crate) async fn list_people_fields(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<FieldView>>> {
    let opened = open(&cx, &caller, id).await?;
    Ok(Json(listed(&cx, &opened).await?))
}

/// Add a field to a project
///
/// The kind of a field stays as it is. A field with the same name and kind that was removed within a week comes back with
/// its values.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/fields",
    operation_id = "addPeopleField",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = NewField,
    responses((status = 201, description = "The field.", body = FieldView))
)]
pub(crate) async fn add_people_field(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<NewField>,
) -> ApiResult<(StatusCode, Json<FieldView>)> {
    let opened = open(&cx, &caller, id).await?;
    let choices = input.choices.unwrap_or_default();
    let people = opened.people(&cx);
    let key = people.make_field(&input.label, input.kind.into(), &choices);
    let key = key.await?;
    let view = one(&cx, &opened, &key).await?;
    opened.txn.commit().await?;
    Ok((StatusCode::CREATED, view))
}

/// Change a field of a project
///
/// Another label, or other choices. People keep the values they have.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/people/fields/{field}",
    operation_id = "updatePeopleField",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("field" = String, Path, description = "The key of the field.")
    ),
    request_body = ChangedField,
    responses((status = 200, description = "Successful response.", body = FieldView))
)]
pub(crate) async fn update_people_field(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, field)): Path<(Uuid, String)>,
    Body(input): Body<ChangedField>,
) -> ApiResult<Json<FieldView>> {
    let opened = open(&cx, &caller, id).await?;
    let change = FieldChange {
        label: input.label,
        choices: input.choices,
    };
    opened.people(&cx).change_field(&field, change).await?;
    let view = one(&cx, &opened, &field).await?;
    opened.txn.commit().await?;
    Ok(view)
}

/// Remove a field from a project
///
/// Nobody sees its values any more. They are kept for a week and then they are gone for good.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/people/fields/{field}",
    operation_id = "removePeopleField",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("field" = String, Path, description = "The key of the field.")
    ),
    responses((status = 200, description = "Successful response.", body = RemovedView))
)]
pub(crate) async fn remove_people_field(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, field)): Path<(Uuid, String)>,
) -> ApiResult<Json<RemovedView>> {
    let opened = open(&cx, &caller, id).await?;
    let removed = opened.people(&cx).remove_field(&field).await?;
    opened.txn.commit().await?;
    Ok(Json(RemovedView {
        people: removed.people,
        kept_until: removed.kept_until,
    }))
}
