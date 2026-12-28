// SPDX-License-Identifier: Apache-2.0
//! The writing models of a workspace and the attempts to write an article, as the operations answer them.

use ever_pinler_model_api::{ChatRequest, DataPolicy, Description};
use ever_pinler_module_api::PartState;
use ever_pinler_plugin_api::settings::CredentialField;
use ever_pinler_text_rules::length::utf16_units;
use ever_pinler_usage_api::MonthView;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::month::UNITS;
use crate::tables::kinds::AttemptState;
use crate::tables::writing_job;

/// A value the account of a writing model needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ContentWriterCredential)]
pub(crate) struct WriterCredentialView {
    pub(crate) name: String,
    pub(crate) label: String,
    /// Whether it is a secret, which is written and never read back.
    pub(crate) secret: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) required: Option<bool>,
}

impl From<&CredentialField> for WriterCredentialView {
    fn from(field: &CredentialField) -> Self {
        Self {
            name: field.name.clone(),
            label: field.label.clone(),
            secret: field.secret,
            required: field.required.then_some(true),
        }
    }
}

/// A writing model a workspace can connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Writer)]
pub(crate) struct WriterView {
    /// The id to pass as writerId and as providerId in the provider settings.
    pub(crate) id: String,
    pub(crate) name: String,
    /// True once the workspace connected the model and left it enabled.
    pub(crate) configured: bool,
    pub(crate) credential_fields: Vec<WriterCredentialView>,
    pub(crate) enabled: bool,
}

impl From<PartState> for WriterView {
    fn from(state: PartState) -> Self {
        let manifest = &state.manifest;
        let fields = manifest.credentials.fields.iter();
        Self {
            id: manifest.saved_id().to_owned(),
            name: manifest.title.clone(),
            configured: state.on && state.configured,
            credential_fields: fields.map(WriterCredentialView::from).collect(),
            enabled: state.on,
        }
    }
}

/// The writing model that shall write.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = WriteArticleInput)]
pub(crate) struct WriteInput {
    /// A writing model the workspace connected.
    #[schema(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    pub(crate) writer_id: String,
}

/// The writing model a person is about to ask.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(crate) struct PriceQuery {
    /// A writing model the workspace connected.
    #[param(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    pub(crate) writer_id: String,
}

/// So much of what a model counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ContentWritingAmount)]
pub(crate) struct AmountView {
    pub(crate) amount: u64,
    pub(crate) unit: String,
}

/// The metered runs of the month an attempt counts in, as they stand before it starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentWritingMonth)]
pub(crate) struct WritingMonthView {
    /// The month in UTC.
    #[schema(pattern = "^[0-9]{4}-[0-9]{2}$")]
    month: String,
    /// How many units one attempt counts. It stays counted when the attempt fails.
    #[schema(minimum = 1)]
    units: u64,
    /// The units research and writing used this month.
    reserved_units: u64,
    /// The most units of a month. Null when the operator set no limit.
    #[schema(required = true)]
    limit: Option<u64>,
    /// What is left of the limit. An attempt that would pass it does not start.
    #[schema(required = true)]
    remaining: Option<u64>,
}

impl From<MonthView> for WritingMonthView {
    fn from(view: MonthView) -> Self {
        Self {
            month: view.month,
            units: UNITS,
            reserved_units: view.reserved_units,
            limit: view.limit,
            remaining: view.remaining,
        }
    }
}

/// What writing one article uses of the workspace's own account at the model.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentWritingPrice)]
pub(crate) struct PriceView {
    pub(crate) writer_id: String,
    /// The most one attempt uses. Empty for a model on this computer, which costs nothing.
    pub(crate) most: Vec<AmountView>,
    /// The most one attempt costs in US dollars, from the prices an owner wrote down. Null when nobody said what the
    /// model costs.
    #[schema(required = true, minimum = 0)]
    pub(crate) most_usd: Option<f64>,
    /// The service the text goes to. Null when it stays on this computer.
    #[schema(required = true)]
    pub(crate) service: Option<String>,
    /// How many characters Pinler sends.
    pub(crate) characters_sent: u64,
    /// The longest the model may take, in seconds.
    pub(crate) longest_seconds: u64,
    /// The month the attempt counts in. Null for a model on this computer, which counts nothing.
    #[schema(required = true)]
    pub(crate) month: Option<WritingMonthView>,
}

/// The unit a model counts its answer in.
const ANSWER_TOKENS: &str = "tokens in the answer";

impl PriceView {
    pub(crate) fn of(
        writer_id: String,
        described: Description,
        request: &ChatRequest,
        most_usd: Option<f64>,
        longest_seconds: u64,
        month: Option<MonthView>,
    ) -> Self {
        let service = match described.data {
            DataPolicy::ThisComputer => None,
            DataPolicy::Outside { provider } => Some(provider),
            DataPolicy::HostedByEver => Some("Ever".to_owned()),
        };
        let answer = AmountView {
            amount: request.max_tokens.into(),
            unit: ANSWER_TOKENS.to_owned(),
        };
        let sent = request.messages.iter();
        let sent: usize = sent.map(|message| utf16_units(&message.content)).sum();
        Self {
            writer_id,
            most: service.iter().map(|_| answer.clone()).collect(),
            most_usd,
            service,
            characters_sent: u64::try_from(sent).unwrap_or(u64::MAX),
            longest_seconds,
            month: month.map(WritingMonthView::from),
        }
    }
}

/// An attempt of Pinler to write the article of a headline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = WritingJob)]
pub(crate) struct AttemptView {
    pub(crate) id: Uuid,
    pub(crate) headline_id: Uuid,
    pub(crate) writer_id: String,
    pub(crate) state: AttemptState,
    /// What went wrong, in a sentence a person can act on.
    #[schema(required = true)]
    pub(crate) error: Option<String>,
    /// The draft Pinler wrote once the job is done.
    #[schema(required = true)]
    pub(crate) article_id: Option<Uuid>,
    /// The model that answered.
    #[schema(required = true)]
    pub(crate) model: Option<String>,
    #[schema(required = true)]
    pub(crate) input_tokens: Option<i64>,
    #[schema(required = true)]
    pub(crate) output_tokens: Option<i64>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) requested_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) started_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) finished_at: Option<OffsetDateTime>,
}

impl From<writing_job::Model> for AttemptView {
    fn from(row: writing_job::Model) -> Self {
        Self {
            id: row.id,
            headline_id: row.headline_id,
            writer_id: row.writer_id,
            state: row.state,
            error: row.error,
            article_id: row.article_id,
            model: row.model,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            requested_at: row.requested_at,
            started_at: row.started_at,
            finished_at: row.finished_at,
        }
    }
}
