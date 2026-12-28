// SPDX-License-Identifier: Apache-2.0
//! The hash a person approves.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use serde::Deserialize;
use serde_json::Value;

use crate::article::{Article, Cover, Tool};
use crate::hash::{Approved, content_hash, hash_of};

/// A draft as the old code read it. Its cover and its mini-tool stand as they were sent.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Draft {
    title: String,
    slug: String,
    meta_description: String,
    markdown: String,
    sources: Vec<String>,
    cover: Option<Value>,
    tool: Option<Value>,
}

impl Draft {
    fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// The hash of the draft with its cover and mini-tool as stored.
    fn stored_hash(&self) -> String {
        hash_of(&Approved {
            texts: [
                &self.title,
                &self.slug,
                &self.meta_description,
                &self.markdown,
            ],
            sources: &self.sources,
            cover: self.cover.as_ref(),
            tool: self.tool.as_ref(),
        })
    }

    /// The hash of the draft as an article.
    fn article_hash(&self) -> Option<String> {
        let cover: Option<Cover> = self
            .cover
            .as_ref()
            .map(Cover::deserialize)
            .transpose()
            .ok()?;
        let tool: Option<Tool> = self.tool.as_ref().map(Tool::deserialize).transpose().ok()?;
        Some(content_hash(&Article {
            title: &self.title,
            slug: &self.slug,
            meta_description: &self.meta_description,
            markdown: &self.markdown,
            sources: &self.sources,
            cover: cover.as_ref(),
            tool: tool.as_ref(),
        }))
    }

    /// Whether the cover lacks a member the old code always wrote.
    fn lacks_a_member(&self) -> bool {
        let cover = self.cover.as_ref();
        cover.is_some_and(|cover| cover.get("licenseUrl").is_none())
    }
}

#[test]
fn an_approval_stays_with_its_article() -> Result<(), GoldenError> {
    check(cases!("content/content-hash"), |(text,): (String,)| {
        let draft = Draft::read(&text)?;
        let stored = draft.stored_hash();
        let same = draft.lacks_a_member() || draft.article_hash().as_ref() == Some(&stored);
        same.then_some(stored)
    })
}
