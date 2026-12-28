// SPDX-License-Identifier: Apache-2.0
//! The hash of what a person approves.

use std::fmt::Write;

use ever_pinler_stable_json::canonical;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::article::{Article, Cover, Tool};

/// The members of a cover in the order the hash covers them. The database gives them back in another one.
const COVER_MEMBERS: [&str; 12] = [
    "source",
    "url",
    "width",
    "height",
    "page",
    "title",
    "license",
    "licenseUrl",
    "creator",
    "attributionRequired",
    "credit",
    "alt",
];
const TOOL_MEMBERS: [&str; 3] = ["title", "html", "height"];

/// The hash of an article, as 64 lower-case hexadecimal digits. An approval binds it, so any change to what would be
/// published needs a new approval: the title, the slug, the description, the text, the sources in their order, and the
/// cover and the mini-tool when there is one.
#[must_use]
pub fn content_hash(article: &Article<'_>) -> String {
    let cover = article.cover.map(cover_value);
    let tool = article.tool.map(tool_value);
    hash_of(&Approved {
        texts: [
            article.title,
            article.slug,
            article.meta_description,
            article.markdown,
        ],
        sources: article.sources,
        cover: cover.as_ref(),
        tool: tool.as_ref(),
    })
}

/// What the hash covers, with the cover and the mini-tool as JSON.
pub(crate) struct Approved<'a> {
    pub(crate) texts: [&'a str; 4],
    pub(crate) sources: &'a [String],
    pub(crate) cover: Option<&'a Value>,
    pub(crate) tool: Option<&'a Value>,
}

pub(crate) fn hash_of(approved: &Approved<'_>) -> String {
    let mut parts: Vec<String> = approved.texts.iter().map(|text| written(text)).collect();
    parts.push(canonical(&json!(approved.sources)));
    // Added only when set, so an article without a cover keeps the hash it had before covers existed.
    if let Some(cover) = approved.cover {
        parts.push(object(cover, &COVER_MEMBERS));
    }
    // A mini-tool has a place of its own, so it never reads as a cover.
    if let Some(tool) = approved.tool {
        parts.push(format!("{{\"tool\":{}}}", object(tool, &TOOL_MEMBERS)));
    }
    let text = format!("[{}]", parts.join(","));
    hexadecimal(&Sha256::digest(text.as_bytes()))
}

fn written(text: &str) -> String {
    canonical(&Value::from(text))
}

/// The JSON text of an object with its members in the given order. A member it lacks stays out.
fn object(value: &Value, members: &[&str]) -> String {
    let present = members
        .iter()
        .filter_map(|name| Some((name, value.get(name)?)));
    let written: Vec<String> = present
        .map(|(name, member)| format!("\"{name}\":{}", canonical(member)))
        .collect();
    format!("{{{}}}", written.join(","))
}

fn cover_value(cover: &Cover) -> Value {
    json!({
        "source": cover.source,
        "url": cover.url,
        "width": cover.width,
        "height": cover.height,
        "page": cover.page,
        "title": cover.title,
        "license": cover.license,
        "licenseUrl": cover.license_url,
        "creator": cover.creator,
        "attributionRequired": cover.attribution_required,
        "credit": cover.credit,
        "alt": cover.alt,
    })
}

fn tool_value(tool: &Tool) -> Value {
    json!({ "title": tool.title, "html": tool.html, "height": tool.height })
}

pub(crate) fn hexadecimal(digest: &[u8]) -> String {
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(text, "{byte:02x}");
    }
    text
}
