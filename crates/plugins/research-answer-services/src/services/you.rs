// SPDX-License-Identifier: Apache-2.0
//! You.com answers in one piece. Its text names a source by the number it has in the list, `[[1]]`.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_supplier_evidence::values::{list, object, text};
use ever_pinler_supplier_evidence::{Citation, numbered_passages, unreported_locale};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Value, json};

use super::{KeyHeader, Question, Read, asked, citation, request};

pub(crate) const HOST: &str = "api.you.com";
const ADDRESS: &str = "https://api.you.com/v1/research";

pub(crate) async fn ask(host: &HostHandle, question: &Question<'_>) -> Answer<Read> {
    let body = json!({ "input": question.prompt, "research_effort": "lite" });
    let request = request(host, ADDRESS, &KeyHeader::Named, &body)?;
    let said = asked(host, "You.com", request).await?;
    let output = object(said.get("output"));
    let answer = text(output.get("content")).to_owned();
    let citations = list(output.get("sources"));
    let citations = citations.map(|given| given.iter().map(source).collect::<Vec<Citation>>());
    let sources = citations.as_ref().map_or(0, Vec::len);
    let (passages, is_incomplete) = numbered_passages(&answer, sources);
    Ok(Read {
        answer,
        citations,
        passages,
        is_incomplete,
        locale: unreported_locale(question.project),
        ..Read::default()
    })
}

/// The words of a source are the first of its `snippets` that says something.
fn source(given: &Value) -> Citation {
    let given = object(Some(given));
    let snippets = list(given.get("snippets")).unwrap_or_default();
    let first = snippets
        .iter()
        .find(|snippet| !trim(text(Some(snippet))).is_empty());
    citation(given, first.or_else(|| given.get("snippet")))
}
