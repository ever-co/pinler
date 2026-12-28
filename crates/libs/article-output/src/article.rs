// SPDX-License-Identifier: Apache-2.0
//! An article as the functions of this library read it, with its cover and its mini-tool.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};

/// One version of an article.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Article<'a> {
    /// The title.
    pub title: &'a str,
    /// The last part of its address.
    pub slug: &'a str,
    /// The description search engines show.
    pub meta_description: &'a str,
    /// The text, in Markdown with the extensions of GitHub.
    pub markdown: &'a str,
    /// The addresses it draws on, in their order.
    pub sources: &'a [String],
    /// The picture above it.
    pub cover: Option<&'a Cover>,
    /// The mini-tool that runs in it.
    pub tool: Option<&'a Tool>,
}

/// The picture above an article, with what its licence asks to show. The members keep this order, because the hash of
/// an article covers them in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cover {
    /// The library it comes from, for example `commons`.
    pub source: String,
    /// The address of the picture.
    pub url: String,
    /// Its width in pixels.
    #[serde(deserialize_with = "whole_number")]
    pub width: u32,
    /// Its height in pixels.
    #[serde(deserialize_with = "whole_number")]
    pub height: u32,
    /// The page of the library that describes it.
    pub page: String,
    /// Its title in the library.
    pub title: String,
    /// The name of its licence.
    pub license: String,
    /// The address of the licence, when the library gives one.
    pub license_url: Option<String>,
    /// Who made it, when the library says so.
    pub creator: Option<String>,
    /// Whether the licence asks to name the creator.
    pub attribution_required: bool,
    /// The line that names the creator and the licence.
    pub credit: String,
    /// What the picture shows, for people who cannot see it.
    pub alt: String,
}

/// A mini-tool: a small page that runs inside an article.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    /// The name of its frame.
    pub title: String,
    /// What stands in the body of its page.
    pub html: String,
    /// The height of its frame in pixels.
    #[serde(deserialize_with = "whole_number")]
    pub height: u32,
}

/// The old language knew one kind of number, so a stored `1200.0` is the whole number 1200.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the number is whole and in the range"
)]
fn whole_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let number = f64::deserialize(deserializer)?;
    let whole = number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&number);
    if !whole {
        return Err(D::Error::custom("give a whole number from 0"));
    }
    Ok(number as u32)
}
