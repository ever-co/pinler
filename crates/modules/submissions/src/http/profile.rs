// SPDX-License-Identifier: Apache-2.0
//! The product profile of a project, which every entry is prepared from.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destinations::github_repository;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_source_control_api::Repository;
use ever_pinler_submissions_api::{Pricing, ProductKind, no_profile};
use url::Url;
use uuid::Uuid;

use super::{Opened, open};
use crate::build::{Readers, host_failed};
use crate::discovery::first_look;
use crate::profiles::{Content, find, keep_facts, kept_repository, save};
use crate::views::{ProfileInput, ProfileView};

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_product_profile"))
        .description("Read the product profile that every submission is prepared from, with the GitHub facts last read for it.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_product_profile"))
        .description("Create or replace the product profile. Write the summary the way a list entry describes the product, in one sentence. Any change raises the revision.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .trim(&["name", "summary", "description", "license"])
        .differs("websiteUrl", "The API takes any length of address, as the old one did; the tool no longer cuts it shorter.")
        .differs("repositoryUrl", "The same pattern, written without escaped slashes.")
}

pub(crate) fn facts_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("refresh_repository_facts"))
        .description("Read public facts about the profile repository on GitHub: stars, age, licence and releases.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// Read the product profile that submissions are built from
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/profile",
    operation_id = "getProductProfile",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ProfileView))
)]
pub(crate) async fn get_product_profile(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProfileView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = find(&txn, project).await?;
    txn.rollback().await?;
    let profile = found.ok_or_else(no_profile)?;
    Ok(Json(profile.into()))
}

/// Create or replace the product profile
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/profile",
    operation_id = "saveProductProfile",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ProfileInput,
    responses((status = 200, description = "Successful response.", body = ProfileView))
)]
pub(crate) async fn save_product_profile(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ProfileInput>,
) -> ApiResult<Json<ProfileView>> {
    let content = content(input)?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let saved = save(&txn, project, content, cx.now()).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    cx.jobs().add(&txn, first_look(project.uuid())).await?;
    txn.commit().await?;
    Ok(Json(saved.into()))
}

/// Read public facts about the product's GitHub repository
///
/// Stars, age, licence and releases, used to check the floors that destinations publish.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/profile/facts",
    operation_id = "refreshRepositoryFacts",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ProfileView))
)]
pub(crate) async fn refresh_repository_facts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProfileView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = find(&txn, project).await?;
    txn.rollback().await?;
    let profile = found.ok_or_else(no_profile)?;
    let written = profile.repository_url.unwrap_or_default();
    let repository = github_repository(Some(&written)).ok_or_else(no_repository)?;
    // GitHub is read outside a transaction; the facts are kept only if the profile still names the repository.
    let readers = Readers::new(&cx, TenantScope::of(&caller), cx.call(&caller.workspace));
    let source = readers.source().await?;
    let asked = Repository {
        repository: format!("{}/{}", repository.owner, repository.repo),
    };
    let read = source.source().facts(&readers.call, asked).await;
    let facts = read.map_err(host_failed)?;
    let facts = facts.ok_or_else(|| not_on_github(&written))?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let saved = keep_facts(&txn, project, &written, facts, cx.now()).await?;
    let saved = saved.ok_or_else(repository_changed)?;
    txn.commit().await?;
    Ok(Json(saved.into()))
}

fn no_repository() -> Problem {
    Problem::conflict(
        "no_repository",
        "Add a GitHub repository to the profile before reading its facts.",
    )
}

fn not_on_github(repository: &str) -> Problem {
    Problem::not_found(format!("GitHub has no public repository at {repository}."))
}

fn repository_changed() -> Problem {
    Problem::conflict(
        "repository_changed",
        "The repository changed while its facts were read. Read them again.",
    )
}

fn changed_meanwhile() -> Problem {
    Problem::conflict(
        "profile_changed",
        "The profile changed while it was saved. Save it again.",
    )
}

/// The values as the profile keeps them. The schema checked the rest.
fn content(input: ProfileInput) -> Result<Content, Problem> {
    if let Some(website) = input.website_url.as_deref() {
        check_website(website)?;
    }
    if let Some(repository) = input.repository_url.as_deref() {
        check_repository(repository)?;
    }
    let kind = ProductKind::parse(&input.kind);
    let pricing = Pricing::parse(&input.pricing);
    let refused =
        || Problem::bad_request("The product profile names a kind or a price that does not exist.");
    Ok(Content {
        name: input.name,
        kind: kind.ok_or_else(refused)?,
        summary: input.summary,
        description: input.description,
        website_url: input.website_url,
        repository_url: input.repository_url.as_deref().map(kept_repository),
        license: input.license,
        pricing: pricing.ok_or_else(refused)?,
        open_source: input.open_source,
        categories: input.categories.unwrap_or_default(),
    })
}

/// An `https` address with a host, of at most 2048 characters, as the old check took it.
fn check_website(written: &str) -> Result<(), Problem> {
    let read = Url::parse(written).ok();
    let secure = read.filter(|url| url.scheme() == "https" && url.host_str().is_some());
    let fits = written.chars().count() <= 2048;
    if secure.is_some() && fits && written.starts_with("https://") {
        return Ok(());
    }
    Err(crate::refusals::website())
}

/// The name of a repository is never `.` or `..`, which the pattern of the schema cannot say.
fn check_repository(written: &str) -> Result<(), Problem> {
    let name = written
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    if name == "." || name == ".." {
        let field = ever_pinler_core::problem::FieldProblem {
            path: "repositoryUrl".to_owned(),
            message: crate::refusals::REPOSITORY.to_owned(),
        };
        return Err(Problem::invalid(crate::refusals::REPOSITORY, vec![field]));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_website_is_an_https_address() {
        assert!(check_website("https://example.com").is_ok());
        assert!(check_website("http://example.com").is_err());
        assert!(check_website("example.com").is_err());
        let long = format!("https://example.com/{}", "a".repeat(2048));
        assert!(check_website(&long).is_err());
    }

    #[test]
    fn a_repository_has_a_real_name() {
        assert!(check_repository("https://github.com/example-org/pg-bridge/").is_ok());
        assert!(check_repository("https://github.com/example-org/..").is_err());
        assert!(check_repository("https://github.com/example-org/./").is_err());
    }
}
