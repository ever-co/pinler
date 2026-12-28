// SPDX-License-Identifier: Apache-2.0
//! The sources a project can read, with the account of each and the connection of the project, and the properties the
//! account of one source can read.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_connections_api::{Account, AccountQuery, AccountState, Connections};
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::{ModuleContext, NamedAccount};
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_site_source_api::{ScopeKind, SiteSource, SourceDescription};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::views::{ConnectLinkView, ScopeView, SiteDataConnectionView, kind_name};
use super::{Opened, connect_link, open, source_failed, unreachable};
use crate::reach;
use crate::store::connections::connections_of;

/// The account of a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataAccountView {
    /// `none` while the workspace has no account for it, else `works`, `refused`, `unchecked` or `off`.
    pub(crate) state: String,
    /// What a person recognises it by.
    pub(crate) label: Option<String>,
    /// The sentence of the last refusal, while it is refused.
    pub(crate) refusal: Option<String>,
}

/// An account of a source the workspace saved beside its first one. A connection names it by its id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataMoreAccountView {
    pub(crate) id: String,
    /// What a person recognises it by.
    pub(crate) label: String,
}

/// A source of the workspace's own data, and what this project reads of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataSourceView {
    pub(crate) plugin_id: String,
    pub(crate) title: String,
    pub(crate) summary: String,
    /// Whether the plugin is installed and on for the workspace.
    pub(crate) on: bool,
    /// What it gives: `search`, `visits`, `index`. Empty while it cannot be asked, without an account.
    pub(crate) gives: Vec<String>,
    /// The search engine of its search rows and index answers.
    pub(crate) engine: Option<String>,
    pub(crate) account: SiteDataAccountView,
    /// The accounts the workspace saved beside the first one, in the order they were saved.
    pub(crate) more_accounts: Vec<SiteDataMoreAccountView>,
    /// Where a person connects an account, while none works.
    pub(crate) connect_link: Option<ConnectLinkView>,
    /// What this project reads of it.
    pub(crate) connection: Option<SiteDataConnectionView>,
}

/// The sources of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataSourcesView {
    pub(crate) sources: Vec<SiteDataSourceView>,
}

/// A property the account of a source can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataPropertyView {
    /// Its id at the source, which connecting takes.
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) scope: ScopeView,
    /// Whether it covers the domain of this project, which connecting asks.
    pub(crate) covers_project: bool,
}

/// The properties of a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataPropertiesView {
    pub(crate) properties: Vec<SiteDataPropertyView>,
}

/// What the host says of a plugin that fills `site.source@1`.
struct Installed {
    title: String,
    summary: String,
    on: bool,
    configured: bool,
    more: Vec<SiteDataMoreAccountView>,
}

pub(crate) const fn scope_kind_name(kind: ScopeKind) -> &'static str {
    match kind {
        ScopeKind::Domain => "domain",
        ScopeKind::Prefix => "prefix",
        ScopeKind::Site => "site",
    }
}

/// Every source plugin of the build, with its state in the workspace.
async fn installed(cx: &ModuleContext, opened: &Opened) -> ApiResult<BTreeMap<String, Installed>> {
    let states = cx.plugins::<dyn SiteSource>(&opened.scope).await?;
    let installed = states.into_iter().map(|state| {
        let manifest = &state.manifest;
        let known = Installed {
            title: manifest.title.clone(),
            summary: manifest.summary.clone(),
            on: state.on,
            configured: state.configured,
            more: state.more_accounts.iter().map(more_account).collect(),
        };
        (manifest.id.to_string(), known)
    });
    Ok(installed.collect())
}

fn more_account(account: &NamedAccount) -> SiteDataMoreAccountView {
    SiteDataMoreAccountView {
        id: account.id.to_string(),
        label: account.label.clone(),
    }
}

/// What each source that can be asked now gives. One that does not answer is left out.
async fn described(
    cx: &ModuleContext,
    opened: &Opened,
) -> ApiResult<BTreeMap<String, SourceDescription>> {
    let found = cx.contributions::<dyn SiteSource>(&opened.scope).await?;
    let mut described = BTreeMap::new();
    for one in found.working {
        if let Ok(description) = one.contract.describe(&opened.call, Nothing {}).await {
            described.insert(one.part.to_string(), description);
        }
    }
    Ok(described)
}

/// The accounts of the workspace by plugin, when the module `connections` is there.
async fn accounts(
    cx: &ModuleContext,
    opened: &Opened,
) -> ApiResult<Option<BTreeMap<String, Vec<Account>>>> {
    let Ok(connections) = cx.service::<dyn Connections>(&opened.scope).await else {
        return Ok(None);
    };
    let every = connections
        .accounts(&opened.call, AccountQuery::default())
        .await?;
    let mut by_plugin: BTreeMap<String, Vec<Account>> = BTreeMap::new();
    for account in every {
        let plugin = account.plugin.to_string();
        by_plugin.entry(plugin).or_default().push(account);
    }
    Ok(Some(by_plugin))
}

const fn account_state_name(state: AccountState) -> &'static str {
    match state {
        AccountState::Works => "works",
        AccountState::Refused => "refused",
        AccountState::Unchecked => "unchecked",
        AccountState::Off => "off",
    }
}

const fn rank(state: AccountState) -> u8 {
    match state {
        AccountState::Works => 0,
        AccountState::Unchecked => 1,
        AccountState::Refused => 2,
        AccountState::Off => 3,
    }
}

/// The account a source uses: the best of its accounts where `connections` says, else what the host says.
fn account_of(
    accounts: Option<&BTreeMap<String, Vec<Account>>>,
    plugin: &str,
    has_account: bool,
) -> SiteDataAccountView {
    let none = || SiteDataAccountView {
        state: "none".to_owned(),
        label: None,
        refusal: None,
    };
    let Some(accounts) = accounts else {
        if !has_account {
            return none();
        }
        return SiteDataAccountView {
            state: "unchecked".to_owned(),
            label: None,
            refusal: None,
        };
    };
    let own = accounts.get(plugin).into_iter().flatten();
    let best = own.min_by_key(|account| (rank(account.state), account.connected_at));
    best.map_or_else(none, |account| SiteDataAccountView {
        state: account_state_name(account.state).to_owned(),
        label: Some(account.label.clone()),
        refusal: account.refusal.clone(),
    })
}

/// The sources of a project, by plugin
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/sources",
    operation_id = "listSiteDataSources",
    params(("projectId" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Every source plugin of the build, its account and the project's connection.", body = SiteDataSourcesView))
)]
pub(crate) async fn list_site_data_sources(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
) -> ApiResult<Json<SiteDataSourcesView>> {
    let opened = open(&cx, &caller, project).await?;
    let installed = installed(&cx, &opened).await?;
    let described = described(&cx, &opened).await?;
    let accounts = accounts(&cx, &opened).await?;
    let txn = cx.txn(&opened.scope).await?;
    let connections = connections_of(&txn, opened.id()).await?;
    txn.rollback().await?;
    let mut plugins: BTreeSet<String> = installed.keys().cloned().collect();
    plugins.extend(described.keys().cloned());
    plugins.extend(connections.iter().map(|row| row.plugin_id.clone()));
    let mut sources = Vec::new();
    for plugin in plugins {
        let known = installed.get(&plugin);
        let description = described.get(&plugin);
        let has_account = description.is_some() || known.is_some_and(|known| known.configured);
        let account = account_of(accounts.as_ref(), &plugin, has_account);
        let usable = matches!(account.state.as_str(), "works" | "unchecked");
        let link = if usable {
            None
        } else {
            Some(connect_link(&cx, &opened, &plugin).await?)
        };
        let gives = description.map(|description| description.gives.iter().copied());
        let gives = gives.into_iter().flatten().map(kind_name);
        let connection = connections.iter().find(|row| row.plugin_id == plugin);
        sources.push(SiteDataSourceView {
            title: known.map_or_else(|| plugin.clone(), |known| known.title.clone()),
            summary: known.map_or_else(String::new, |known| known.summary.clone()),
            on: known.map_or(description.is_some(), |known| known.on),
            gives: gives.map(str::to_owned).collect(),
            engine: description.and_then(|description| description.engine.clone()),
            account,
            more_accounts: known.map_or_else(Vec::new, |known| known.more.clone()),
            connect_link: link,
            connection: connection.map(SiteDataConnectionView::from),
            plugin_id: plugin,
        });
    }
    Ok(Json(SiteDataSourcesView { sources }))
}

/// Which account of a source to ask.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataPropertiesQuery {
    /// An account the workspace saved beside its first one, as `listSiteDataSources` lists them. Without it the first
    /// account is asked.
    pub(crate) account_id: Option<Uuid>,
}

/// The properties the account of a source can read
///
/// Each property says whether it covers the domain of the project, which connecting asks. The list names every site of
/// the account, so it is for people who edit.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/sources/{pluginId}/properties",
    operation_id = "listSiteDataProperties",
    params(
        ("projectId" = Uuid, Path, description = "The project."),
        ("pluginId" = String, Path, description = "The source plugin."),
        SiteDataPropertiesQuery
    ),
    responses((status = 200, description = "What the account can read, as the source lists it.", body = SiteDataPropertiesView))
)]
pub(crate) async fn list_site_data_properties(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, plugin)): Path<(Uuid, String)>,
    Query(query): Query<SiteDataPropertiesQuery>,
) -> ApiResult<Json<SiteDataPropertiesView>> {
    let opened = open(&cx, &caller, project).await?;
    let account = query.account_id;
    let source = match reach::source(&cx, &opened.scope, &plugin, account).await {
        Ok(source) => source,
        Err(why) => return Err(unreachable(&cx, &opened, &plugin, why).await),
    };
    let listed = source.properties(&opened.call, Nothing {}).await;
    let listed = listed.map_err(|failed| source_failed(&failed))?;
    let domain = &opened.project.domain;
    let properties = listed.into_iter().map(|property| SiteDataPropertyView {
        covers_project: property.scope.covers_site(domain),
        scope: ScopeView {
            kind: scope_kind_name(property.scope.kind).to_owned(),
            value: property.scope.value,
        },
        id: property.id,
        label: property.label,
    });
    Ok(Json(SiteDataPropertiesView {
        properties: properties.collect(),
    }))
}

pub(crate) fn list_sources_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_site_data_sources"))
        .description("List the sources of a project's own search and visit data: what each gives, whether the workspace has an account for it, where to connect one, and what the project reads of it.")
        .hints(ToolHints::reads())
}
