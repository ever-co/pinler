// SPDX-License-Identifier: Apache-2.0
//! `destination.method@1`: one way into destinations, such as a pull request on a list.
//!
//! The engine places the entry, words it and makes its hash. A method knows the other side: what is there already, what
//! counts as sent, what a person or an agent does by hand, how to send, and where a sent entry stands.
//!
//! It reaches nothing by itself. It asks ([`Question`](crate::Question)), and the module that runs it answers only what
//! the manifest of the plugin names. Nothing outside changes but in `send`, and there the module lets through only the
//! text a person approved.

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use ever_pinler_submissions_api::ListingTerms;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::words::read_or_none;
use crate::{
    EntryProfile, Heard, Method, Playbook, PreparedChange, ProductLink, Receipt, Step, TargetFile,
};

/// What a method can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Serves {
    /// The ways in it knows.
    pub serves: Vec<Method>,
    /// Those of them it sends itself, once a person approved the entry. The others go out by hand.
    pub sends: Vec<Method>,
}

/// The destination to read before an entry is placed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TargetAsked {
    /// The destination.
    pub playbook: Playbook,
    /// The product.
    pub product: EntryProfile,
    /// The section a person chose.
    pub section: Option<String>,
    /// A person approved the entry before. What is there under the product's name may then be their own doing.
    pub approved: bool,
    /// What was answered so far.
    #[serde(default)]
    pub heard: Vec<Heard>,
}

/// An earlier pull request that names the product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EarlierPull {
    /// Its address.
    pub url: String,
    /// `open` or `closed`.
    pub state: String,
    /// Whether it was merged.
    pub merged: bool,
    /// Its title.
    pub title: String,
}

/// What is there now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TargetRead {
    /// The list with its branch and commit, or only those two where every entry has its own file.
    pub file: Option<TargetFile>,
    /// Whether the product is there already, under its own file or name.
    pub exists: bool,
    /// The other lists the list links to.
    pub linked_lists: Vec<String>,
    /// Earlier pull requests that name the product. None when the host could not say, or nobody asks it.
    pub earlier: Option<Vec<EarlierPull>>,
}

/// An address a person brought back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReceiptAsked {
    /// The approved entry.
    pub change: PreparedChange,
    /// The address.
    pub url: String,
    /// The destination's own site.
    pub site: Option<String>,
}

/// Why something is not taken, in a sentence a person reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Refused {
    /// The sentence. It says what to give instead.
    pub sentence: String,
}

/// An approved entry to hand over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HandoffAsked {
    /// The approved entry.
    pub change: PreparedChange,
}

/// How the entry goes out by hand.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Handoff {
    /// What the person's own agent does, step by step.
    pub steps: Vec<String>,
    /// The page where a person does it.
    pub link: Option<String>,
}

/// The file a change writes, with the text it was placed in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileOver {
    /// The path.
    pub path: String,
    /// The new text.
    pub content: String,
    /// The text it replaces, as it was read for the approved entry. None for a new file.
    pub original: Option<String>,
}

/// An approved entry to send, or to look for after an earlier try.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendAsked {
    /// The approved entry.
    pub change: PreparedChange,
    /// The branch of this send. Every entry has its own, so an earlier entry never answers for this one.
    pub branch: String,
    /// The file to write. None when the entry has none, or when the entry is only looked for.
    pub file: Option<FileOver>,
    /// The account that sends.
    pub login: String,
    /// When the person asked for it, in RFC 3339.
    pub requested_at: String,
    /// What was answered so far.
    #[serde(default)]
    pub heard: Vec<Heard>,
}

/// A sent entry to look after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckAsked {
    /// The approved entry.
    pub change: PreparedChange,
    /// What was sent.
    pub receipt: Receipt,
    /// The destination's own site.
    pub site: Option<String>,
    /// The words that name the product on a page. None when the project has no profile any more.
    pub product: Option<ListingTerms>,
    /// What was answered so far.
    #[serde(default)]
    pub heard: Vec<Heard>,
}

/// Where a sent entry stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Stands {
    /// Nobody decided yet.
    Waiting,
    /// The other side waits for the person.
    NeedsYou,
    /// Taken.
    Accepted,
    /// Turned down.
    Declined,
    /// The destination shows the product.
    Listed,
    /// The destination does not show it, or not any more.
    Missing,
    /// It could not be read this time. The note says why.
    Unknown,
    /// There is nothing to read. The note says why.
    NotFollowed,
}

/// What a look at a sent entry found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Standing {
    /// Where it stands.
    pub stands: Stands,
    /// Why, in one word the history keeps, such as `merged` or `comment`.
    pub reason: Option<String>,
    /// The page to open.
    pub url: Option<String>,
    /// A sentence for the person where the entry is not shown or not read.
    pub note: Option<String>,
    /// The link the page gives the product, or none. Absent when the page was not read for links.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_or_none"
    )]
    pub link: Option<Option<ProductLink>>,
    /// Whether search engines may index the page. Read with the link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indexable: Option<bool>,
}

impl Standing {
    /// An entry that stands here, with nothing else to say.
    #[must_use]
    pub const fn at(stands: Stands) -> Self {
        Self {
            stands,
            reason: None,
            url: None,
            note: None,
            link: None,
            indexable: None,
        }
    }

    /// Why, in one word.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// The page to open.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// The sentence for the person.
    #[must_use]
    pub fn note(mut self, sentence: impl Into<String>) -> Self {
        self.note = Some(sentence.into());
        self
    }
}

contract! {
    /// One way into destinations.
    ///
    /// Every failure is a [`CallError`](ever_pinler_core::contract::CallError) with a sentence for a person: retry when
    /// a later try may work, permanent when a person has to look. Sending an operation again is always safe, because the
    /// method itself changes nothing.
    ///
    /// The manifest of the plugin offers every way in it serves under the word of the way in, such as
    /// `github-pull-request`.
    pub trait DestinationMethod = "destination.method" @ 1, Contribution {
        /// The ways in it knows, and those it sends itself.
        fn describe(Nothing) -> Serves as "describe", resend Safe;
        /// What is at the destination now.
        fn read_target(TargetAsked) -> Step<TargetRead> as "read-target", resend Safe;
        /// What an address a person brought back counts as. It must be on the destination itself.
        fn receipt(ReceiptAsked) -> Result<Receipt, Refused> as "receipt", resend Safe;
        /// How the entry goes out by hand.
        fn handoff(HandoffAsked) -> Handoff as "handoff", resend Safe;
        /// What an earlier try of the same send opened, or nothing.
        fn find_sent(SendAsked) -> Step<Option<Receipt>> as "find-sent", resend Safe;
        /// Sends the approved entry. The only operation whose questions may change something.
        fn send(SendAsked) -> Step<Receipt> as "send", resend Safe;
        /// Where a sent entry stands.
        fn check(CheckAsked) -> Step<Standing> as "check", resend Safe;
    }
}
