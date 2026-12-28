// SPDX-License-Identifier: Apache-2.0
//! Finding, adding, reading and changing the companies of a project.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::{DeclName, ToolName};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{
    CompanyId, FindOrCreateCompany, Source, SourceKind, check_company_facts,
};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::facts::{FactView, FactsView, all_of};
use super::input::{cleared_by_null, given_or_null};
use super::views::{NamedCompanyView, SourceKindView, TagView};
use super::{Opened, named, open, who};
use crate::companies::change::CompanyChange;
use crate::companies::facts::{COUNTRY, SIZE, TECHNOLOGY, Typed, size_of};
use crate::companies::list::{Listed, Sorted, Wanted};
use crate::or_nothing::OrNothing;
use crate::paging::Place;
use crate::people::typed_by;
use crate::tables::source;

/// How many companies one page has when nobody says.
const USUAL: u32 = 50;

pub(crate) fn find_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("find_companies"))
        .description("List the companies this project knows, 50 a page, each with how many of its people are known, its tags and the technologies it uses. A search word is looked for in name and site. The first page counts the whole list; give next as after for the page behind it.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_company"))
        .description("Add one company to this project by its site, its name or both. One site is one company. If the project knows it already, only an empty name or site is filled, and newHere is false.")
        .hints(ToolHints::writes().destructive(false).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_company"))
        .description("Read one company of this project: name, site, tags, every fact with where and when it was seen, the values before it, and where the company comes from. Its people are in find_people with this company.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn update_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("update_company"))
        .changes(named::company("Changes the details of this company."))
        .description("Change the name, the site, the country or the size of a company, or the company it belongs to. What is left out stays, and null clears a detail. A company keeps a name or a site.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("save_company_facts"))
        .changes(named::company("Writes what is known about this company. The values before stay readable."))
        .description("Write what is known about a company: its fields by the names get_company gives, and the technologies it uses or no longer uses. The value before stays readable. Write only what somebody told you or what you read, never a guess.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn set_tags_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("set_company_tags"))
        .changes(named::company("Gives this company exactly these tags, and takes the others off.").shows("Tags until now", "company.tags[].name"))
        .description("Give a company exactly these tags. Tags it has now and that are not in the list are taken off, so read the company first. People and companies share the tags of a project. A tag the project does not have yet is made.")
        .hints(ToolHints::writes().destructive(true).idempotent(true).open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// By what a list of companies is sorted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = CompanySort)]
pub(crate) enum SortInput {
    /// When the project came to know them.
    #[default]
    Added,
    /// By the name, and by the site of one without a name.
    Name,
    Changed,
}

impl SortInput {
    const fn sorted(self) -> Sorted {
        match self {
            Self::Added => Sorted::Added,
            Self::Name => Sorted::Name,
            Self::Changed => Sorted::Changed,
        }
    }
}

/// Which companies of the project somebody wants to see.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CompanySearch)]
pub(crate) struct SearchInput {
    /// Each word has to be in the name or the site. Capital letters make no difference.
    #[schema(required = false, max_length = 200)]
    search: Option<String>,
    #[schema(required = false)]
    sort: Option<SortInput>,
    /// The highest first. Left out, names go from A to Z and the latest day comes first.
    #[schema(required = false)]
    descending: Option<bool>,
    /// The `next` of the page before, with the same search and the same order.
    #[schema(required = false, max_length = 1000)]
    after: Option<String>,
    /// How many companies the page has, 50 when left out.
    #[schema(required = false, minimum = 1, maximum = 200)]
    limit: Option<u32>,
}

impl SearchInput {
    fn wanted(self) -> Result<Wanted, Problem> {
        let sorted = self.sort.unwrap_or_default().sorted();
        let after = self.after.as_deref().map(|text| {
            let refused = "Give the place exactly as the page before gave it.";
            let place = Place::read(sorted.is_a_moment(), text);
            place.ok_or_else(|| Problem::new(422, "invalid_cursor", refused))
        });
        Ok(Wanted {
            search: self.search.unwrap_or_default(),
            sorted,
            downward: self.descending.unwrap_or_else(|| sorted.is_a_moment()),
            after: after.transpose()?,
            limit: self.limit.unwrap_or(USUAL).into(),
        })
    }
}

/// A company to add. It needs a name or a site.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = NewCompany)]
pub(crate) struct NewCompany {
    #[schema(required = false, max_length = 200)]
    name: Option<String>,
    /// Its site, such as `example.com`, or the address of a page there.
    #[schema(required = false)]
    site: Option<String>,
    /// Where you know it from, in words or as the address of a page.
    #[schema(required = false, max_length = 500)]
    place: Option<String>,
}

/// What changes about a company. A member that is left out stays as it is, and null clears it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CompanyChanges)]
pub(crate) struct Changes {
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false, max_length = 200)]
    name: Option<String>,
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false)]
    site: Option<String>,
    /// The country it is in, as two capital letters, such as DE.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false)]
    country: Option<String>,
    /// How many people work there: a number, or a range such as 11-50 or 1000+.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false)]
    size: Option<String>,
    /// The company of this project it belongs to.
    #[serde(default, deserialize_with = "given_or_null")]
    #[schema(value_type = Option<Uuid>, required = false)]
    belongs_to: Option<OrNothing<Uuid>>,
}

/// A value for a field of a company.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CompanyFactInput)]
struct FactInput {
    /// The field: `people.company-country` or `people.company-size`.
    name: String,
    /// The value as a text. Null empties the field.
    #[schema(required = true)]
    value: Option<String>,
}

/// What a company uses from now on, and what it no longer uses.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CompanyTechnologies)]
struct TechnologiesInput {
    /// Each by its name, such as PostgreSQL. Capital letters make no difference.
    #[serde(default)]
    #[schema(required = false)]
    add: Vec<String>,
    #[serde(default)]
    #[schema(required = false)]
    take_off: Vec<String>,
}

/// What is known about a company.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CompanyFactsInput)]
pub(crate) struct FactsInput {
    /// What is left out stays as it is.
    #[serde(default)]
    #[schema(required = false)]
    facts: Vec<FactInput>,
    #[serde(default)]
    #[schema(required = false)]
    technologies: TechnologiesInput,
}

/// The tags a company has from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CompanyTags)]
pub(crate) struct TagsInput {
    /// Every tag of the company, up to 50. Two that differ only in capital letters are one.
    tags: Vec<String>,
}

fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

impl Changes {
    fn change(self) -> CompanyChange {
        let typed = |path: &str, name: DeclName, text: String| Typed {
            path: path.to_owned(),
            name,
            text: filled(Some(text)),
        };
        let country = self.country.map(|text| typed("country", COUNTRY, text));
        let size = self.size.map(|text| typed("size", SIZE, text));
        CompanyChange {
            name: self.name,
            site: self.site,
            belongs_to: self.belongs_to,
            facts: country.into_iter().chain(size).collect(),
            takes_off: Vec::new(),
        }
    }
}

impl FactsInput {
    fn change(self) -> Result<CompanyChange, Problem> {
        let mut facts = Vec::new();
        let mut errors = Vec::new();
        let mut seen = BTreeSet::new();
        for (index, fact) in self.facts.into_iter().enumerate() {
            let mut names = [COUNTRY, SIZE].into_iter();
            let Some(name) = names.find(|name| name.as_str() == fact.name) else {
                errors.push(FieldProblem {
                    path: format!("facts.{index}.name"),
                    message: "must be people.company-country or people.company-size".to_owned(),
                });
                continue;
            };
            if !seen.insert(fact.name) {
                errors.push(FieldProblem {
                    path: format!("facts.{index}.name"),
                    message: "is here twice".to_owned(),
                });
                continue;
            }
            facts.push(Typed {
                path: format!("facts.{index}.value"),
                name,
                text: filled(fact.value),
            });
        }
        if !errors.is_empty() {
            return Err(check_company_facts(errors));
        }
        let uses = self.technologies.add.into_iter().enumerate();
        facts.extend(uses.map(|(index, text)| Typed {
            path: format!("technologies.add.{index}"),
            name: TECHNOLOGY,
            text: Some(text),
        }));
        Ok(CompanyChange {
            facts,
            takes_off: self.technologies.take_off,
            ..CompanyChange::default()
        })
    }
}

/// A company as this project knows it. Nothing here says whether another project does.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = KnownCompany)]
pub(crate) struct CompanyView {
    id: Uuid,
    /// Null for one that is known by its site alone.
    #[schema(required = true)]
    name: Option<String>,
    /// Null for one that is known by its name alone.
    #[schema(required = true)]
    site: Option<String>,
    /// As two capital letters.
    #[schema(required = true)]
    country: Option<String>,
    /// How many people work there: a number, or a range such as 11-50 or 1000+.
    #[schema(required = true)]
    size: Option<String>,
    /// What it uses, in the order of the alphabet.
    technologies: Vec<String>,
    /// The company it belongs to, when somebody wrote that down.
    #[schema(required = true)]
    belongs_to: Option<NamedCompanyView>,
    /// In the order of the alphabet.
    tags: Vec<TagView>,
    /// How many people the project knows there.
    people: u64,
    /// When one of its people last wrote, as far as Pinler knows.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    last_heard_at: Option<OffsetDateTime>,
    /// When something was last sent to one of its people.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    last_written_at: Option<OffsetDateTime>,
    /// Since when this project knows it.
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    added_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    changed_at: OffsetDateTime,
    /// Whether it is made up, to show how companies look. No number counts it.
    example: bool,
}

impl From<Listed> for CompanyView {
    fn from(listed: Listed) -> Self {
        let Listed {
            row,
            staff,
            tags,
            technologies,
            owner,
        } = listed;
        Self {
            size: size_of(&row),
            id: row.id,
            name: row.name,
            site: row.site,
            country: row.country,
            technologies,
            belongs_to: owner.as_ref().map(NamedCompanyView::from),
            tags: tags.iter().map(TagView::from).collect(),
            people: staff.people,
            last_heard_at: staff.last_heard_at,
            last_written_at: staff.last_written_at,
            added_at: row.created_at,
            changed_at: row.updated_at,
            example: row.example,
        }
    }
}

/// Where a company comes from.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CompanySource)]
struct CompanySourceView {
    id: Uuid,
    kind: SourceKindView,
    /// Where exactly: the name of a file, a form, a page. Null when nobody said.
    #[schema(required = true)]
    place: Option<String>,
    /// The same as an address to open.
    #[schema(required = true)]
    link: Option<String>,
    /// The site it was read at.
    #[schema(required = true)]
    site: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    at: OffsetDateTime,
}

impl From<source::Model> for CompanySourceView {
    fn from(row: source::Model) -> Self {
        Self {
            id: row.id,
            kind: row.kind.into(),
            place: Some(row.place).filter(|place| !place.is_empty()),
            link: row.link,
            site: row.host,
            at: row.read_at,
        }
    }
}

/// Everything this project knows about a company beside its notes and its people.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CompanyDetail)]
pub(crate) struct DetailView {
    company: CompanyView,
    /// The fields of the company, also the empty ones, and then what other parts noted. Each technology is one of its own.
    facts: Vec<FactView>,
    /// The values that were there before, the latest first. Of each field the last ten are kept.
    earlier: Vec<FactView>,
    /// The oldest first.
    sources: Vec<CompanySourceView>,
    /// The companies that belong to this one, at most 100.
    owns: Vec<NamedCompanyView>,
}

/// A page of the companies of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CompanyPage)]
pub(crate) struct PageView {
    companies: Vec<CompanyView>,
    /// Give this as `after` for the next page. Null on the last one.
    #[schema(required = true)]
    next: Option<String>,
    /// How many companies the whole list has. Counted with the first page, and null on the others. Made-up ones are not
    /// counted.
    #[schema(required = true)]
    count: Option<u64>,
}

/// The company that was added, or that was here already.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AddedCompany)]
pub(crate) struct AddedView {
    #[serde(flatten)]
    detail: DetailView,
    /// Whether this project did not know it before. It says nothing about other projects.
    new_here: bool,
}

/// A company as the project knows it now, read back from its rows.
async fn detail(
    cx: &ModuleContext,
    caller: &Principal,
    opened: &Opened,
    id: CompanyId,
) -> ApiResult<DetailView> {
    let people = opened.people(cx);
    let company = people.one_company(id).await?;
    let known = people.everything_about_company(id.uuid()).await?;
    let sources = people.places_of_companies(&[id.uuid()].into()).await?;
    let owns = people.owned_by(id.uuid()).await?;
    let FactsView { facts, earlier } = all_of(cx, caller, &known).await?;
    Ok(DetailView {
        company: company.into(),
        facts,
        earlier,
        sources: sources.into_iter().map(CompanySourceView::from).collect(),
        owns: owns.iter().map(NamedCompanyView::from).collect(),
    })
}

/// Find companies of a project
///
/// The companies this project knows, a page at a time, with the exact number of the whole list on the first page.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/companies/search",
    operation_id = "findCompanies",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SearchInput,
    responses(
        (status = 200, description = "Successful response.", body = PageView),
        (status = 422, description = "The place after which the page starts is none.")
    )
)]
pub(crate) async fn find_companies(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SearchInput>,
) -> ApiResult<Json<PageView>> {
    let wanted = input.wanted()?;
    let opened = open(&cx, &caller, id).await?;
    let people = opened.people(&cx);
    let found = people.list_companies(&wanted).await?;
    let count = match &wanted.after {
        None => Some(people.count_companies(&wanted.search).await?),
        Some(_) => None,
    };
    Ok(Json(PageView {
        companies: found.companies.into_iter().map(CompanyView::from).collect(),
        next: found.next.map(|next| next.text()),
        count,
    }))
}

/// Where somebody who types a company in knows it from. A page they name counts as read there.
fn source_of(mut source: Source, place: Option<String>) -> Source {
    let place = place.unwrap_or_default();
    place.trim().clone_into(&mut source.place);
    let page = source.hosts().next();
    if page.is_some() {
        source.kind = SourceKind::Page;
        source.host = page;
    }
    source
}

/// Add a company
///
/// Adds a company by its site, its name or both, and notes where it is from. If this project knows it already, only an
/// empty name or site is filled.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/companies",
    operation_id = "addCompany",
    tag = "People",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = NewCompany,
    responses((status = 200, description = "Successful response.", body = AddedView))
)]
pub(crate) async fn add_company(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<NewCompany>,
) -> ApiResult<Json<AddedView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let wanted = FindOrCreateCompany {
        project: opened.project,
        site: input.site,
        name: input.name,
        source: source_of(typed_by(&actor, cx.now()), input.place),
        actor,
    };
    let found = opened.people(&cx).find_or_create_company(&wanted).await?;
    let detail = detail(&cx, &caller, &opened, found.company.id).await?;
    opened.txn.commit().await?;
    let new_here = found.new_here;
    Ok(Json(AddedView { detail, new_here }))
}

/// Get a company
///
/// Everything this project knows about one company, each fact with where and when it was seen. Its people are in the list of
/// people, and its notes in a list of their own.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/companies/{companyId}",
    operation_id = "getCompany",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The company.")
    ),
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn get_company(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, company)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DetailView>> {
    let opened = open(&cx, &caller, id).await?;
    let detail = detail(&cx, &caller, &opened, CompanyId(company)).await?;
    Ok(Json(detail))
}

/// Writes a change and answers the company as it is then.
async fn changed(
    cx: &ModuleContext,
    caller: &Principal,
    (project, company): (Uuid, Uuid),
    change: CompanyChange,
) -> ApiResult<Json<DetailView>> {
    let actor = who(caller)?;
    let opened = open(cx, caller, project).await?;
    let company = CompanyId(company);
    let people = opened.people(cx);
    people.change_company(company, change, &actor).await?;
    let detail = detail(cx, caller, &opened, company).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}

/// Change a company
///
/// Changes the details that are given, and null clears one. Two companies of a project never have the same site.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/companies/{companyId}",
    operation_id = "updateCompany",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The company.")
    ),
    request_body = Changes,
    responses(
        (status = 200, description = "Successful response.", body = DetailView),
        (status = 409, description = "Another company of the project has this site, or this name without a site.")
    )
)]
pub(crate) async fn update_company(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(Uuid, Uuid)>,
    Body(input): Body<Changes>,
) -> ApiResult<Json<DetailView>> {
    changed(&cx, &caller, ids, input.change()).await
}

/// Write what is known about a company
///
/// All of it is written, or nothing. What is written stands from now on, and the value before it stays as an earlier one.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/companies/{companyId}/facts",
    operation_id = "saveCompanyFacts",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The company.")
    ),
    request_body = FactsInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn save_company_facts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(Uuid, Uuid)>,
    Body(input): Body<FactsInput>,
) -> ApiResult<Json<DetailView>> {
    changed(&cx, &caller, ids, input.change()?).await
}

/// Set the tags of a company
///
/// The company has exactly these tags afterwards. A new tag is made for the project, which has at most 500 for its people
/// and companies together.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/companies/{companyId}/tags",
    operation_id = "setCompanyTags",
    tag = "People",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The company.")
    ),
    request_body = TagsInput,
    responses((status = 200, description = "Successful response.", body = DetailView))
)]
pub(crate) async fn set_company_tags(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, company)): Path<(Uuid, Uuid)>,
    Body(input): Body<TagsInput>,
) -> ApiResult<Json<DetailView>> {
    let actor = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let company = CompanyId(company);
    let people = opened.people(&cx);
    people.set_company_tags(company, input.tags, actor).await?;
    let detail = detail(&cx, &caller, &opened, company).await?;
    opened.txn.commit().await?;
    Ok(Json(detail))
}
