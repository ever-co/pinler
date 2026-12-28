// SPDX-License-Identifier: Apache-2.0
//! Reading the list "do not write", and asking whether somebody may be written to.

use axum::Json;
use axum::extract::State;
use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Principal, Role};
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_delivery_api::{Addressee, Block, Level};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::WrittenAddress;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_subscribers_api::AudienceId;
use serde::{Deserialize, Serialize};
use time::format_description::well_known::Iso8601;
use time::{Date, Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::names::{LevelName, ReasonName, SourceName};
use super::open;
use super::views::{PageView, actors};
use super::writers::Writers;
use crate::blocks::{After, Audiences, Filter, Place, Search, Somebody, Wanted};

/// How many entries one page has when nobody says.
const USUAL: u32 = 50;
const OWNERS_SEE_ALL: &str = "Only an owner sees the entries of all projects.";
const WRONG_PLACE: &str = "Give the place exactly as the page before gave it.";

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_do_not_write"))
        .description("List whom this project does not write to, the newest first and 50 a page: addresses and companies, each with the reason, how it came to the list and who can take it back. Entries another project of the workspace noted are listed only for addresses this project knows itself, without a day and without a source. An erased person is a line without an address. Give next as after for the page behind it.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn check_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("check_do_not_write"))
        .description("Ask whether this project may write to up to 500 addresses. For each address it says whether newsletters and personal letters are stopped, with every reason. It changes nothing, and a free address is no proof that the person wants mail.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Which entries somebody wants to see.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = DoNotWriteSearch)]
pub(crate) struct SearchInput {
    /// An address, or a part of an address or of a domain. A whole address finds what holds for it, its company
    /// included.
    #[schema(required = false, max_length = 320)]
    search: Option<String>,
    #[schema(required = false)]
    level: Option<LevelName>,
    #[schema(required = false)]
    reason: Option<ReasonName>,
    #[schema(required = false)]
    source: Option<SourceName>,
    /// The first day it was noted, such as 2026-12-01, in UTC.
    #[schema(required = false, format = Date)]
    from: Option<String>,
    /// The last day it was noted.
    #[schema(required = false, format = Date)]
    to: Option<String>,
    /// Those that were taken back, one by one, instead of those that hold.
    #[schema(required = false)]
    lifted: Option<bool>,
    /// The entries of every project of the workspace. Only for an owner.
    #[schema(required = false)]
    all_projects: Option<bool>,
    /// The `next` of the page before, with the same search.
    #[schema(required = false, max_length = 200)]
    after: Option<String>,
    /// How many entries the page has, 50 when left out.
    #[schema(required = false, minimum = 1, maximum = 200)]
    limit: Option<u32>,
}

fn day(text: Option<&str>, path: &str) -> Result<Option<OffsetDateTime>, Problem> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let day = Date::parse(text, &Iso8601::DATE).map_err(|_| {
        let error = FieldProblem {
            path: path.to_owned(),
            message: "must be a day, such as 2026-12-01".to_owned(),
        };
        Problem::invalid("Check the search.", vec![error])
    })?;
    Ok(Some(day.midnight().assume_utc()))
}

impl SearchInput {
    fn filter(&self) -> Result<Filter, Problem> {
        let reason = self.reason.map(|reason| {
            let refused = || {
                let error = FieldProblem {
                    path: "reason".to_owned(),
                    message: "is no reason an entry of the list has".to_owned(),
                };
                Problem::invalid("Check the search.", vec![error])
            };
            reason.on_the_list().ok_or_else(refused)
        });
        let last = day(self.to.as_deref(), "to")?;
        Ok(Filter {
            search: self.search.as_deref().and_then(Search::read),
            level: self.level.map(Into::into),
            reason: reason.transpose()?.map(Into::into),
            source: self.source.map(Into::into),
            since: day(self.from.as_deref(), "from")?,
            before: last.map(|last| last.saturating_add(Duration::DAY)),
        })
    }
}

/// List whom nobody writes to
///
/// The list "do not write" of a project: its own entries, the newest first, and behind them those of the whole workspace for
/// addresses this project knows itself. Of these only the address and the reason are said. The search is in the body of the
/// request, because it is often an address.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/do-not-write/search",
    operation_id = "listDoNotWrite",
    tag = "Delivery",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SearchInput,
    responses(
        (status = 200, description = "Successful response.", body = PageView),
        (status = 403, description = "Only an owner sees the entries of all projects."),
        (status = 422, description = "The place after which the page starts is none, or the search is wrong.")
    )
)]
pub(crate) async fn list_do_not_write(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SearchInput>,
) -> ApiResult<Json<PageView>> {
    let every_project = input.all_projects.unwrap_or_default();
    if every_project && !is_owner(&caller) {
        return Err(Problem::forbidden("forbidden", OWNERS_SEE_ALL).into());
    }
    let filter = input.filter()?;
    let after = input.after.as_deref().map(|text| {
        let wrong = || Problem::new(422, "invalid_cursor", WRONG_PLACE);
        After::read(text).ok_or_else(wrong)
    });
    let after = after.transpose()?;
    let opened = open(&cx, &caller, id).await?;
    let wanted = Wanted {
        project: opened.project,
        every_project,
        lifted: input.lifted.unwrap_or_default(),
        filter,
        after,
        limit: input.limit.unwrap_or(USUAL) as usize,
    };
    let page = opened
        .service
        .page(&opened.call, &opened.list(), &wanted)
        .await?;
    let writers = Writers::of(&cx, &caller, actors(&page)).await?;
    Ok(Json(PageView::of(page, &writers)))
}

/// Whether an owner asks, themselves or through an assistant. A key has no person, so it sees its project alone.
fn is_owner(caller: &Principal) -> bool {
    caller.role() == Some(Role::Owner)
}

/// Addresses somebody would like to write to.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = DoNotWriteQuestion)]
pub(crate) struct QuestionInput {
    #[schema(min_items = 1, max_items = 500, max_length = 320)]
    addresses: Vec<String>,
    /// The audience a newsletter goes to. Whoever left it gets none. A letter goes to no audience, so whoever left any of
    /// them gets none, with or without this.
    #[schema(required = false)]
    audience_id: Option<Uuid>,
}

/// One reason not to write to somebody.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteBecause)]
pub(crate) struct BecauseView {
    reason: ReasonName,
    /// The reason in words.
    sentence: String,
    /// Whether it is about everybody at their domain.
    company: bool,
    level: LevelName,
    #[schema(required = true)]
    audience_id: Option<Uuid>,
    /// Whether this project noted it. Otherwise it holds for the whole workspace, and nothing more is said about it.
    here: bool,
    /// When it happened, if this project noted it and knows the day.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    since: Option<OffsetDateTime>,
    stops: StopsView,
}

/// What a reason stops.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[schema(as = DoNotWriteStops)]
pub(crate) struct StopsView {
    newsletters: bool,
    letters: bool,
}

/// Whether somebody may be written to.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteAnswer)]
pub(crate) struct AnswerView {
    /// The address as it was given.
    address: String,
    /// Whether nothing on the list stops a newsletter to it. It is no proof that the person wants one.
    newsletters: bool,
    /// Whether nothing on the list stops a personal letter to it.
    letters: bool,
    /// Everything that speaks against it, what goes furthest first.
    reasons: Vec<BecauseView>,
}

/// The answers, in the order of the addresses.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteAnswers)]
pub(crate) struct AnswersView {
    answers: Vec<AnswerView>,
}

impl BecauseView {
    fn of(block: &Block, audience: Option<AudienceId>) -> Option<Self> {
        let (level, audience_id) = LevelName::of(block.level);
        // A newsletter minds only that they left the audience it goes to.
        let is_of_another = match block.level {
            Level::Audience(left) => audience != Some(left),
            Level::Workspace | Level::Project => false,
        };
        let blocks = |purpose| block.reason.blocks(purpose);
        Some(Self {
            reason: ReasonName::of(block.reason)?,
            sentence: block.sentence().to_owned(),
            company: block.company,
            level,
            audience_id,
            here: block.here,
            since: block.since,
            stops: StopsView {
                newsletters: blocks(PurposeKind::Marketing) && !is_of_another,
                letters: blocks(PurposeKind::Outreach),
            },
        })
    }
}

/// Ask whether somebody may be written to
///
/// Says for each address whether the list "do not write" stops newsletters and personal letters to it, and why. What
/// another project of the workspace noted counts too, and is said without a day and without the project. The addresses are
/// in the body of the request, so they stand in no log.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/do-not-write/check",
    operation_id = "checkDoNotWrite",
    tag = "Delivery",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = QuestionInput,
    responses((status = 200, description = "Successful response.", body = AnswersView))
)]
pub(crate) async fn check_do_not_write(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<QuestionInput>,
) -> ApiResult<Json<AnswersView>> {
    let audience = input.audience_id.map(AudienceId);
    let opened = open(&cx, &caller, id).await?;
    let asked = input.addresses.iter();
    let asked = asked.map(|text| Addressee::Address(WrittenAddress::from(text.as_str())));
    let asked: Vec<Addressee> = asked.collect();
    let who = asked.iter().map(Somebody::who).collect();
    let known = opened
        .service
        .look_up(&opened.call, Some(&opened.txn), opened.project, who)
        .await?;
    let place = Place {
        project: opened.project,
        audiences: Audiences::Every,
    };
    let people = asked.into_iter().zip(known).collect();
    let standings = opened.list().standings(place, people).await?;
    let answers = input.addresses.into_iter().zip(standings);
    let answers = answers.map(|(address, standing)| {
        let reasons = standing.blocks.iter();
        let reasons = reasons.filter_map(|block| BecauseView::of(block, audience));
        let reasons: Vec<BecauseView> = reasons.collect();
        AnswerView {
            address,
            newsletters: !reasons.iter().any(|one| one.stops.newsletters),
            letters: !reasons.iter().any(|one| one.stops.letters),
            reasons,
        }
    });
    Ok(Json(AnswersView {
        answers: answers.collect(),
    }))
}

#[cfg(test)]
mod tests {
    use ever_pinler_delivery_api::BlockReason;

    use super::*;

    #[test]
    fn a_reason_that_is_on_no_list_finds_nothing_and_says_so() {
        let refused = |text: &str| {
            let input: SearchInput = serde_json::from_str(text).expect("a search");
            input.filter().err().map(|problem| problem.errors)
        };
        assert_eq!(
            refused(r#"{"reason":"complaint","from":"2026-12-01"}"#),
            None
        );
        for (text, path) in [
            (r#"{"reason":"example"}"#, "reason"),
            (r#"{"from":"yesterday"}"#, "from"),
            (r#"{"to":"2026-13-01"}"#, "to"),
        ] {
            let errors = refused(text).expect("a refusal");
            assert_eq!(errors.first().map(|error| error.path.as_str()), Some(path));
        }
    }

    #[test]
    fn what_stands_on_no_list_has_a_name_too() {
        let example = Block::plain(Level::Project, BlockReason::Example);
        let example = BecauseView::of(&example, None).expect("a reason");
        assert!(example.stops.newsletters && example.stops.letters);
        let elsewhere = AudienceId(Uuid::from_u128(1));
        let left = Block::plain(Level::Audience(elsewhere), BlockReason::NotThisAudience);
        let other = BecauseView::of(&left, None).expect("a reason");
        assert!(!other.stops.newsletters && other.stops.letters);
        let own = BecauseView::of(&left, Some(elsewhere)).expect("a reason");
        assert!(own.stops.newsletters && own.stops.letters);
    }
}
