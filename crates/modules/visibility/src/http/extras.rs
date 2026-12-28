// SPDX-License-Identifier: Apache-2.0
//! The product cards and the sponsored blocks inside the answers: what is shown, by whom, and for which prompts. They
//! stand apart from the pages an answer cites, because someone may have paid for them.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_answer_text::keys::holds_name;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::overview::{Asked, FiguresQuery};
use super::sources::Owners;
use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::extras::{Block, Shown, shown};
use crate::domain::setup::website;
use crate::store::companies::{CompanyRead, companies_of};
use crate::store::extras::blocks;
use crate::store::figures::{Days, Filter};
use crate::store::prompts::prompts_of;
use crate::tables::kinds::{CompanyKind, ExtraKind};

/// The rows of a list, the prompts a row names, and the blocks they are counted from.
const MOST: usize = 50;
const NAMED: usize = 3;
const READ: u64 = 20_000;

/// A prompt whose answers show a block.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtraPromptView {
    pub(crate) id: Uuid,
    pub(crate) text: String,
    pub(crate) answers: usize,
}

/// A product card or a sponsored block, over all answers that show it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtraRowView {
    pub(crate) title: String,
    /// Where its link leads.
    pub(crate) site: Option<String>,
    /// The tracked company the site belongs to. A product card of any other site, such as a shop, belongs to the one its
    /// title names; a sponsored block does not, as an ad may name the company it competes with.
    pub(crate) company: Option<String>,
    /// That company is the brand.
    pub(crate) own: bool,
    /// The price as an answer shows it.
    pub(crate) price: Option<String>,
    pub(crate) answers: usize,
    /// How many prompts have such an answer, and up to three of them.
    pub(crate) all_prompts: usize,
    pub(crate) prompts: Vec<ExtraPromptView>,
}

/// The product cards or the sponsored blocks of a filter.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtraListView {
    /// How many there are; the list holds the 50 most shown ones.
    pub(crate) all: usize,
    pub(crate) rows: Vec<ExtraRowView>,
    /// The period has more than the 20,000 latest ones, from which the rows are counted.
    pub(crate) latest_only: bool,
}

/// What stands inside the answers beside their text and links.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtrasView {
    pub(crate) products: ExtraListView,
    pub(crate) sponsored: ExtraListView,
}

pub(crate) fn extras_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_extras"))
        .description("Read the product cards and the sponsored blocks inside the answers of a project in a period: each with its site, price, the tracked company it belongs to, how many answers show it, and for which prompts. Takes the filters of the overview.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Whose a block is, and the texts of the prompts.
struct Known {
    owners: Owners,
    companies: Vec<CompanyRead>,
    prompts: BTreeMap<Uuid, String>,
}

impl Known {
    async fn read(txn: &TenantTxn, project: Uuid) -> Result<Self, DbErr> {
        let mut companies = companies_of(txn, project, CompanyKind::Brand).await?;
        companies.extend(companies_of(txn, project, CompanyKind::Competitor).await?);
        let prompts = prompts_of(txn, project).await?;
        Ok(Self {
            owners: Owners::read(txn, project).await?,
            companies,
            prompts: prompts.into_iter().map(|one| (one.id, one.text)).collect(),
        })
    }

    /// The company a block belongs to, and whether it is the brand.
    fn owner(&self, row: &Shown, kind: ExtraKind) -> Option<(String, bool)> {
        let of_site = row.site.as_deref().and_then(|site| self.owners.of(site));
        if let Some(owner) = of_site {
            return Some((owner.name.clone(), owner.own));
        }
        if kind == ExtraKind::Sponsored {
            return None;
        }
        let named = |one: &&CompanyRead| {
            let mut names = std::iter::once(&one.company.name).chain(&one.names);
            names.any(|name| holds_name(&row.title, name))
        };
        let found = self.companies.iter().find(named)?;
        let own = found.company.kind == CompanyKind::Brand;
        Some((found.company.name.clone(), own))
    }

    fn view(&self, row: Shown, kind: ExtraKind) -> ExtraRowView {
        let owner = self.owner(&row, kind);
        let prompts = row.prompts.iter().take(NAMED).filter_map(|(id, answers)| {
            Some(ExtraPromptView {
                id: *id,
                text: self.prompts.get(id)?.clone(),
                answers: *answers,
            })
        });
        ExtraRowView {
            own: owner.as_ref().is_some_and(|(_, own)| *own),
            company: owner.map(|(name, _)| name),
            all_prompts: row.prompts.len(),
            prompts: prompts.collect(),
            title: row.title,
            site: row.site,
            price: row.price,
            answers: row.answers,
        }
    }

    async fn list(
        &self,
        txn: &TenantTxn,
        project: Uuid,
        (filter, days): (&Filter, Days),
        kind: ExtraKind,
    ) -> Result<ExtraListView, DbErr> {
        let mut found = blocks(txn, project, filter, days, kind, READ + 1).await?;
        let most = usize::try_from(READ).unwrap_or(usize::MAX);
        let latest_only = found.len() > most;
        found.truncate(most);
        let found = found.into_iter().map(|one| Block {
            answer: one.answer_id,
            prompt: one.prompt_id,
            title: one.title,
            site: one
                .url
                .and_then(|url| website(&url).ok())
                .map(|site| site.host),
            price: one.price,
        });
        let rows = shown(found.collect());
        Ok(ExtraListView {
            all: rows.len(),
            rows: rows
                .into_iter()
                .take(MOST)
                .map(|row| self.view(row, kind))
                .collect(),
            latest_only,
        })
    }
}

/// Read the product cards and the sponsored blocks inside the answers
///
/// Counted from the answers still kept. The same title of the same site is one row.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/extras",
    operation_id = "getVisibilityExtras",
    params(("id" = Uuid, Path, description = "The project."), FiguresQuery),
    responses(
        (status = 200, description = "The product cards and the sponsored blocks.", body = ExtrasView),
        (status = 422, description = "The days or an id do not read.")
    )
)]
pub(crate) async fn get_visibility_extras(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<FiguresQuery>,
) -> ApiResult<Json<ExtrasView>> {
    let Asked { filter, days } = query.read(day_of(cx.now()))?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let known = Known::read(&txn, project).await?;
    let of = (&filter, days);
    Ok(Json(ExtrasView {
        products: known.list(&txn, project, of, ExtraKind::Product).await?,
        sponsored: known.list(&txn, project, of, ExtraKind::Sponsored).await?,
    }))
}
