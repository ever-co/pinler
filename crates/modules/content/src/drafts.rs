// SPDX-License-Identifier: Apache-2.0
//! What an article says, apart from where it stands: the part a person approves.

use ever_pinler_article_output::{Article, Cover, Tool, content_hash};
use ever_pinler_db::DbErr;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::tables::{article, version};

/// The content of one version of an article.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Draft {
    pub(crate) title: String,
    pub(crate) slug: String,
    pub(crate) meta_description: String,
    pub(crate) markdown: String,
    pub(crate) sources: Vec<String>,
    pub(crate) cover: Option<Cover>,
    pub(crate) tool: Option<Tool>,
}

impl Draft {
    /// As the library that writes, checks and hashes articles reads it.
    pub(crate) fn article(&self) -> Article<'_> {
        Article {
            title: &self.title,
            slug: &self.slug,
            meta_description: &self.meta_description,
            markdown: &self.markdown,
            sources: &self.sources,
            cover: self.cover.as_ref(),
            tool: self.tool.as_ref(),
        }
    }

    pub(crate) fn hash(&self) -> String {
        content_hash(&self.article())
    }

    pub(crate) fn of_article(row: &article::Model) -> Result<Self, DbErr> {
        Ok(Self {
            title: row.title.clone(),
            slug: row.slug.clone(),
            meta_description: row.meta_description.clone(),
            markdown: row.markdown.clone(),
            sources: row.sources.clone(),
            cover: read(row.cover.as_ref())?,
            tool: read(row.tool.as_ref())?,
        })
    }

    pub(crate) fn of_version(row: &version::Model) -> Result<Self, DbErr> {
        Ok(Self {
            title: row.title.clone(),
            slug: row.slug.clone(),
            meta_description: row.meta_description.clone(),
            markdown: row.markdown.clone(),
            sources: row.sources.clone(),
            cover: read(row.cover.as_ref())?,
            tool: read(row.tool.as_ref())?,
        })
    }
}

/// The longest title, meta description and body of an article.
pub(crate) const ARTICLE_TITLE: usize = 160;
pub(crate) const META_DESCRIPTION: usize = 320;
pub(crate) const MARKDOWN: usize = 200_000;

/// A stored value as what it holds.
pub(crate) fn read<T: DeserializeOwned>(stored: Option<&Value>) -> Result<Option<T>, DbErr> {
    let read = stored.map(|stored| T::deserialize(stored));
    read.transpose()
        .map_err(|error| DbErr::Json(error.to_string()))
}

/// A value as it is stored.
pub(crate) fn stored<T: Serialize>(value: &T) -> Result<Value, DbErr> {
    serde_json::to_value(value).map_err(|error| DbErr::Json(error.to_string()))
}

/// The start of a text, as long as the web page counts it, with every character whole.
pub(crate) fn first_units(text: &str, longest: usize) -> &str {
    let mut units = 0;
    let mut letters = text.char_indices();
    let end = letters.find(|(_, letter)| {
        units += letter.len_utf16();
        units > longest
    });
    end.map_or(text, |(end, _)| &text[..end])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn draft() -> Draft {
        Draft {
            title: "Booking widgets".to_owned(),
            slug: "booking-widgets".to_owned(),
            meta_description: "What a booking widget does.".to_owned(),
            markdown: "A booking widget takes bookings.".to_owned(),
            sources: Vec::new(),
            cover: None,
            tool: None,
        }
    }

    fn cover(alt: &str) -> Cover {
        let cover = json!({
            "source": "commons", "url": "https://images.example.com/chair.jpg", "width": 1200, "height": 800,
            "alt": alt, "page": "https://images.example.com/File:Chair.jpg", "title": "Chair.jpg",
            "license": "CC0", "licenseUrl": null, "creator": null, "attributionRequired": false,
            "credit": "Photo via Wikimedia Commons, CC0",
        });
        serde_json::from_value(cover).expect("a cover")
    }

    #[test]
    fn the_hash_changes_with_every_part_a_person_approves() {
        let mut hashes = vec![draft().hash()];
        assert_eq!(hashes[0].len(), 64);
        assert_eq!(draft().hash(), hashes[0], "the same text has the same hash");
        let changes: [fn(&mut Draft); 8] = [
            |draft| draft.title = "Other".to_owned(),
            |draft| draft.slug = "other".to_owned(),
            |draft| draft.meta_description = "Other".to_owned(),
            |draft| draft.markdown = "Other".to_owned(),
            |draft| draft.sources = vec!["https://example.com".to_owned()],
            |draft| draft.cover = Some(cover("An empty salon chair")),
            |draft| draft.cover = Some(cover("A salon chair by the window")),
            |draft| {
                let tool =
                    json!({ "title": "Tip calculator", "html": "<p>10%</p>", "height": 480 });
                draft.tool = Some(serde_json::from_value(tool).expect("a tool"));
            },
        ];
        for change in changes {
            let mut other = draft();
            change(&mut other);
            let hash = other.hash();
            assert!(
                !hashes.contains(&hash),
                "{other:?} has the hash of another text"
            );
            hashes.push(hash);
        }
    }
}
