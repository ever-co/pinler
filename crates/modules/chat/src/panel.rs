// SPDX-License-Identifier: Apache-2.0
//! Where a person keeps the chat on the screen, kept with the account so it follows them to another browser. The
//! browser keeps the same choice in cookies, so the first frame the server draws has the chat where it was.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_module_api::ModuleContext;

use crate::operations::owner_of;
use crate::store;
use crate::views::ChatPanelView;

/// Why these operations are no tools.
pub(crate) const NO_SCREEN: &str =
    "Where a person keeps the chat on their screen: an agent has no screen.";

/// Where you keep the chat
#[utoipa::path(
    get,
    path = "/v1/chat/panel",
    operation_id = "getChatPanel",
    responses((status = 200, description = "Where the chat stands and how wide it is; nothing until a choice was kept.", body = ChatPanelView))
)]
pub(crate) async fn chat_panel(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<ChatPanelView>> {
    let txn = cx.txn(&caller.scope()).await?;
    let row = store::panel(&txn, &owner_of(&caller.0)).await?;
    txn.commit().await?;
    Ok(Json(row.as_ref().map_or_default(ChatPanelView::of)))
}

/// Keep where the chat stands
#[utoipa::path(
    put,
    path = "/v1/chat/panel",
    operation_id = "keepChatPanel",
    request_body = ChatPanelView,
    responses((status = 200, description = "The choice as it is kept: a value left out stays as it was.", body = ChatPanelView))
)]
pub(crate) async fn keep_chat_panel(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Body(input): Body<ChatPanelView>,
) -> ApiResult<Json<ChatPanelView>> {
    let input = input.stepped();
    let txn = cx.txn(&caller.scope()).await?;
    let owner = owner_of(&caller.0);
    let kept = (owner.as_str(), cx.ids().next(), cx.now());
    let row = store::keep_panel(&txn, kept, (input.place, input.width)).await?;
    txn.commit().await?;
    Ok(Json(ChatPanelView::of(&row)))
}
