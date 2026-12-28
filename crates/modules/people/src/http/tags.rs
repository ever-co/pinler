// SPDX-License-Identifier: Apache-2.0
//! The tags of a person, and the tags of a project.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::ContactId;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::people::detail;
use super::views::DetailView;
use super::{Opened, named, open, who};

const ONE_CHANGE: &str = "Give a new name, or the tag to join this one into.";

pub(crate) fn set_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("set_person_tags"))
        .changes(named::person("Gives this person exactly these tags, and takes the others off.").shows("Tags until now", "person.tags[].name"))
        .description("Give a person exactly these tags. Tags they have now and that are not in the list are taken off, so read the person first. A tag the project does not have yet is made.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_people_tags"))
        .description("List the tags of this project for people and companies, each with how many people and companies have it.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_people_tag"))
        .changes(named::tag("Renames this tag, or joins it into another one for everybody who has it.").shows("Joined into", "[id=input.joinInto].name"))
        .description("Rename a tag, or join it into another one. After a join every person and company with the first tag has the second, and the first is gone for good.")
        .hints(ToolHints::writes().destructive(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn remove_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("remove_people_tag"))
        .changes(named::tag("Removes this tag from the project and from everybody who has it."))
        .description("Remove a tag from this project and from every person and company that has it. The people and companies stay. It cannot be undone, so say first how many have it.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// The tags a person has from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonTags)]
pub(crate) struct TagsInput {
    /// Every tag of the person, up to 50. Two that differ only in capital letters are one.
    tags: Vec<String>,
}

/// Another name for a tag, or the tag it becomes. One of the two.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PeopleTagChange)]
pub(crate) struct TagInput {
    /// The new name.
    #[schema(required = false)]
    name: Option<String>,
    /// The tag everybody with this one gets in its place.
    #[schema(required = false)]
    join_into: Option<Uuid>,
}

/// A tag of a project.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeopleTag)]
pub(crate) struct CountedView {
    id: Uuid,
    name: String,
    /// How many people have it. Made-up people are not counted.
    people: u64,
    /// How many companies have it.
    companies: u64,
}

/// Set the tags of a person
///
/// The person has exactly these tags afterwards. A new tag is made for the project, which has at most 500.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/people/{personId}/tags",
    operation_id = "setPersonTags",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("personId" = Uuid, Path, description = "The person.")
    ),
    request_body = TagsInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn set_person_tags(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, person)): Path<(Uuid, Uuid)>,
    Body(input): Body<TagsInput>,
) -> ApiResult<Json<DetailView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let person = ContactId(person);
    people.set_tags(person, input.tags, actor).await?;
    let detail = detail(&people, person).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}

async fn listed(cx: &ModuleContext, opened: &Opened) -> ApiResult<Json<Vec<CountedView>>> {
    let tags = opened.people(cx).tag_list().await?.into_iter();
    let tags = tags.map(|one| CountedView {
        id: one.tag.id,
        name: one.tag.name,
        people: one.people,
        companies: one.companies,
    });
    Ok(Json(tags.collect()))
}

/// List the tags of a project
///
/// In the order of the alphabet, each with how many people and companies have it.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/tags",
    operation_id = "listPeopleTags",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = Vec<CountedView>))
)]
pub(crate) async fn list_people_tags(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<CountedView>>> {
    let opened = open(&cx, &caller, id).await?;
    listed(&cx, &opened).await
}

/// Rename or join a tag
///
/// A new name holds for every person and company with the tag. Joined into another one, all of them have the other from now
/// on, and this one is gone. The answer is the list of tags.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/people/tags/{tagId}",
    operation_id = "updatePeopleTag",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("tagId" = Uuid, Path, description = "The tag.")
    ),
    request_body = TagInput,
    responses((status = 200, description = "Successful response.", body = Vec<CountedView>))
)]
pub(crate) async fn update_people_tag(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, tag)): Path<(Uuid, Uuid)>,
    Body(input): Body<TagInput>,
) -> ApiResult<Json<Vec<CountedView>>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    match (input.name, input.join_into) {
        (Some(name), None) => people.rename_tag(tag, &name).await?,
        (None, Some(other)) => people.join_tags(tag, other).await?,
        _ => return Err(Problem::bad_request(ONE_CHANGE).into()),
    }
    let tags = listed(&cx, &opened).await?;
    opened.txn.commit().await?;
    Ok(tags)
}

/// Remove a tag
///
/// Takes the tag from every person and company that has it. They stay.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/people/tags/{tagId}",
    operation_id = "removePeopleTag",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("tagId" = Uuid, Path, description = "The tag.")
    ),
    responses((status = 204, description = "The tag is gone."))
)]
pub(crate) async fn remove_people_tag(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, tag)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let opened = open(&cx, &caller, id).await?;
    opened.people(&cx).remove_tag(tag).await?;
    opened.txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
