// SPDX-License-Identifier: Apache-2.0
//! Two people of the project who are one: what would become of them, making one of them, and taking it back.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_delivery_api::{Addressee, AskBlocks, Block, DeliverySuppression};
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::ContactId;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::ProjectId;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::views::{LoginView, PersonView};
use super::writers::{WriterView, Writers};
use super::{named, open, who};
use crate::people::Whole;
use crate::people::merge::Join;
use crate::same::preview::{Choice, Has, Line, Why};
use crate::same::undo::Merged;
use crate::tables::person;

pub(crate) fn preview_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("preview_merge"))
        .description("Show two people of a project beside each other, line by line, and which value would stand after they are made one. It also names the values that would not be shown any more, and what an undo does not bring back. merge_people with the same input does exactly this. It changes nothing. Show all of it to whoever you work for before you merge the two.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn merge_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("merge_people"))
        .changes(named::both("Makes one person of these two. It can be taken back for 30 days."))
        .undone_by(Undo::by(ToolName::from_static("undo_merge")).answer("mergeId", "mergeId"))
        .description("Make one person of two. Everything about both is kept, and it can be taken back for 30 days. Only do this when somebody told you that the two are one, and after preview_merge. Leave takes out, in both tools, unless somebody chose otherwise: then it names every line in which the value of the one who goes shall stand, and the preview with it shows what that gives.")
        .hints(ToolHints::writes().destructive(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_merges"))
        .description("List the people who were made one in a project, the latest first, with who did it and until when it can be taken back.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn undo_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("undo_merge"))
        .changes(named::merge("Makes two people of this one again. The pair is not proposed again."))
        .description("Make two people again of two that were merged by mistake, within 30 days. Both get back what they had. The pair is not proposed again.")
        .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// Two people of the project who are one, or may be.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = MergePeopleInput)]
pub(crate) struct MergeInput {
    /// The one whose id and details stay.
    stays: Uuid,
    /// The one whose id leads to the other one afterwards.
    goes: Uuid,
    /// The lines of the preview in which the value of the one who goes shall stand, by their `what`. In every other line the
    /// one who stays keeps their value when they have one, so an empty list keeps all of theirs. Left out, the newer value
    /// of each line stands, and an address that may be written to goes before one that may not.
    #[schema(required = false, max_items = 100)]
    takes: Option<Vec<String>>,
}

/// Why one of two values would stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = MergeLineWhy)]
enum WhyView {
    /// The other one has none.
    OnlyOne,
    /// Both have the same.
    Same,
    /// The other address may not be written to.
    MayBeWrittenTo,
    /// It was seen later.
    Newer,
    /// Nobody knows which one is newer, so the one who stays keeps theirs.
    Own,
    /// The one who stays had one, and somebody took it away after the other one was seen.
    Emptied,
    /// `takes` says so. Without it the other one of the two would stand.
    Chosen,
}

impl From<Why> for WhyView {
    fn from(why: Why) -> Self {
        match why {
            Why::OnlyOne => Self::OnlyOne,
            Why::Same => Self::Same,
            Why::MayBeWrittenTo => Self::MayBeWrittenTo,
            Why::Newer => Self::Newer,
            Why::Own => Self::Own,
            Why::Emptied => Self::Emptied,
            Why::Chosen => Self::Chosen,
        }
    }
}

/// What one of the two has.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = MergeLineValue)]
struct HasView {
    value: String,
    /// Null when nobody knows.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    seen_at: Option<OffsetDateTime>,
}

impl From<Has> for HasView {
    fn from(has: Has) -> Self {
        Self {
            value: has.value,
            seen_at: has.seen_at,
        }
    }
}

/// One line of the two beside each other.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = MergeLine)]
struct LineView {
    /// `address`, `note`, or the name of a field. Give this in `takes` to have the value of the one who goes.
    what: String,
    /// What people read, as it stands within a sentence.
    label: String,
    /// Null when they have none.
    #[schema(required = true)]
    stays: Option<HasView>,
    /// Null when they have none.
    #[schema(required = true)]
    goes: Option<HasView>,
    /// Whether the value of the one who goes would stand.
    takes: bool,
    why: WhyView,
}

impl From<Line> for LineView {
    fn from(line: Line) -> Self {
        Self {
            what: line.what.name().to_owned(),
            label: line.label,
            stays: line.stays.map(Into::into),
            goes: line.goes.map(Into::into),
            takes: line.takes,
            why: line.why.into(),
        }
    }
}

/// A value that would not be shown any more.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = MergeLoss)]
struct LostView {
    /// The line it is in.
    what: String,
    /// What people read, as it stands within a sentence.
    label: String,
    value: String,
}

/// Two people beside each other. Tags, notes, sources and everything else that is not a line is kept of both.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = MergePreview)]
pub(crate) struct PreviewView {
    stays: PersonView,
    goes: PersonView,
    /// Everything at least one of them has, the address first.
    lines: Vec<LineView>,
    /// The values that would not be shown any more after a merge with the same `takes`. An undo brings them back. What
    /// other parts noted is not in it: of two such values the newer one stands.
    lost: Vec<LostView>,
    /// What an undo does not bring back, as sentences. Show them before somebody merges.
    not_undone: Vec<String>,
    /// Why nobody may write to the address of the one who stays, as a sentence. Null when nothing speaks against it.
    #[schema(required = true)]
    stays_blocked: Option<String>,
    /// The same of the one who goes. After a merge what speaks against either of them counts for both.
    #[schema(required = true)]
    goes_blocked: Option<String>,
}

/// Somebody who was merged, by what the project knew them as.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = MergedPerson)]
struct MergedPersonView {
    id: Uuid,
    #[schema(required = true)]
    name: Option<String>,
    #[schema(required = true)]
    address: Option<String>,
    /// Where they have a login, when the project knows them by one.
    #[schema(required = true)]
    login: Option<LoginView>,
}

impl From<&person::Model> for MergedPersonView {
    fn from(row: &person::Model) -> Self {
        Self {
            id: row.contact_id,
            name: row.name.clone(),
            address: row.address.clone(),
            login: LoginView::of(row),
        }
    }
}

/// Which merges somebody wants to see.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Asked {
    /// Only this one.
    #[param(required = false, nullable = false)]
    merge_id: Option<Uuid>,
}

/// Two people who were made one.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeopleMerge)]
pub(crate) struct MergeView {
    id: Uuid,
    stays: MergedPersonView,
    goes: MergedPersonView,
    by: WriterView,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    at: OffsetDateTime,
    /// Until when it can be taken back. Null when it was, or cannot be any more, and as long as a later merge of the one
    /// who stayed has to be taken back first.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    can_undo_until: Option<OffsetDateTime>,
    /// When it was taken back.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    undone_at: Option<OffsetDateTime>,
    #[schema(required = true)]
    undone_by: Option<WriterView>,
}

/// What came of a merge.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeopleMerged)]
pub(crate) struct MergedView {
    /// Under this id it can be taken back.
    merge_id: Uuid,
    merge: MergeView,
    /// The one who stayed, as they are now.
    person: PersonView,
}

async fn shown(
    cx: &ModuleContext,
    caller: &Principal,
    merges: &[Merged],
) -> ApiResult<Vec<MergeView>> {
    let by = merges.iter().map(|one| &one.row.by.0);
    let undone_by = merges.iter().filter_map(|one| one.row.undone_by.as_ref());
    let writers = Writers::of(cx, caller, by.chain(undone_by.map(|by| &by.0))).await?;
    let now = cx.now();
    let views = merges.iter().map(|one| MergeView {
        id: one.row.id,
        stays: (&one.stays).into(),
        goes: (&one.goes).into(),
        by: writers.view(&one.row.by.0),
        at: one.row.at,
        can_undo_until: one.can_undo_until(now),
        undone_at: one.row.undone_at,
        undone_by: one.row.undone_by.as_ref().map(|by| writers.view(&by.0)),
    });
    Ok(views.collect())
}

async fn one(cx: &ModuleContext, caller: &Principal, merge: Merged) -> ApiResult<MergeView> {
    let mut views = shown(cx, caller, &[merge]).await?;
    Ok(views.pop().ok_or_else(Problem::internal)?)
}

/// Why nobody may write to each of these two, as far as the part that keeps the list is on.
async fn blocked(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
    two: [&Whole; 2],
) -> ApiResult<[Option<&'static str>; 2]> {
    let mut found = [None, None];
    let scope = TenantScope::of(caller);
    let Ok(list) = cx.service::<dyn DeliverySuppression>(&scope).await else {
        return Ok(found);
    };
    let addresses = two.iter().enumerate();
    let addresses: Vec<(usize, &str)> = addresses
        .filter_map(|(place, whole)| Some((place, whole.person.address.as_deref()?)))
        .collect();
    if addresses.is_empty() {
        return Ok(found);
    }
    let people = addresses.iter();
    let people = people.map(|(_, address)| Addressee::Address((*address).into()));
    let asked = AskBlocks {
        project,
        audience: None,
        people: people.collect(),
    };
    let standings = list.ask(&cx.call(&caller.workspace), asked).await?;
    for ((place, _), standing) in addresses.into_iter().zip(standings) {
        found[place] = standing.blocks.first().map(Block::sentence);
    }
    Ok(found)
}

/// Preview a merge
///
/// Both people beside each other, line by line, which value would stand, and why. It names what would not be shown any more
/// and what an undo does not bring back. Nothing is changed.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/merge/preview",
    operation_id = "previewMerge",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = MergeInput,
    responses((status = 200, description = "Successful response.", body = PreviewView))
)]
pub(crate) async fn preview_merge(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<MergeInput>,
) -> ApiResult<Json<PreviewView>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let both = people.both(ContactId(input.stays), ContactId(input.goes));
    let both = both.await?;
    let chosen = match &input.takes {
        Some(names) => Some(Choice::These(people.chosen(names).await?)),
        None => None,
    };
    let project = opened.project;
    opened.txn.commit().await?;
    let blocked = blocked(&cx, &caller, project, [&both.stays, &both.goes]).await?;
    let choice = chosen.unwrap_or_else(|| both.as_shown(blocked.map(|why| why.is_none())));
    let lines = both.lines(&choice);
    let lost = lines.iter().filter_map(|line| {
        Some(LostView {
            what: line.what.name().to_owned(),
            label: line.label.clone(),
            value: line.lost()?.value.clone(),
        })
    });
    let lost = lost.collect();
    let not_undone = both.not_undone().into_iter().map(str::to_owned);
    let [stays_blocked, goes_blocked] = blocked.map(|why| why.map(str::to_owned));
    Ok(Json(PreviewView {
        stays: PersonView::from(&both.stays),
        goes: PersonView::from(&both.goes),
        lines: lines.into_iter().map(Into::into).collect(),
        lost,
        not_undone: not_undone.collect(),
        stays_blocked,
        goes_blocked,
    }))
}

/// Merge two people
///
/// Makes one person of two. Tags, facts, sources, notes and addresses of both are kept, and the id of the one who goes
/// leads to the one who stays. It can be taken back for 30 days.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/merge",
    operation_id = "mergePeople",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = MergeInput,
    responses((status = 200, description = "Successful response.", body = MergedView))
)]
pub(crate) async fn merge_people(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<MergeInput>,
) -> ApiResult<Json<MergedView>> {
    let actor = who(&caller)?;
    let (stays, goes) = (ContactId(input.stays), ContactId(input.goes));
    let mut opened = open(&cx, &caller, id).await?;
    let choice = if let Some(names) = &input.takes {
        Choice::These(opened.people(&cx).chosen(names).await?)
    } else {
        // Whether an address may be written to is asked of another part, and nobody waits for it with a row in hand.
        let both = opened.people(&cx).both(stays, goes).await?;
        let project = opened.project;
        opened.txn.commit().await?;
        let blocked = blocked(&cx, &caller, project, [&both.stays, &both.goes]).await?;
        opened = open(&cx, &caller, id).await?;
        both.as_shown(blocked.map(|why| why.is_none()))
    };
    let people = opened.people(&cx);
    let join = Join {
        stays,
        goes,
        choice: Some(&choice),
        by: &actor,
    };
    let (contact, merge) = people.join(join).await?;
    let merge = people.one_merge(merge).await?;
    let person = people.read(&[contact.id]).await?.pop();
    let person = person.map(|(_, whole)| PersonView::from(&whole));
    let person = person.ok_or_else(Problem::internal)?;
    opened.txn.commit().await?;
    let merge = one(&cx, &caller, merge).await?;
    Ok(Json(MergedView {
        merge_id: merge.id,
        merge,
        person,
    }))
}

/// List merges
///
/// The people of the project who were made one, the latest first.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/people/merges",
    operation_id = "listMerges",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project."), Asked, Paging),
    responses((status = 200, description = "Successful response.", body = Vec<MergeView>))
)]
pub(crate) async fn list_merges(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<Asked>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<MergeView>>> {
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let (limit, offset) = (paging.limit(), paging.offset());
    let merges = people.list_merges(asked.merge_id, limit, offset).await?;
    Ok(Json(shown(&cx, &caller, &merges).await?))
}

/// Undo a merge
///
/// Makes two people again, each with what they had. What somebody wrote since stays with the one who stayed, only a new
/// source stays with the one of the two it was given for. The two are not proposed again. After 30 days it is refused.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/people/merges/{mergeId}/undo",
    operation_id = "undoMerge",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("mergeId" = Uuid, Path, description = "The merge.")
    ),
    responses(
        (status = 200, description = "Successful response.", body = MergeView),
        (status = 409, description = "It is too long ago, or one of them was merged once more since.")
    )
)]
pub(crate) async fn undo_merge(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, merge)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<MergeView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    people.undo_merge(merge, &actor).await?;
    let merge = people.one_merge(merge).await?;
    opened.txn.commit().await?;
    Ok(Json(one(&cx, &caller, merge).await?))
}
