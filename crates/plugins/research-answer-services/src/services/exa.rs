// SPDX-License-Identifier: Apache-2.0
//! Exa answers in one piece, with its sources and with what the answer cost.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_supplier_evidence::unreported_locale;
use ever_pinler_supplier_evidence::values::{list, number, object, text};
use serde_json::json;

use super::{KeyHeader, Question, Read, asked, request, source};

pub(crate) const HOST: &str = "api.exa.ai";
const ADDRESS: &str = "https://api.exa.ai/answer";

pub(crate) async fn ask(host: &HostHandle, question: &Question<'_>) -> Answer<Read> {
    let body = json!({ "query": question.prompt, "stream": false });
    let request = request(host, ADDRESS, &KeyHeader::Named, &body)?;
    let said = asked(host, "Exa", request).await?;
    let citations = list(said.get("citations"));
    Ok(Read {
        answer: text(said.get("answer")).to_owned(),
        citations: citations.map(|given| given.iter().map(source).collect()),
        locale: unreported_locale(question.project),
        cost: number(object(said.get("costDollars")).get("total")),
        ..Read::default()
    })
}
