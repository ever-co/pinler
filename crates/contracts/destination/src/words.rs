// SPDX-License-Identifier: Apache-2.0
//! What the engine, the module and the methods say to each other about one product and one entry: its words, the address
//! of what was sent, and what a page of a destination says of it.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

/// The words of a product an entry is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EntryProfile {
    /// The name.
    pub name: String,
    /// The one-line summary.
    pub summary: String,
    /// The description.
    pub description: String,
    /// The website.
    pub website_url: Option<String>,
    /// The repository.
    pub repository_url: Option<String>,
    /// The licence.
    pub license: Option<String>,
}

/// What an address a person brought back is, or what a send opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Receipt {
    /// `pull-request`, `issue`, `form` or `listing`.
    pub kind: String,
    /// The address, as Pinler keeps it.
    pub url: String,
    /// The number of a pull request or an issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
}

/// How a page that was asked for came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PageState {
    /// The page was there.
    Found,
    /// The site said the page is gone, with 404 or 410.
    Gone,
    /// Anything else: an error, a redirect off the site, a page that could not be reached.
    Unreadable,
}

impl PageState {
    /// The word the API writes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::Gone => "gone",
            Self::Unreadable => "unreadable",
        }
    }
}

/// A link on a page to the product, with the rel words that decide whether search engines follow it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProductLink {
    /// The address the link names, as written.
    pub href: String,
    /// Its rel words, in small letters.
    pub rel: Vec<String>,
}

/// What a page of a destination says of a product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListingPage {
    /// How the page came back.
    pub state: PageState,
    /// Whether the page names one of the terms.
    pub mentions: bool,
    /// The page's first link to one of the addresses asked for, or none. Absent when no address was asked for.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_or_none"
    )]
    pub link: Option<Option<ProductLink>>,
    /// Whether the page lets search engines index it. Read with the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indexable: Option<bool>,
}

impl ListingPage {
    /// A page that did not come back.
    #[must_use]
    pub const fn missing(state: PageState) -> Self {
        Self {
            state,
            mentions: false,
            link: None,
            indexable: None,
        }
    }
}

/// A member that is there and null says that somebody looked and found nothing. One that is absent says nobody looked.
#[expect(
    clippy::option_option,
    reason = "a page read without a link differs from a page read for none"
)]
pub(crate) fn read_or_none<'de, D, T>(from: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(from).map(Some)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_page_without_a_link_differs_from_a_page_nobody_read_for_links() {
        let looked = ListingPage {
            link: Some(None),
            indexable: Some(true),
            mentions: true,
            ..ListingPage::missing(PageState::Found)
        };
        let written = serde_json::to_value(&looked).expect("JSON");
        assert_eq!(written["link"], json!(null));
        let read: ListingPage = serde_json::from_value(written).expect("a page");
        assert_eq!(read, looked);
        let unread = ListingPage::missing(PageState::Gone);
        let written = serde_json::to_value(&unread).expect("JSON");
        assert_eq!(written, json!({ "state": "gone", "mentions": false }));
        let read: ListingPage = serde_json::from_value(written).expect("a page");
        assert_eq!(read, unread);
    }
}
