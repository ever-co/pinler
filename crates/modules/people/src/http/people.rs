// SPDX-License-Identifier: Apache-2.0
//! Finding, adding, reading and changing the people of a project.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{ContactId, FillRule, FindOrCreate, UpdateContact};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::input::{Changes, NewPerson};
use super::views::{DetailView, NumbersView, PageView, PersonView};
use super::{named, open, who};
use crate::paging::Place;
use crate::people::list::{Among, Sorted, Wanted};
use crate::people::{Halt, People};

/// How many people one page has when nobody says.
const USUAL: u32 = 50;

pub(crate) fn find_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("find_people"))
        .description("List the people this project knows, 50 a page, with the exact number of them. A search word is looked for in name, address, company and login, and company narrows the list to who works there. The first page counts the whole list; give next as after for the page behind it.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn numbers_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_people_numbers"))
        .no_outside_text()
        .description("Count the people this project knows, and how many of them have an address.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_person"))
        .description("Add one person to this project: an address, or a login with its link, and how they are known. Ask whoever you work for how they know this person and never guess it. If the project knows the person already, only empty details are filled, and newHere is false. Nothing is sent to anybody.")
        .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_person"))
        .description("Read one person of this project: details, tags, earlier addresses, where they work and worked, what they look after, who introduced them, and every source with its day and whether it allows mail.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_person"))
        .changes(named::person("Changes the details of this person."))
        .description("Change details of one person. What is left out stays, and null clears a detail. A new address needs its source; the old one stays readable as an earlier address.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// By what a list of people is sorted. Whoever has nothing there comes last.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = PeopleSort)]
pub(crate) enum SortInput {
    /// When the project came to know them.
    #[default]
    Added,
    Name,
    Company,
    /// When they last wrote.
    LastHeard,
    Changed,
}

impl SortInput {
    const fn sorted(self) -> Sorted {
        match self {
            Self::Added => Sorted::Added,
            Self::Name => Sorted::Name,
            Self::Company => Sorted::Company,
            Self::LastHeard => Sorted::LastHeard,
            Self::Changed => Sorted::Changed,
        }
    }

    /// Names go from A to Z, and the latest day comes first.
    const fn goes_down(self) -> bool {
        !matches!(self, Self::Name | Self::Company)
    }
}

/// Which people of the project somebody wants to see.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PeopleSearch)]
pub(crate) struct SearchInput {
    /// Each word has to be in the name, the address, the company or the login. Capital letters make no difference.
    #[schema(required = false, max_length = 200)]
    search: Option<String>,
    /// Only who works at this company of the project.
    #[schema(required = false)]
    company: Option<Uuid>,
    #[schema(required = false)]
    sort: Option<SortInput>,
    /// The highest first. Left out, names go from A to Z and the latest day comes first.
    #[schema(required = false)]
    descending: Option<bool>,
    /// The `next` of the page before, with the same search and the same order.
    #[schema(required = false, max_length = 1000)]
    after: Option<String>,
    /// How many people the page has, 50 when left out.
    #[schema(required = false, minimum = 1, maximum = 200)]
    limit: Option<u32>,
}

impl SearchInput {
    fn wanted(self) -> Result<Wanted, Problem> {
        let sort = self.sort.unwrap_or_default();
        let after = self.after.as_deref().map(|text| {
            let refused = "Give the place exactly as the page before gave it.";
            let place = Place::read(sort.sorted().is_a_moment(), text);
            place.ok_or_else(|| Problem::new(422, "invalid_cursor", refused))
        });
        Ok(Wanted {
            among: Among {
                search: self.search.unwrap_or_default(),
                company: self.company,
            },
            sorted: sort.sorted(),
            downward: self.descending.unwrap_or_else(|| sort.goes_down()),
            after: after.transpose()?,
            limit: self.limit.unwrap_or(USUAL).into(),
        })
    }
}

/// Somebody as the project knows them now, read back from its rows.
pub(super) async fn detail(people: &People<'_>, id: ContactId) -> Result<DetailView, Halt> {
    let whole = people.one(id).await?;
    let struck = people.struck_of(&whole).await?;
    let career = people.career_of(&whole).await?;
    let ties = people.ties_of(&whole).await?;
    Ok(DetailView::of(&whole, struck, career.into(), ties.into()))
}

/// Find people of a project
///
/// The people this project knows, a page at a time, with the exact number of the whole list on the first page. The search
/// words are in the body of the request, because they are often a name or an address.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/search",
    operation_id = "findPeople",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SearchInput,
    responses(
        (status = 200, description = "Successful response.", body = PageView),
        (status = 422, description = "The place after which the page starts is none.")
    )
)]
pub(crate) async fn find_people(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SearchInput>,
) -> ApiResult<Json<PageView>> {
    let wanted = input.wanted()?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let found = people.list(&wanted).await?;
    let numbers = match &wanted.after {
        None => Some(people.count(&wanted.among).await?),
        Some(_) => None,
    };
    Ok(Json(PageView {
        people: found.people.iter().map(PersonView::from).collect(),
        next: found.next.map(|next| next.text()),
        numbers: numbers.map(NumbersView::from),
    }))
}

/// Count the people of a project
///
/// How many people this project knows, and how many of them have an address. Made-up people are not counted.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/numbers",
    operation_id = "getPeopleNumbers",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = NumbersView))
)]
pub(crate) async fn get_people_numbers(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<NumbersView>> {
    let opened = open(&cx, &caller, id).await?;
    let numbers = opened.people(&cx).count(&Among::default()).await?;
    Ok(Json(numbers.into()))
}

/// The person who was added, or who was here already.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AddedPerson)]
pub(crate) struct AddedView {
    #[serde(flatten)]
    detail: DetailView,
    /// Whether this project did not know them before. It says nothing about other projects.
    new_here: bool,
}

/// Add a person
///
/// Adds somebody by their address, or by a login with its link, and notes how they are known. If this project knows them
/// already, only empty details are filled. Whether another project knows them is not said.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people",
    operation_id = "addPerson",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = NewPerson,
    responses((status = 200, description = "Successful response.", body = AddedView))
)]
pub(crate) async fn add_person(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<NewPerson>,
) -> ApiResult<Json<AddedView>> {
    let actor = who(&caller)?;
    let wanted = input.wanted(cx.now())?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let wanted = FindOrCreate {
        project: opened.project,
        whom: wanted.whom,
        profile: wanted.profile,
        source: wanted.source,
        fill: FillRule::EmptyOnly,
        actor,
    };
    let found = people.find_or_create(&wanted).await?;
    let detail = detail(&people, found.contact.id).await?;
    opened.txn.commit().await?;
    let new_here = found.new_here;
    Ok(Json(AddedView { detail, new_here }))
}

/// Get a person
///
/// Everything this project knows about one person beside their notes. The id of somebody who was merged answers with the
/// person they are now.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/{personId}",
    operation_id = "getPerson",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn get_person(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DetailView>> {
    let opened = open(&cx, &caller, id).await?;
    let detail = detail(&opened.people(&cx), ContactId(person)).await?;
    Ok(Json(detail))
}

/// Change a person
///
/// Changes the details that are given, and null clears one. A new address needs a source. The person keeps their id, and
/// the old address stays as an earlier one.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/people/{personId}",
    operation_id = "updatePerson",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = Changes,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn update_person(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<Changes>,
) -> ApiResult<Json<DetailView>> {
    let actor = who(&caller)?;
    let changed = input.changed(cx.now())?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let update = UpdateContact {
        project: opened.project,
        contact: ContactId(person),
        changes: changed.changes,
        address: changed.address,
        source: changed.source,
        actor,
    };
    let contact = people.update(&update).await?;
    let detail = detail(&people, contact.id).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}
