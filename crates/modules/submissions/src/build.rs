// SPDX-License-Identifier: Apache-2.0
//! Prepares an entry against the destination as it is now. Every read is a GET: preparing never changes anything on
//! GitHub, in the registry or on a destination's site.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, CallError};
use ever_pinler_core::name::PartId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destination_api::{
    EarlierPull, Method, Playbook, Prepared, Target, TargetAsked, TargetRead,
};
use ever_pinler_destinations::listing::{ListingPage, PageState, product_addresses, unqueried};
use ever_pinler_destinations::render::{search_address, search_match};
use ever_pinler_destinations::{EntryProfile, FactSource, PrepareInput, prepare_submission};
use ever_pinler_http::ApiError;
use ever_pinler_module_api::{ModuleContext, WorkspaceOutbound};
use ever_pinler_source_control_api::{SourceClient, SourceControl};
use ever_pinler_submissions_api::ProductProfile;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::read::pages;
use crate::ways::way_in;

/// The source-control host the destinations of the catalog live on, when no installed plugin says otherwise.
const SOURCE_HOST: &str = "github";

/// What the person chose for an entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Draft {
    /// The section of the list.
    pub(crate) section: Option<String>,
    /// The line, description or summary the person wrote instead of the generated one.
    pub(crate) entry: Option<String>,
    /// The description the person wrote for the destination's form instead of the profile's.
    pub(crate) description: Option<String>,
}

/// How the destination's own search answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SearchState {
    /// The results show the product.
    Seen,
    /// They do not.
    NotSeen,
    /// The page could not be read.
    Unreadable,
}

/// The destination's own search, as it was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SearchCheck {
    pub(crate) url: String,
    pub(crate) state: SearchState,
}

/// An entry prepared against the destination as it is now, with what preparing read.
#[derive(Debug, Clone)]
pub(crate) struct Built {
    pub(crate) prepared: Prepared,
    /// Earlier pull requests of the list that name the product, or nothing when the host could not say.
    pub(crate) earlier: Option<Vec<EarlierPull>>,
    pub(crate) search: Option<SearchCheck>,
    /// The other lists the list's file links to.
    pub(crate) linked_lists: Vec<String>,
    /// The list file as it was read, for a list that takes its entries in one file. A send writes over this text only.
    pub(crate) list: Option<String>,
}

impl Built {
    /// What preparing read on the destination, as the event keeps it. The search stays out of the content hash, so a
    /// failed read keeps an approval.
    pub(crate) fn detail(&self) -> Map<String, Value> {
        let mut detail = Map::new();
        detail.insert("contentHash".to_owned(), json!(self.prepared.hash));
        detail.insert("problems".to_owned(), json!(self.prepared.problems.len()));
        detail.insert("earlierPullRequests".to_owned(), json!(self.earlier));
        if let Some(search) = &self.search {
            detail.insert("search".to_owned(), json!(search));
        }
        detail
    }
}

/// A read of a host that failed, with the sentence the host gives a person, as the old reader answered it.
pub(crate) fn host_failed(error: CallError) -> ApiError {
    let log = format!("{}: {}", error.code, error.log);
    let Some(sentence) = error.person else {
        return ApiError::internal(log);
    };
    let problem = match &*error.code {
        "registry_unreachable" => Problem::new(502, "registry_unreachable", sentence),
        "registry_failed" => Problem::new(502, "registry_failed", sentence),
        "source_missing" => Problem::new(502, "source_missing", sentence),
        // A method that was stopped does the same at the next try, so a person has to look.
        "asked_twice" | "too_many_questions" | "not_named" | "not_approved" => {
            Problem::conflict("method_stopped", sentence)
        }
        _ => Problem::new(502, "source_failed", sentence),
    };
    ApiError::from(problem).log(log)
}

/// What a person reads when nothing can read GitHub.
pub(crate) fn no_source() -> ApiError {
    Problem::new(
        502,
        "source_missing",
        "GitHub could not be reached. Try again later.",
    )
    .into()
}

/// The source-control plugin that is on for the workspace: the one that reads lists and holds its GitHub account.
pub(crate) async fn source_part(cx: &ModuleContext, scope: &TenantScope) -> PartId {
    let states = cx.plugins::<dyn SourceControl>(scope).await;
    let on = states
        .unwrap_or_default()
        .into_iter()
        .find(|state| state.on);
    on.map_or_else(
        || PartId::from_static(SOURCE_HOST),
        |state| state.manifest.id.clone(),
    )
}

/// The reads of one preparation, in the workspace that asks.
pub(crate) struct Readers<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) scope: TenantScope,
    pub(crate) call: Call,
    pub(crate) outbound: WorkspaceOutbound,
}

impl<'a> Readers<'a> {
    pub(crate) fn new(cx: &'a ModuleContext, scope: TenantScope, call: Call) -> Self {
        let outbound = cx.outbound_for(&scope);
        Self {
            cx,
            scope,
            call,
            outbound,
        }
    }

    /// The source-control host that is on for the workspace, read with the operator's read token.
    pub(crate) async fn source(&self) -> Result<SourceClient, ApiError> {
        let part = source_part(self.cx, &self.scope).await;
        let source: Arc<dyn SourceControl> = self
            .cx
            .connected::<dyn SourceControl>(&self.scope, &part)
            .await
            .map_err(|_| no_source())?;
        Ok(SourceClient::new(source))
    }

    /// Looks for the product's website, repository or result link in the destination's own search, never for its
    /// name: a results page repeats the query whether or not it found anything.
    async fn search_check(
        &self,
        playbook: &Playbook,
        profile: &EntryProfile,
    ) -> Option<SearchCheck> {
        let search = playbook.search.as_ref()?;
        let url = search_address(&search.url, profile).ok()?;
        let mut shown = product_addresses(
            profile.website_url.as_deref(),
            profile.repository_url.as_deref(),
        );
        let result = search
            .r#match
            .as_deref()
            .and_then(|template| search_match(template, profile));
        shown.extend(result);
        let terms = unqueried(&shown, &url);
        if terms.is_empty() {
            return None;
        }
        let page = pages::page(&self.outbound, &url, &playbook.url, &terms, &[]).await;
        Some(SearchCheck {
            state: search_state(&page),
            url,
        })
    }

    /// Prepares the entry from the profile against the destination as it is now. Once the entry is approved, a listing
    /// in the registry under the product's name is the person's own publish, to be recorded, never a duplicate.
    pub(crate) async fn build(
        &self,
        playbook: &Playbook,
        profile: &ProductProfile,
        draft: &Draft,
        approved: bool,
    ) -> Result<Built, ApiError> {
        let words = entry_profile(profile);
        let target = self.target(playbook, draft, &words, approved).await?;
        let search = self.search_check(playbook, &words).await;
        let listed_in_search = search
            .as_ref()
            .is_some_and(|search| search.state == SearchState::Seen);
        let facts = FactSource {
            repository: profile.facts.clone(),
            open_source: Some(profile.open_source),
        };
        let input = PrepareInput {
            playbook,
            profile: &words,
            kind: profile.kind,
            facts: &facts,
            section: draft.section.as_deref(),
            file: target.file.as_ref(),
            path_exists: target.exists,
            listed_in_search,
            entry: draft.entry.as_deref(),
            description: draft.description.as_deref(),
            now: self.cx.now(),
        };
        let prepared = prepare_submission(&input).map_err(ApiError::internal)?;
        let one_file = matches!(playbook.target, Some(Target::MarkdownList { .. }));
        let list = target.file.filter(|_| one_file).map(|file| file.content);
        Ok(Built {
            prepared,
            earlier: target.earlier,
            search,
            linked_lists: target.linked_lists,
            list,
        })
    }

    /// What is at the destination now, as its way in reads it. A playbook that names a list or the registry beside its
    /// own way in has those read as well.
    async fn target(
        &self,
        playbook: &Playbook,
        draft: &Draft,
        words: &EntryProfile,
        approved: bool,
    ) -> Result<TargetRead, ApiError> {
        let asked = TargetAsked {
            playbook: playbook.clone(),
            product: words.clone(),
            section: draft.section.clone(),
            approved,
            heard: Vec::new(),
        };
        let mut target = TargetRead::default();
        for method in read_by(playbook) {
            let Some(way) = way_in(self.cx, &self.scope, method).await else {
                continue;
            };
            let read = way.read_target(self, &asked).await.map_err(host_failed)?;
            target.file = target.file.or(read.file);
            target.exists |= read.exists;
            target.linked_lists.extend(read.linked_lists);
            target.earlier = target.earlier.or(read.earlier);
        }
        Ok(target)
    }
}

/// The ways in that are read before an entry is placed.
fn read_by(playbook: &Playbook) -> Vec<Method> {
    let mut methods = vec![playbook.method];
    let is_on_github = matches!(
        playbook.method,
        Method::GithubPullRequest | Method::GithubIssue
    );
    if playbook.target.is_some() && !is_on_github {
        methods.push(Method::GithubPullRequest);
    }
    if playbook.registry.is_some() && playbook.method != Method::RegistryApi {
        methods.push(Method::RegistryApi);
    }
    methods
}

/// The words of the profile an entry is made of.
pub(crate) fn entry_profile(profile: &ProductProfile) -> EntryProfile {
    EntryProfile {
        name: profile.name.clone(),
        summary: profile.summary.clone(),
        description: profile.description.clone(),
        website_url: profile.website_url.clone(),
        repository_url: profile.repository_url.clone(),
        license: profile.license.clone(),
    }
}

fn search_state(page: &ListingPage) -> SearchState {
    if page.state != PageState::Found {
        return SearchState::Unreadable;
    }
    if page.mentions {
        return SearchState::Seen;
    }
    SearchState::NotSeen
}
