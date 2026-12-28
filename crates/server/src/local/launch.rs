// SPDX-License-Identifier: Apache-2.0
//! Gives an address that lets one browser in to whoever can read the key of the installation.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use ever_pinler_auth::{LocalOwner, no_credential};
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{ApiError, ApiResult, no_operation};
use serde::{Deserialize, Serialize};
use time::Duration;

use super::proof::Said;

pub(crate) const PATH: &str = "/v1/local/launch";
/// Long enough for a browser to start.
const LIFETIME: Duration = Duration::seconds(60);

/// What the route works with.
#[derive(Debug)]
pub(crate) struct Launches {
    pub owner: Arc<LocalOwner>,
    pub key: Secret,
    pub server_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Asked {
    pub question: String,
    pub proof: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Given {
    pub launch: String,
    pub expires_in_s: i64,
    pub proof: String,
}

/// The question, and what answers it.
pub(crate) fn asks<'a>(server: &'a str, question: &'a str) -> Said<'a> {
    Said {
        about: "ask for a launch",
        server,
        question,
        launch: "",
    }
}

pub(crate) fn gives<'a>(server: &'a str, question: &'a str, launch: &'a str) -> Said<'a> {
    Said {
        about: "give a launch",
        server,
        question,
        launch,
    }
}

/// Puts the route in front of these.
pub(crate) fn launches(routes: Router, launches: Launches) -> Router {
    Router::new()
        .route(PATH, post(give))
        .method_not_allowed_fallback(no_operation)
        .with_state(Arc::new(launches))
        .fallback_service(routes)
}

async fn give(
    State(here): State<Arc<Launches>>,
    Json(asked): Json<Asked>,
) -> ApiResult<Json<Given>> {
    let Asked { question, proof } = asked;
    if !asks(&here.server_id, &question).proven(&here.key, &proof) {
        return Err(no_credential().into());
    }
    let launch = here.owner.launch(LIFETIME)?;
    let launch = launch.reveal();
    let proof = gives(&here.server_id, &question, launch).proof(&here.key);
    Ok(Json(Given {
        launch: launch.to_owned(),
        expires_in_s: LIFETIME.whole_seconds(),
        proof: proof
            .ok_or_else(|| ApiError::internal("the key of the installation is unusable"))?,
    }))
}
