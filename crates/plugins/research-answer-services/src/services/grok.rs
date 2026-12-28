// SPDX-License-Identifier: Apache-2.0
//! Grok answers through a model the account names, or else the operator for every account. Not every model can search,
//! and the service has no default.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_supplier_evidence::values::{rows, text};
use ever_pinler_supplier_evidence::{Block, Counted, join_annotated, unreported_locale};
use serde_json::json;

use super::{KeyHeader, Question, Read, asked, named, request};
use crate::MODEL_FIELD;

pub(crate) const HOST: &str = "api.x.ai";
const ADDRESS: &str = "https://api.x.ai/v1/responses";
/// The variable that names the model for the whole installation.
pub(crate) const MODEL_VARIABLE: &str = "XAI_MODEL";

pub(crate) async fn ask(host: &HostHandle, question: &Question<'_>) -> Answer<Read> {
    let model = model(host)?;
    let body = json!({
        "model": model,
        "input": [{ "role": "user", "content": question.prompt }],
        "tools": [{ "type": "web_search" }],
    });
    let request = request(host, ADDRESS, &KeyHeader::Bearer, &body)?;
    let said = asked(host, "xAI", request).await?;
    let messages = rows(said.get("output")).filter(|part| text(part.get("type")) == "message");
    let parts = messages.flat_map(|message| rows(message.get("content")));
    let written = parts.filter(|part| text(part.get("type")) == "output_text");
    let blocks: Vec<Block<'_>> = written
        .map(|part| Block {
            text: text(part.get("text")),
            notes: part.get("annotations"),
        })
        .collect();
    let joined = join_annotated(&blocks, "\n", Counted::Characters);
    let status = text(said.get("status"));
    Ok(Read {
        answer: joined.answer,
        citations: joined.citations,
        is_incomplete: joined.is_incomplete,
        is_truncated: !matches!(status, "" | "completed"),
        model: named(said.get("model")),
        requested_model: Some(model.to_owned()),
        locale: unreported_locale(question.project),
        ..Read::default()
    })
}

/// The model that is asked. The operator's name of one stands in for an account that names none.
pub(crate) fn model(host: &HostHandle) -> Answer<&str> {
    let own = host.secret(MODEL_FIELD).map(Secret::reveal).ok();
    let own = own.filter(|model| !model.is_empty());
    let model = own.or_else(|| host.env().get(MODEL_VARIABLE));
    model.filter(|model| !model.is_empty()).ok_or_else(|| {
        let sentence = "Configure a Grok model that supports web search.";
        CallError::halt("missing_model", sentence).person(sentence)
    })
}
