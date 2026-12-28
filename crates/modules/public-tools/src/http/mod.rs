// SPDX-License-Identifier: Apache-2.0
//! The operations: who may call them, from where, and how a check starts.

mod answers;
mod catalogue;
mod keywords;
mod pages;
mod structured;
mod text;
mod tools;
mod views;
mod writing;

use std::convert::Infallible;
use std::sync::Arc;

use axum::Extension;
use axum::extract::{FromRef, FromRequestParts};
use axum::http::header::CACHE_CONTROL;
use axum::http::request::Parts;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::DbErr;
use ever_pinler_http::{
    ApiError, ApiResult, ModuleRouter, OperationPolicy, Origins, routes, with_headers,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolNote;
use utoipa_axum::router::UtoipaMethodRouter;

use crate::caller::Caller;
use crate::daily::{self, Spent};
use crate::limits::{Class, Limits, Refusal, Running, seconds_until};
use crate::settings;

const OFF: &str = "The free tools are turned off on this installation.";
const NOT_IN_DEMO: &str = "The demo does not run the free tools. Use them on the Pinler website.";
/// What a tool is and how the crawler names itself may be kept for five minutes.
const FOR_FIVE_MINUTES: &str = "public, max-age=300";
const READ: ScopeName = ScopeName::from_static("read");
/// A check of a site may take 75 seconds, and its last answer a moment more.
const CHECK_SECONDS: u32 = 100;
/// A robots file of 512,000 characters in any script, with its paths and crawlers.
const ROBOTS_BODY_BYTES: usize = 4_000_000;

/// Anyone may call every tool, a viewer and a key that reads too, and the pages of the websites the operator lists.
pub(crate) fn router(limits: &Arc<Limits>) -> ModuleRouter<ModuleContext> {
    let anyone = AccessRule::anyone()
        .integration(READ)
        .not_in_demo(NOT_IN_DEMO);
    let read = |tool: ToolNote| OperationPolicy::new(anyone.clone(), tool).origins(Origins::Any);
    // Nothing is changed by a check whose text is sent, so somebody who may only read may send one.
    let sent = |tool: ToolNote| {
        let anyone = anyone.clone().viewers_too();
        OperationPolicy::new(anyone, tool).origins(Origins::Any)
    };
    let limited = |(schemas, paths, handler): UtoipaMethodRouter<ModuleContext>| {
        (schemas, paths, handler.layer(Extension(Arc::clone(limits))))
    };
    let kept = |route| with_headers(limited(route), [(CACHE_CONTROL, FOR_FIVE_MINUTES)]);
    ModuleRouter::new()
        .route(
            kept(routes!(catalogue::list_public_tools)),
            read(tools::list_public_tools()),
        )
        .route(
            kept(routes!(catalogue::get_crawler_identity)),
            read(tools::get_crawler_identity()),
        )
        .route(
            limited(routes!(structured::build_structured_data)),
            sent(tools::build_structured_data()),
        )
        .route(
            limited(routes!(text::analyze_readability)),
            sent(tools::analyze_readability()),
        )
        .route(
            limited(routes!(writing::suggest_titles)),
            sent(tools::suggest_titles()),
        )
        .route(
            limited(routes!(writing::suggest_meta_descriptions)),
            sent(tools::suggest_meta_descriptions()),
        )
        .route(
            limited(routes!(keywords::check_keyword_difficulty)),
            sent(tools::check_keyword_difficulty()),
        )
        .route(
            limited(routes!(pages::extract_page_outline)),
            read(tools::extract_page_outline()).max_seconds(CHECK_SECONDS),
        )
        .route(
            limited(routes!(pages::extract_sitemap_urls)),
            read(tools::extract_sitemap_urls()).max_seconds(CHECK_SECONDS),
        )
        .route(
            limited(routes!(pages::check_canonical)),
            read(tools::check_canonical()).max_seconds(CHECK_SECONDS),
        )
        .route(
            limited(routes!(pages::check_broken_links)),
            read(tools::check_broken_links()).max_seconds(CHECK_SECONDS),
        )
        .route(
            limited(routes!(pages::check_robots_txt)),
            sent(tools::check_robots_txt())
                .max_seconds(CHECK_SECONDS)
                .max_body_bytes(ROBOTS_BODY_BYTES),
        )
}

/// Somebody who asks for a check.
pub(crate) struct Asked {
    cx: ModuleContext,
    limits: Arc<Limits>,
    caller: Caller,
}

impl<S> FromRequestParts<S> for Asked
where
    S: Send + Sync,
    ModuleContext: FromRef<S>,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Infallible> {
        let limits = parts.extensions.get::<Arc<Limits>>();
        Ok(Self {
            cx: ModuleContext::from_ref(state),
            limits: limits.cloned().unwrap_or_default(),
            caller: Caller::of(parts),
        })
    }
}

impl Asked {
    /// What the tools work with, unless the operator turned them off.
    fn on(&self) -> ApiResult<&ModuleContext> {
        if settings::are_off(self.cx.env()) {
            return Err(Problem::not_found(OFF).into());
        }
        Ok(&self.cx)
    }

    /// Counts a check of this class, unless the caller or the class is at its limit.
    fn start(&self, class: Class) -> ApiResult<Running> {
        let now = self.on()?.now();
        Ok(self.limits.start(class, &self.caller, now)?)
    }

    /// Counts a call that spends the operator's money, for the caller and for the day. When the database cannot count it,
    /// nothing is spent.
    async fn start_paid(&self, class: Class, spent: Spent, a_day: i32) -> ApiResult<Running> {
        let running = self.start(class)?;
        let now = self.cx.now();
        let refusal = match self.count(spent, a_day).await {
            Ok(true) => return Ok(running),
            Ok(false) => {
                let seconds = seconds_until(daily::tomorrow(now), now);
                ApiError::from(Refusal::Day { seconds })
            }
            Err(error) => ApiError::from(Refusal::Busy).log(error),
        };
        running.take_back(&self.caller);
        Err(refusal)
    }

    /// Makes a call that spends the operator's money. It counts as one that runs until it has an answer, also when the
    /// caller went away.
    async fn pay_for<T: Send + 'static>(
        &self,
        (class, spent, a_day): (Class, Spent, i32),
        call: impl Future<Output = T> + Send + 'static,
    ) -> ApiResult<T> {
        let running = self.start_paid(class, spent, a_day).await?;
        let call = async move {
            let answer = call.await;
            drop(running);
            answer
        };
        tokio::spawn(call).await.map_err(ApiError::internal)
    }

    async fn count(&self, spent: Spent, a_day: i32) -> Result<bool, DbErr> {
        let txn = self.cx.db().plain_txn().await?;
        let is_counted = daily::count(&txn, spent, a_day, self.cx.now()).await?;
        txn.commit().await?;
        Ok(is_counted)
    }

    /// Works on a text beside the threads that answer requests, since a long one can take a moment. The check counts as
    /// one that runs until the work is done, also when the caller went away.
    async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> ApiResult<T> {
        let running = self.start(Class::Text)?;
        let work = move || {
            let done = work();
            drop(running);
            done
        };
        tokio::task::spawn_blocking(work)
            .await
            .map_err(ApiError::internal)
    }
}

/// The answer about a paid call that gave nothing. Why it did not is for the log alone.
fn no_answer(sentence: &'static str, why: impl std::fmt::Display) -> ApiError {
    let problem = Problem::new(422, "check_failed", sentence);
    ApiError::from(problem.with("statusCode", 422)).log(why)
}

#[cfg(test)]
mod tests;
