// SPDX-License-Identifier: Apache-2.0
//! Mini-tools as the operations take and answer them.

use ever_pinler_db::DbErr;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::articles::Sender;
use crate::checks::{Check, Checks};
use crate::drafts::read;
use crate::tables::kinds::AttemptState;
use crate::tables::tool_job;

/// The mini-tool somebody sets on an article.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ArticleToolInput)]
pub(crate) struct ToolInput {
    /// The revision that was read.
    #[schema(minimum = 1)]
    pub(crate) revision: i32,
    /// The name screen readers read out, such as No-show cost calculator.
    #[schema(min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    pub(crate) title: String,
    /// What goes inside <body>: the tool's markup, styles and script, with no outside file and no network call.
    #[schema(
        min_length = 1,
        max_length = 100_000,
        extensions(("x-message" = json!("Keep the mini-tool between 1 and 100,000 characters.")))
    )]
    pub(crate) html: String,
    /// The frame height in pixels. Defaults to 480.
    #[schema(nullable = false, minimum = 120, maximum = 2000, default = 480)]
    pub(crate) height: Option<u32>,
    #[schema(nullable = false, inline)]
    pub(crate) origin: Option<Sender>,
}

/// The revision somebody read before they remove a tool.
#[derive(Debug, Clone, Copy, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RevisionQuery {
    /// The revision that was read.
    #[param(minimum = 1)]
    pub(crate) revision: i32,
}

/// The mini-tool somebody asks Pinler for.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = WriteArticleToolInput)]
pub(crate) struct WriteToolInput {
    /// A writing model the workspace connected.
    #[schema(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    pub(crate) writer_id: String,
    /// What the tool should do, such as a tip calculator for salon bookings.
    #[schema(
        min_length = 1,
        max_length = 300,
        extensions(
            ("x-trim" = json!(true)),
            ("x-message" = json!("Say what the mini-tool should do in 1 to 300 characters."))
        )
    )]
    pub(crate) description: String,
    /// The frame height in pixels. Without it the model chooses one.
    #[schema(nullable = false, minimum = 120, maximum = 2000)]
    pub(crate) height: Option<i32>,
}

/// The mini-tool a person is about to ask for.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(crate) struct ToolPriceQuery {
    /// A writing model the workspace connected.
    #[param(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    pub(crate) writer_id: String,
    /// What the tool should do.
    #[param(min_length = 1, max_length = 300)]
    pub(crate) description: String,
}

/// Pinler's writing of a mini-tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ToolWritingJob)]
pub(crate) struct ToolWritingView {
    id: Uuid,
    article_id: Uuid,
    writer_id: String,
    description: String,
    /// The frame height asked for. Null lets the model choose.
    #[schema(required = true)]
    height: Option<i32>,
    /// The article revision read when the tool was asked for. If someone changes the tool after it, the job fails.
    #[schema(minimum = 1)]
    revision: i32,
    state: AttemptState,
    /// What went wrong, in a sentence a person can act on.
    #[schema(required = true)]
    error: Option<String>,
    /// The checks marked to fix that kept the written tool off the article. Empty otherwise.
    checks: Vec<Check>,
    /// The version holding the written tool once the job is done.
    #[schema(required = true, minimum = 1)]
    saved_revision: Option<i32>,
    /// The model that answered.
    #[schema(required = true)]
    model: Option<String>,
    #[schema(required = true)]
    input_tokens: Option<i64>,
    #[schema(required = true)]
    output_tokens: Option<i64>,
    #[serde(with = "ever_pinler_core::moment")]
    requested_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    started_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    finished_at: Option<OffsetDateTime>,
}

impl ToolWritingView {
    pub(crate) fn of(row: tool_job::Model) -> Result<Self, DbErr> {
        let checks: Checks = read(Some(&row.checks))?.unwrap_or_default();
        Ok(Self {
            id: row.id,
            article_id: row.article_id,
            writer_id: row.writer_id,
            description: row.description,
            height: row.height,
            revision: row.revision,
            state: row.state,
            error: row.error,
            checks: checks.0,
            saved_revision: row.saved_revision,
            model: row.model,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            requested_at: row.requested_at,
            started_at: row.started_at,
            finished_at: row.finished_at,
        })
    }
}
