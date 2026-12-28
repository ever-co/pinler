// SPDX-License-Identifier: Apache-2.0
//! Where a person works and worked, what they look after, and who introduced them.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{ContactId, check_details};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::Date;
use time::format_description::well_known::Iso8601;
use utoipa::ToSchema;
use uuid::Uuid;

use super::input::given_or_null;
use super::people::detail;
use super::views::{DetailView, NamedCompanyView};
use super::{named, open, who};
use crate::or_nothing::OrNothing;
use crate::people::positions::{At, Career, Known, Position, Positions};
use crate::people::relations::{Introducer, Other, Relations, Ties};

pub(crate) fn positions_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("save_person_positions"))
        .changes(named::person("Writes where this person works and worked. The earlier positions are exactly these afterwards."))
        .description("Write where a person works now and where they worked before. The earlier positions are exactly the given ones afterwards, so read the person first and send back those that stay. Leave present out to keep it; null means they work nowhere. What you send as present takes the place of all of it, so send the company, the role and the days together. A company is one of this project by its id, or a name or site, which is added when it is new. Write only what somebody told you or what you read, never a guess.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn relations_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("save_person_relations"))
        .changes(named::person("Writes what this person looks after and who introduced them. Both lists are exactly these afterwards."))
        .description("Write what a person looks after, such as a product, and who introduced them. Both lists are exactly the given ones afterwards, so read the person first and send back what stays. Somebody who introduced them is a person of this project by id, or a name. Write only what somebody told you, never a guess.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// The company of a position: its id in this project, or else its name, its site or both.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PositionCompanyInput)]
struct CompanyInput {
    #[schema(required = false)]
    id: Option<Uuid>,
    /// Counts only without an id.
    #[schema(required = false, max_length = 200)]
    name: Option<String>,
    /// Counts only without an id.
    #[schema(required = false)]
    site: Option<String>,
}

/// A position somebody has or had.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PositionInput)]
struct PositionInput {
    #[schema(required = false)]
    company: Option<CompanyInput>,
    /// What they do there.
    #[schema(required = false, max_length = 200)]
    role: Option<String>,
    /// The first day, such as 2024-03-01.
    #[schema(required = false, format = Date)]
    from: Option<String>,
    /// The last day. Only an earlier position has one.
    #[schema(required = false, format = Date)]
    to: Option<String>,
}

/// Where somebody works and worked.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonPositionsInput)]
pub(crate) struct PositionsInput {
    /// Where they work now. Left out it stays as it is, and null means nowhere.
    #[serde(default, deserialize_with = "given_or_null")]
    #[schema(value_type = Option<PositionInput>, required = false)]
    present: Option<OrNothing<PositionInput>>,
    /// Every earlier position, up to 20.
    earlier: Vec<PositionInput>,
}

/// Who introduced somebody.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = IntroducerInput)]
struct IntroducerInput {
    /// A person of this project.
    #[schema(required = false)]
    person_id: Option<Uuid>,
    /// Counts only without an id.
    #[schema(required = false, max_length = 200)]
    name: Option<String>,
}

/// What somebody looks after, and who introduced them.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonRelationsInput)]
pub(crate) struct RelationsInput {
    /// Each project or product by its name, up to 20.
    looks_after: Vec<String>,
    /// Up to 20.
    introduced_by: Vec<IntroducerInput>,
}

fn day(text: Option<String>, path: &str, errors: &mut Vec<FieldProblem>) -> Option<Date> {
    let text = text.filter(|text| !text.trim().is_empty())?;
    let day = Date::parse(text.trim(), &Iso8601::DATE).ok();
    if day.is_none() {
        errors.push(FieldProblem {
            path: path.to_owned(),
            message: "must be a day, such as 2026-12-01".to_owned(),
        });
    }
    day
}

impl PositionInput {
    fn position(self, path: String, errors: &mut Vec<FieldProblem>) -> Position {
        let at = self.company.map(|company| match company.id {
            Some(id) => At::Known(id),
            None => At::Named {
                site: company.site,
                name: company.name,
            },
        });
        Position {
            at,
            role: self.role,
            from: day(self.from, &format!("{path}.from"), errors),
            to: day(self.to, &format!("{path}.to"), errors),
            path,
        }
    }
}

impl PositionsInput {
    fn positions(self) -> Result<Positions, Problem> {
        let mut errors = Vec::new();
        let present = self
            .present
            .map(|present| present.map(|one| one.position("present".to_owned(), &mut errors)));
        let mut earlier = Vec::new();
        for (index, one) in self.earlier.into_iter().enumerate() {
            earlier.push(one.position(format!("earlier.{index}"), &mut errors));
        }
        if errors.is_empty() {
            Ok(Positions { present, earlier })
        } else {
            Err(check_details(errors))
        }
    }
}

impl From<RelationsInput> for Relations {
    fn from(input: RelationsInput) -> Self {
        let introduced_by = input.introduced_by.into_iter();
        let introduced_by = introduced_by.map(|one| match one.person_id {
            Some(id) => Introducer::Known(ContactId(id)),
            None => Introducer::Named(one.name.unwrap_or_default()),
        });
        Self {
            looks_after: input.looks_after,
            introduced_by: introduced_by.collect(),
        }
    }
}

/// A position somebody has or had.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonPosition)]
struct PositionView {
    /// Null when only the role is known.
    #[schema(required = true)]
    company: Option<NamedCompanyView>,
    #[schema(required = true)]
    role: Option<String>,
    /// The first day.
    #[schema(format = Date, required = true)]
    from: Option<String>,
    /// The last day. Null where they work now, and where nobody knows.
    #[schema(format = Date, required = true)]
    to: Option<String>,
}

impl From<Known> for PositionView {
    fn from(known: Known) -> Self {
        Self {
            company: known.company.as_ref().map(NamedCompanyView::from),
            role: known.role,
            from: known.from.map(|day| day.to_string()),
            to: known.to.map(|day| day.to_string()),
        }
    }
}

/// Where somebody works and worked.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonPositions)]
pub(crate) struct PositionsView {
    /// Where they work now. Only this counts when people are chosen.
    #[schema(required = true)]
    present: Option<PositionView>,
    /// The latest first.
    earlier: Vec<PositionView>,
}

impl From<Career> for PositionsView {
    fn from(career: Career) -> Self {
        Self {
            present: career.present.map(PositionView::from),
            earlier: career.earlier.into_iter().map(PositionView::from).collect(),
        }
    }
}

/// Somebody who introduced a person, or whom they introduced.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OtherPerson)]
struct OtherView {
    /// Null for somebody this project knows by name alone.
    #[schema(required = true)]
    person_id: Option<Uuid>,
    /// Their name, or else their address or login.
    name: String,
}

impl From<Other> for OtherView {
    fn from(other: Other) -> Self {
        Self {
            person_id: other.id,
            name: other.name,
        }
    }
}

/// What somebody looks after, and who introduced whom. A person wrote it down.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonRelations)]
pub(crate) struct RelationsView {
    looks_after: Vec<String>,
    introduced_by: Vec<OtherView>,
    /// Whom this person introduced, the first 100 of them.
    introduced: Vec<OtherView>,
    /// How many people this person introduced.
    introduced_count: u64,
}

impl From<Ties> for RelationsView {
    fn from(ties: Ties) -> Self {
        let shown = |others: Vec<Other>| others.into_iter().map(OtherView::from).collect();
        Self {
            looks_after: ties.looks_after,
            introduced_by: shown(ties.introduced_by),
            introduced: shown(ties.introduced),
            introduced_count: ties.introduced_count,
        }
    }
}

/// Write where a person works and worked
///
/// The earlier positions are exactly these afterwards. Where they work now stays as it is when it is left out. A company the
/// project does not have yet is added.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/people/{personId}/positions",
    operation_id = "savePersonPositions",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = PositionsInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn save_person_positions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<PositionsInput>,
) -> ApiResult<Json<DetailView>> {
    let actor = who(&caller)?;
    let positions = input.positions()?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let person = ContactId(person);
    people.save_positions(person, positions, &actor).await?;
    let detail = detail(&people, person).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}

/// Write what a person looks after and who introduced them
///
/// Both lists are exactly these afterwards. Pinler never works out such a relation by itself.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/people/{personId}/relations",
    operation_id = "savePersonRelations",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = RelationsInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn save_person_relations(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<RelationsInput>,
) -> ApiResult<Json<DetailView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let person = ContactId(person);
    people.save_relations(person, &input.into(), &actor).await?;
    let detail = detail(&people, person).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}
