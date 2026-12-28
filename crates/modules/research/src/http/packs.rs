// SPDX-License-Identifier: Apache-2.0
//! Research packs of a project: which there are, what one would put on the watchlist, and putting it there. Saving a
//! pack asks no supplier anything. A check that is on the watchlist already stays as it is, also when a person changed
//! it, so a pack can be saved again.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Project;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa::openapi::schema::{Object, ObjectBuilder, SchemaType, Type};
use uuid::Uuid;

use super::{Opened, open};
use crate::packs::{self, Category, Check, Pack, Resolved};
use crate::supplier::{Supplier, suppliers};
use crate::tables::watch;
use crate::views::WatchKind;
use crate::watches::{self, NewWatch};

const NOT_FOUND: &str = "Research pack not found.";
const REVISION_CHANGED: &str = "Pack revision changed. Preview again.";
const OTHER_LOCALE: &str = "Pack locale differs from the project.";

/// A pack, and whether it is made for the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PackInfo)]
pub(crate) struct PackInfo {
    #[schema(schema_with = first_version)]
    schema_version: u8,
    id: String,
    #[schema(minimum = 1)]
    revision: u32,
    name: String,
    description: String,
    category: Category,
    /// The country it is made for.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    market: Option<String>,
    /// The language it is made for.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    language: Option<String>,
    /// Whether the market and the language of the project are those of the pack.
    compatible: bool,
}

/// A pack in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PackSummary)]
pub(crate) struct PackSummary {
    #[serde(flatten)]
    pack: PackInfo,
    /// How many checks it has.
    #[schema(minimum = 1)]
    count: usize,
}

/// A pack with each check as the project would save it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = PackPreview)]
pub(crate) struct PackPreview {
    #[serde(flatten)]
    pack: PackInfo,
    /// How many checks this request put on the watchlist.
    created: u64,
    checks: Vec<PackCheck>,
}

/// Whether a check of a pack is on the watchlist: not yet, as the pack has it, or as a person changed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PackCheckState)]
pub(crate) enum PackCheckState {
    New,
    Saved,
    Different,
}

/// A check of a pack for a project.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PackCheck)]
pub(crate) struct PackCheck {
    id: Uuid,
    project_id: Uuid,
    name: String,
    kind: WatchKind,
    provider_id: String,
    provider_name: String,
    capability: String,
    #[schema(schema_with = numbers_and_texts)]
    input: Map<String, Value>,
    /// The name of each value of the input, as the form of the supplier writes it.
    field_labels: BTreeMap<String, String>,
    /// Whether the supplier is switched on and has its account.
    ready: bool,
    state: PackCheckState,
}

/// The values of an input by their names: each a number or a text.
fn numbers_and_texts() -> Object {
    let either = SchemaType::from_iter([Type::Number, Type::String]);
    let either = ObjectBuilder::new().schema_type(either);
    ObjectBuilder::new()
        .schema_type(Type::Object)
        .additional_properties(Some(either))
        .build()
}

fn first_version() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::Integer)
        .enum_values(Some([1]))
        .build()
}

/// The version of a pack somebody saw.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ApplyPackRequest)]
pub(crate) struct ApplyPack {
    #[schema(minimum = 1)]
    revision: i64,
}

/// List available packs and project compatibility
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/packs",
    operation_id = "listResearchPacks",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "List available packs and project compatibility.", body = Vec<PackSummary>))
)]
pub(crate) async fn list_packs(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<PackSummary>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    txn.rollback().await?;
    let suppliers = suppliers(&cx, &TenantScope::of(&caller)).await?;
    let packs = all(&cx)?;
    let offered = packs.iter().filter(|pack| runs(pack, &suppliers));
    let summary = |pack: &Pack| PackSummary {
        pack: info_of(pack, &project),
        count: pack.checks.len(),
    };
    Ok(Json(offered.map(summary).collect()))
}

/// Preview resolved input, connection status and existing checks
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/packs/{packId}",
    operation_id = "previewResearchPack",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("packId" = String, Path, description = "The pack.", pattern = "^[a-z][a-z0-9-]{0,63}$")
    ),
    responses((status = 200, description = "Preview resolved input, connection status and existing checks.", body = PackPreview))
)]
pub(crate) async fn preview_pack(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pack)): Path<(Uuid, String)>,
) -> ApiResult<Json<PackPreview>> {
    let found = find(&cx, &caller, id, &pack).await?;
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let preview = found.preview(&txn, 0).await?;
    txn.rollback().await?;
    Ok(Json(preview))
}

/// Save missing watch checks without running a measurement
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/packs/{packId}/apply",
    operation_id = "applyResearchPack",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("packId" = String, Path, description = "The pack.", pattern = "^[a-z][a-z0-9-]{0,63}$")
    ),
    request_body = ApplyPack,
    responses((status = 200, description = "Save missing watch checks without running a measurement.", body = PackPreview))
)]
pub(crate) async fn apply_pack(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pack)): Path<(Uuid, String)>,
    Body(seen): Body<ApplyPack>,
) -> ApiResult<Json<PackPreview>> {
    let found = find(&cx, &caller, id, &pack).await?;
    let pack = found.pack();
    if !pack.fits(&found.project) {
        return Err(Problem::conflict("pack_locale_differs", OTHER_LOCALE).into());
    }
    if seen.revision != i64::from(pack.revision) {
        return Err(Problem::conflict("pack_revision_changed", REVISION_CHANGED).into());
    }
    let scope = TenantScope::of(&caller);
    let txn = cx.txn(&scope).await?;
    let checks = pack.checks.iter().map(|check| {
        let Resolved { id, name, input } = check.resolve(pack, &found.project);
        NewWatch {
            id,
            project: found.project.id.0,
            name,
            kind: check.kind.stored().to_owned(),
            provider: check.provider.clone(),
            capability: check.capability.clone(),
            input,
            source: None,
            at: cx.now(),
        }
    });
    let created = watches::keep_missing(&txn, scope.workspace().0, checks.collect()).await?;
    let preview = found.preview(&txn, created).await?;
    txn.commit().await?;
    Ok(Json(preview))
}

/// Every pack of the installation, or the refusal while a file of the operator cannot be read.
fn all(cx: &ModuleContext) -> Result<Arc<Vec<Pack>>, Problem> {
    packs::all(cx.env()).map_err(|why| {
        let sentence = format!("The research packs cannot be read. {why}");
        Problem::unavailable("packs_unreadable", sentence)
    })
}

/// Whether this installation has the operation of each check. What keeps a pack of the operator away is in the log.
fn runs(pack: &Pack, suppliers: &[Supplier]) -> bool {
    let offer = |provider: &str, capability: &str| {
        let supplier = suppliers.iter().find(|one| one.is(provider));
        supplier.and_then(|supplier| supplier.offer(capability))
    };
    let problem = pack.problem(offer);
    if let (Some(file), Some(why)) = (&pack.file, &problem) {
        tracing::warn!(%file, %why, "a research pack is not offered");
    }
    problem.is_none()
}

/// A pack of the installation for a project of the caller.
struct Found {
    packs: Arc<Vec<Pack>>,
    place: usize,
    project: Project,
    suppliers: Vec<Supplier>,
}

async fn find(cx: &ModuleContext, caller: &Principal, id: Uuid, pack: &str) -> ApiResult<Found> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    txn.rollback().await?;
    let suppliers = suppliers(cx, &TenantScope::of(caller)).await?;
    let packs = all(cx)?;
    let is_asked = |one: &Pack| one.id == pack && runs(one, &suppliers);
    let place = packs.iter().position(is_asked);
    let place = place.ok_or_else(|| Problem::not_found(NOT_FOUND))?;
    Ok(Found {
        packs,
        place,
        project,
        suppliers,
    })
}

impl Found {
    fn pack(&self) -> &Pack {
        &self.packs[self.place]
    }

    async fn preview(&self, txn: &TenantTxn, created: u64) -> ApiResult<PackPreview> {
        let pack = self.pack();
        let resolved = pack.checks.iter();
        let resolved: Vec<_> = resolved
            .map(|check| (check, check.resolve(pack, &self.project)))
            .collect();
        let ids = resolved.iter().map(|(_, check)| check.id).collect();
        let saved = watches::among(txn, self.project.id.0, ids).await?;
        let mut checks = Vec::new();
        for (check, resolved) in resolved {
            let kept = saved.iter().find(|row| row.id == resolved.id);
            checks.push(self.check(check, resolved, kept));
        }
        Ok(PackPreview {
            pack: info_of(pack, &self.project),
            created,
            checks,
        })
    }

    fn check(&self, check: &Check, resolved: Resolved, kept: Option<&watch::Model>) -> PackCheck {
        let supplier = self.suppliers.iter().find(|one| one.is(&check.provider));
        let fields = supplier.and_then(|supplier| supplier.offer(&check.capability));
        let fields = fields.map_or(&[][..], |offer| &offer.fields.fields);
        let labels = fields
            .iter()
            .filter(|field| resolved.input.contains_key(&field.name));
        PackCheck {
            state: kept.map_or(PackCheckState::New, |row| state_of(row, check, &resolved)),
            id: resolved.id,
            project_id: self.project.id.0,
            name: resolved.name,
            kind: check.kind,
            provider_id: check.provider.clone(),
            provider_name: supplier.map_or_default(|one| one.0.manifest.title.clone()),
            capability: check.capability.clone(),
            field_labels: labels
                .map(|field| (field.name.clone(), field.label.clone()))
                .collect(),
            input: resolved.input,
            ready: supplier.is_some_and(|one| one.0.on && one.0.configured),
        }
    }
}

fn state_of(row: &watch::Model, check: &Check, resolved: &Resolved) -> PackCheckState {
    let is_same = row.name == resolved.name
        && row.kind == check.kind.stored()
        && row.provider_id == check.provider
        && row.capability == check.capability
        && row.input.as_object() == Some(&resolved.input);
    if is_same {
        PackCheckState::Saved
    } else {
        PackCheckState::Different
    }
}

fn info_of(pack: &Pack, project: &Project) -> PackInfo {
    PackInfo {
        schema_version: 1,
        id: pack.id.clone(),
        revision: pack.revision,
        name: pack.name.clone(),
        description: pack.description.clone(),
        category: pack.category,
        market: pack.market.clone(),
        language: pack.language.clone(),
        compatible: pack.fits(project),
    }
}
