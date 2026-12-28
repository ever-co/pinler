// SPDX-License-Identifier: Apache-2.0
//! The parts of a pitch, and how a person, an agent or the model changes them.

use ever_pinler_submissions_api::ProductProfile;
use ever_pinler_text_rules::characters::trim;
use serde::Serialize;

use super::kinds::PitchKind;
use super::message::Draft;
use crate::domain::threads::kinds::PitchPurpose;

/// What a page is known for, as far as the kind of the request needs it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Known {
    /// It is a list that ranks products.
    pub(crate) is_ranking_list: bool,
    /// Answers cite it.
    pub(crate) is_cited: bool,
    /// It names the product, when it was read.
    pub(crate) names_product: Option<bool>,
    /// It links the product, when it was read.
    pub(crate) links_product: Option<bool>,
}

/// The request that fits why a page was found.
pub(crate) fn default_kind(page: Known) -> PitchKind {
    if page.is_ranking_list {
        return PitchKind::AddToList;
    }
    let names_without_link = page.names_product == Some(true) && page.links_product == Some(false);
    if names_without_link {
        return PitchKind::LinkMention;
    }
    if page.is_cited {
        return PitchKind::UpdateCitedPage;
    }
    PitchKind::SuggestResource
}

/// The parts of a pitch that can change. The footer follows the saved sender.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    test,
    derive(Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub(crate) struct Fields {
    pub(crate) kind: PitchKind,
    pub(crate) recipient: Option<String>,
    pub(crate) recipient_name: Option<String>,
    pub(crate) target_url: String,
    pub(crate) subject: String,
    pub(crate) body: String,
    pub(crate) footer: String,
}

/// What a person changes.
#[expect(
    clippy::option_option,
    reason = "a part that is not named stays, and null takes it away"
)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) kind: Option<PitchKind>,
    pub(crate) recipient: Option<Option<String>>,
    pub(crate) recipient_name: Option<Option<String>>,
    pub(crate) target_url: Option<String>,
    pub(crate) subject: Option<String>,
    pub(crate) body: Option<String>,
}

impl Fields {
    /// The parts after a change. An address is kept in lower case.
    pub(crate) fn changed(self, change: Change) -> Self {
        let recipient = change
            .recipient
            .map(|address| address.map(|address| address.to_lowercase()));
        Self {
            kind: change.kind.unwrap_or(self.kind),
            recipient: recipient.unwrap_or(self.recipient),
            recipient_name: change.recipient_name.unwrap_or(self.recipient_name),
            target_url: change.target_url.unwrap_or(self.target_url),
            subject: change.subject.unwrap_or(self.subject),
            body: change.body.unwrap_or(self.body),
            footer: self.footer,
        }
    }

    /// What an approval of these parts covers.
    pub(crate) fn draft(&self) -> Draft {
        Draft {
            to: self.recipient.clone(),
            subject: self.subject.clone(),
            body: self.body.clone(),
            footer: self.footer.clone(),
            target_url: self.target_url.clone(),
        }
    }
}

/// The subject of a written pitch. A follow-up or an answer keeps the subject of its thread, whatever the model
/// proposes.
pub(crate) fn written_subject<'a>(
    purpose: PitchPurpose,
    current: &'a str,
    proposed: &'a str,
) -> &'a str {
    let keeps_subject = purpose != PitchPurpose::Pitch && !trim(current).is_empty();
    if keeps_subject { current } else { proposed }
}

/// All a product profile says, for the check of figures: nothing without a profile.
pub(crate) fn profile_text(profile: Option<&ProductProfile>) -> String {
    profile.map_or_else(String::new, |profile| {
        said(
            &profile.summary,
            &profile.description,
            profile.facts.as_ref(),
        )
    })
}

/// The summary, the description and the facts as JSON, `{}` without them.
pub(super) fn said(summary: &str, description: &str, facts: Option<&impl Serialize>) -> String {
    let facts = facts.and_then(|facts| serde_json::to_string(facts).ok());
    let facts = facts.as_deref().unwrap_or("{}");
    [summary, description, facts].join("\n")
}
