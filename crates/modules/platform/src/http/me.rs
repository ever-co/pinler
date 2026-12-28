// SPDX-License-Identifier: Apache-2.0

use axum::Json;
use ever_pinler_auth::SignedIn;

use crate::views::caller::Me;

/// Who calls.
#[utoipa::path(
    get,
    path = "/v1/platform/me",
    operation_id = "getMe",
    responses((status = 200, body = Me))
)]
pub(super) async fn get_me(caller: SignedIn) -> Json<Me> {
    Json(Me::from(&caller.0))
}
