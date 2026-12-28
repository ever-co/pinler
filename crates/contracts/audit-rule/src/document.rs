// SPDX-License-Identifier: Apache-2.0
//! What an HTML page holds, as far as rules ask for it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

/// Where something stands that a page or its server can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WrittenIn {
    /// A header of the answer.
    Header,
    /// The markup of the page.
    Page,
}

/// An address the page names as the one it is known by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Canonical {
    /// The address as it was written.
    pub written: String,
    /// The same address in full. None: nobody can read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Url>,
    /// Where it stands.
    pub written_in: WrittenIn,
}

/// What a page tells search engines about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RobotsMark {
    /// The crawler it speaks to, in lower case. `robots` speaks to all.
    pub crawler: String,
    /// The words, in lower case, such as `noindex`.
    pub words: Vec<String>,
    /// Where it stands.
    pub written_in: WrittenIn,
}

impl RobotsMark {
    /// Whether the page asks to stay out of search results.
    #[must_use]
    pub fn keeps_out(&self) -> bool {
        self.words
            .iter()
            .any(|word| word == "noindex" || word == "none")
    }

    /// Whether the links of the page are not to be followed.
    #[must_use]
    pub fn follows_none(&self) -> bool {
        self.words
            .iter()
            .any(|word| word == "nofollow" || word == "none")
    }
}

/// The same page in another language, as a page names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Alternate {
    /// The language as it was written, such as `pt-BR` or `x-default`.
    pub language: String,
    /// The address as it was written.
    pub written: String,
    /// The same address in full. None: nobody can read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Url>,
    /// Where it stands.
    pub written_in: WrittenIn,
}

/// A name with its value, for example `og:title`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Named {
    /// The name, in lower case.
    pub name: String,
    /// The value.
    pub value: String,
}

/// A heading with its level from 1 to 6.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Heading {
    /// 1 for `h1`.
    pub level: u8,
    /// Its text, also when it is empty.
    pub text: String,
}

/// The part of a page something stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The top of the page.
    Header,
    /// A menu.
    Navigation,
    /// What the page is about.
    Main,
    /// Beside the main part.
    Aside,
    /// The end of the page.
    Footer,
    /// The page does not say.
    Body,
}

/// A link to another page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Link {
    /// Where it leads, without the fragment.
    pub address: Url,
    /// What a reader sees: its text, or the description of the image in it.
    pub anchor: String,
    /// Where it stands.
    pub place: Place,
    /// Whether the page asks search engines not to follow it.
    #[serde(default)]
    pub nofollow: bool,
    /// Whether it leads to a page the crawl may read.
    pub is_inside: bool,
}

/// An image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Image {
    /// Its address. None: the page names none that can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Url>,
    /// The text for readers who do not see it. None: the attribute is missing. Empty: the image is an ornament.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether the page says how much room it takes.
    pub has_size: bool,
}

/// What kind of file a page loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// A script.
    Script,
    /// A style sheet.
    Style,
    /// Another page inside this one.
    Frame,
    /// Sound or video.
    Media,
    /// The place a form is sent to.
    Form,
}

/// A file a page loads, or an address it sends to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Part {
    /// What it is.
    pub kind: PartKind,
    /// Its address.
    pub address: Url,
}

/// One block of data for machines in the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StructuredData {
    /// What the block says. None: it cannot be read as JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// Why it cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The text a reader sees.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Text {
    /// The words of the main part.
    pub words: u32,
    /// The words of the whole page, menus and footer included.
    pub words_of_page: u32,
    /// The hash of the words of the main part. Two pages with the same one say the same.
    pub hash: String,
    /// 64 bits as 16 hexadecimal digits. Texts that differ little differ in few of the bits.
    pub likeness: String,
    /// The main part, one line per paragraph.
    pub content: String,
    /// Whether the main part is longer than `content`.
    #[serde(default)]
    pub is_cut: bool,
}

/// What an HTML page holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Document {
    /// The language the page says it is written in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The character set it was read with, in lower case.
    pub charset: String,
    /// Whether the page or its server named the character set.
    pub names_charset: bool,
    /// Every title of the head.
    pub titles: Vec<String>,
    /// Every description for search results.
    pub descriptions: Vec<String>,
    /// Every canonical address, of the page and of its headers.
    pub canonicals: Vec<Canonical>,
    /// Every mark for search engines, of the page and of its headers.
    pub robots: Vec<RobotsMark>,
    /// How the page fits a small screen. None: it does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<String>,
    /// Where the page sends its reader by itself, as it was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// The same page in other languages.
    pub alternates: Vec<Alternate>,
    /// What other sites show when somebody shares the page: the names that start with `og:` and `twitter:`.
    pub sharing: Vec<Named>,
    /// The headings in their order.
    pub headings: Vec<Heading>,
    /// The links in their order.
    pub links: Vec<Link>,
    /// Links whose address cannot be read, as they were written.
    pub unreadable_links: Vec<String>,
    /// The images in their order.
    pub images: Vec<Image>,
    /// The files it loads.
    pub parts: Vec<Part>,
    /// The data for machines.
    pub structured: Vec<StructuredData>,
    /// The text.
    pub text: Text,
    /// How many scripts the page runs, written in it or loaded.
    pub scripts: u32,
    /// The lists of this page that hold more than was kept, by the name of the member.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
}
