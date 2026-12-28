// SPDX-License-Identifier: Apache-2.0
//! The webhooks of a project, what each of them heard, and sending an event again.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_vault::VaultError;
use ever_pinler_webhook_delivery_api::WebhookSecret;
use url::Url;
use uuid::Uuid;

use super::{Opened, PAGES, open};
use crate::deliveries::{Listed, find as find_delivery, list, send_again};
use crate::headlines::Page;
use crate::tables::kinds::SendState;
use crate::tables::webhook;
use crate::views::{DeliveryView, NewWebhookView, WebhookInput, WebhookUpdate, WebhookView};
use crate::webhooks::{MOST, NewWebhook, add, all, checked_url, find, remove, seal, switch};
use crate::{PRIVATE_HOSTS, WEBHOOK_ADDED, WEBHOOK_REMOVED};

/// What a visitor needs an account for.
pub(super) const NEEDS_ACCOUNT: &str = "send articles to a webhook";

fn tool(name: &'static str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).rename(Member::path("id"), "projectId")
}

/// A change of a webhook, with the address the person knows it by.
fn change_of_webhook(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_content_webhooks"))
        .shows("Webhook", "[id=input.webhookId].url")
        .shows("On until now", "[id=input.webhookId].enabled")
}

fn changes() -> ToolHints {
    ToolHints::writes().destructive(false).open_world(false)
}

pub(super) fn list_tool() -> ToolNote {
    tool("list_content_webhooks")
        .description("List the webhooks that hear when an article is published or taken down, and whether each is on.")
        .hints(ToolHints::reads())
}

pub(super) fn create_tool() -> ToolNote {
    tool("create_content_webhook")
        .undone_by(
            Undo::by(ToolName::from_static("remove_content_webhook")).answer("webhookId", "id"),
        )
        .description("Add an HTTPS address that receives article.published and article.unpublished events. The answer holds the signing secret once: hand it to the person or store it on their site right away. Each request carries Pinler-Signature t=<seconds>,v1=<hex>, the HMAC-SHA256 of the timestamp, a dot and the body.")
        .hints(changes().idempotent(false))
        .differs("url", "The operation reads the address and refuses a wrong one with the old sentence, so its schema names no format.")
}

pub(super) fn update_tool() -> ToolNote {
    tool("update_content_webhook")
        .changes(change_of_webhook("Turns this webhook on or off."))
        .description("Turn a webhook on or off. While it is off, events are not sent to it.")
        .hints(changes().idempotent(true))
}

pub(super) fn remove_tool() -> ToolNote {
    tool("remove_content_webhook")
        .changes(change_of_webhook("Removes this webhook. Events waiting for it are dropped."))
        .description("Remove a webhook. Events still waiting for it are dropped, and its past deliveries stay readable. Ask the person first.")
        .hints(changes().destructive(true).idempotent(true))
}

pub(super) fn deliveries_tool() -> ToolNote {
    tool("list_content_deliveries")
        .description("List the events sent to a webhook, newest first, with the status the site answered and why an attempt failed.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(super) fn retry_tool() -> ToolNote {
    tool("retry_content_delivery")
        .description("Send an event to its webhook again, with a fresh set of attempts. The site sees the same delivery id.")
        .hints(changes().idempotent(false).open_world(true))
        .body(ToolBody::EmptyObject)
}

fn no_webhook() -> Problem {
    Problem::not_found("Webhook was not found.")
}

fn changed_meanwhile() -> Problem {
    Problem::conflict(
        "delivery_changed",
        "The delivery changed meanwhile. Read it again.",
    )
}

/// The answer when a secret cannot be sealed, in the words the host gives for an account.
fn no_sealing_key(error: VaultError) -> ApiError {
    let sentence = "The webhook cannot be saved, because this installation has no key to seal its secret with. Whoever runs it can set PINLER_CREDENTIALS_SECRET.";
    ApiError::from(Problem::unavailable("no_sealing_key", sentence)).log(error)
}

/// List the webhooks
///
/// The oldest first. The secret of a webhook is not shown again.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/webhooks",
    operation_id = "listContentWebhooks",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = Vec<WebhookView>))
)]
pub(super) async fn list_content_webhooks(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<WebhookView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let rows = all(&txn, project.id).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(WebhookView::from).collect()))
}

/// Add a webhook
///
/// It hears about every article that is published or taken down from then on. The answer holds the secret it signs with,
/// this once. A project has at most ten.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/webhooks",
    operation_id = "createContentWebhook",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = WebhookInput,
    responses((status = 201, description = "The webhook with its signing secret.", body = NewWebhookView))
)]
pub(super) async fn create_content_webhook(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<WebhookInput>,
) -> ApiResult<(StatusCode, Json<NewWebhookView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let private_hosts = cx.env().get(PRIVATE_HOSTS) == Some("true");
    let url = checked_url(&input.url, private_hosts).map_err(Problem::bad_request)?;
    let mut key = [0_u8; 32];
    getrandom::fill(&mut key).map_err(ApiError::internal)?;
    let secret = WebhookSecret::from_key(&key);
    let id = cx.ids().next();
    let sealed = seal(cx.vault(), caller.workspace.id, id, &secret);
    let new = NewWebhook {
        id,
        url: url.into(),
        sealed_secret: sealed.map_err(no_sealing_key)?,
    };
    let host = host_of(&new.url);
    let Some(row) = add(&txn, project.id, new, cx.now()).await? else {
        let sentence = format!("A project keeps at most {MOST} webhooks. Remove one first.");
        return Err(Problem::conflict("too_many_webhooks", sentence).into());
    };
    let entry = AuditEntry::by_caller(WEBHOOK_ADDED, &caller, Door::Api)
        .about(row.id)
        .detail("host", host);
    cx.audit().write(&txn, entry).await?;
    txn.commit().await?;
    let view = NewWebhookView {
        webhook: row.into(),
        secret: secret.reveal().to_owned(),
    };
    Ok((StatusCode::CREATED, Json(view)))
}

/// The host of an address. The path may hold a key of the site, so nothing else is written down.
fn host_of(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    url.host_str().map(str::to_owned)
}

/// The webhook of an operation, with a transaction of its workspace.
async fn found(opened: &Opened, webhook: Uuid) -> ApiResult<webhook::Model> {
    let row = find(&opened.txn, opened.project.id, webhook).await?;
    Ok(row.ok_or_else(no_webhook)?)
}

/// Turn a webhook on or off
///
/// While it is off, nothing is queued for it, and what waits for it fails.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/content/webhooks/{webhookId}",
    operation_id = "updateContentWebhook",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("webhookId" = Uuid, Path, description = "The webhook."),
    ),
    request_body = WebhookUpdate,
    responses((status = 200, description = "Successful response.", body = WebhookView))
)]
pub(super) async fn update_content_webhook(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, webhook)): Path<(Uuid, Uuid)>,
    Body(input): Body<WebhookUpdate>,
) -> ApiResult<Json<WebhookView>> {
    let opened = open(&cx, &caller, id).await?;
    let row = found(&opened, webhook).await?;
    let saved = switch(&opened.txn, &row, input.enabled, cx.now()).await?;
    let saved = saved.ok_or_else(no_webhook)?;
    opened.txn.commit().await?;
    Ok(Json(saved.into()))
}

/// Remove a webhook
///
/// Events that still wait for it are dropped. Its secret is erased.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/content/webhooks/{webhookId}",
    operation_id = "removeContentWebhook",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("webhookId" = Uuid, Path, description = "The webhook."),
    ),
    responses((status = 200, description = "Successful response.", body = WebhookView))
)]
pub(super) async fn remove_content_webhook(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, webhook)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<WebhookView>> {
    let opened = open(&cx, &caller, id).await?;
    let row = found(&opened, webhook).await?;
    let removed = remove(&opened.txn, row, cx.now()).await?;
    let removed = removed.ok_or_else(no_webhook)?;
    let entry = AuditEntry::by_caller(WEBHOOK_REMOVED, &caller, Door::Api)
        .about(removed.id)
        .detail("host", host_of(&removed.url));
    cx.audit().write(&opened.txn, entry).await?;
    opened.txn.commit().await?;
    Ok(Json(removed.into()))
}

/// List what a webhook heard
///
/// The newest first, each with what the site answered.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/webhooks/{webhookId}/deliveries",
    operation_id = "listContentDeliveries",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("webhookId" = Uuid, Path, description = "The webhook."),
        Paging,
    ),
    responses((status = 200, description = "Successful response.", body = Vec<DeliveryView>))
)]
pub(super) async fn list_content_deliveries(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, webhook)): Path<(Uuid, Uuid)>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<DeliveryView>>> {
    let opened = open(&cx, &caller, id).await?;
    let row = found(&opened, webhook).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let rows = list(&opened.txn, row.id, page).await?;
    opened.txn.rollback().await?;
    Ok(Json(rows.into_iter().map(DeliveryView::from).collect()))
}

/// Send an event again
///
/// With a fresh set of tries, also when it arrived before. The site sees the same delivery id.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/deliveries/{deliveryId}/retry",
    operation_id = "retryContentDelivery",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("deliveryId" = Uuid, Path, description = "The delivery."),
    ),
    responses((status = 200, description = "Successful response.", body = DeliveryView))
)]
pub(super) async fn retry_content_delivery(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, delivery)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DeliveryView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = find_delivery(&txn, project.id, delivery).await?;
    let (Listed { delivery, title }, webhook) =
        found.ok_or_else(|| Problem::not_found("Delivery was not found."))?;
    if delivery.state == SendState::Sending {
        let sentence = "Pinler is sending this event right now. Read it again in a moment.";
        return Err(Problem::conflict("delivery_being_sent", sentence).into());
    }
    if !webhook.enabled {
        let sentence = "Turn the webhook on before sending this event again.";
        return Err(Problem::conflict("webhook_off", sentence).into());
    }
    let queued = send_again(&cx, &txn, &delivery).await?;
    let delivery = queued.ok_or_else(changed_meanwhile)?;
    txn.commit().await?;
    Ok(Json(Listed { delivery, title }.into()))
}
