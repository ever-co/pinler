// SPDX-License-Identifier: Apache-2.0
//! The figures of a project over some days.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{ObjectBuilder, Type};
use uuid::Uuid;

use super::{Opened, open};
use crate::figures::{self, DashboardView, Of, Window};

const INVALID_WINDOW: &str = "Select a window between 1 and 365 days.";
/// The days a reader who names none looks at.
const DEFAULT_DAYS: i32 = 30;

/// How far the figures reach back.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct WindowQuery {
    /// How many days up to now.
    #[param(schema_with = days_as_sent, required = false)]
    days: Option<String>,
}

/// The days are read from the text, so `1e1` and `+7` are refused with the sentence of this route.
fn days_as_sent() -> ObjectBuilder {
    ObjectBuilder::new()
        .schema_type(Type::Integer)
        .minimum(Some(1))
        .maximum(Some(365))
        .default(Some(DEFAULT_DAYS.into()))
        .extensions(Some(Extensions::from_iter([("x-as-sent", true)])))
}

/// The days a request names, as digits and nothing else.
fn days_of(written: Option<&str>) -> Option<i32> {
    let Some(written) = written else {
        return Some(DEFAULT_DAYS);
    };
    let is_digits = written.bytes().all(|one| one.is_ascii_digit());
    let days = written.parse().ok().filter(|_| is_digits);
    days.filter(|days| (1..=365).contains(days))
}

/// Read aggregate project evidence
///
/// Rank and answer metrics include their sample counts. Unknown citation coverage is excluded from the known
/// denominator.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/dashboard",
    operation_id = "getDashboard",
    tag = "Reports",
    params(("id" = Uuid, Path, description = "The project."), WindowQuery),
    responses((status = 200, description = "The figures of the project.", body = DashboardView))
)]
pub(crate) async fn get_dashboard(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(query): Query<WindowQuery>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DashboardView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let Some(days) = days_of(query.days.as_deref()) else {
        txn.rollback().await?;
        return Err(Problem::bad_request(INVALID_WINDOW).into());
    };
    let of = Of {
        project: id,
        domain: &project.domain,
    };
    figures::catch_up(&cx, &txn, of).await?;
    let window = Window::of(days, cx.now());
    let view = figures::read(&txn, id, &project.domain, window).await?;
    txn.commit().await?;
    Ok(Json(view))
}
