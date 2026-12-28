// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values of a pitch, each as its word.

use crate::domain::words::word_list;

word_list! {
    /// What a pitch asks for.
    pub(crate) enum PitchKind {
        /// A link where the page already names the product.
        LinkMention = "link-mention",
        /// A place in a list that leaves the product out.
        AddToList = "add-to-list",
        /// A word on the product on a page that answers cite.
        UpdateCitedPage = "update-cited-page",
        /// The product as a resource.
        SuggestResource = "suggest-resource",
    }
}

word_list! {
    /// Where a pitch stands.
    pub(crate) enum PitchState {
        /// Being written.
        Draft = "draft",
        /// A person approved this very text.
        Approved = "approved",
        /// A person says it went out.
        Sent = "sent",
        /// It will not go out.
        Skipped = "skipped",
    }
}

impl PitchState {
    /// The states in which a pitch can still be changed and sent. A page has one such pitch at a time.
    pub(crate) const OPEN: [Self; 2] = [Self::Draft, Self::Approved];

    /// Whether a pitch can still be changed and sent.
    pub(crate) fn is_open(self) -> bool {
        Self::OPEN.contains(&self)
    }
}

word_list! {
    /// Who wrote the text of a pitch.
    pub(crate) enum PitchOrigin {
        /// A person.
        Person = "person",
        /// An agent of the person.
        Agent = "agent",
        /// The writing model.
        Pinler = "pinler",
    }
}

word_list! {
    /// How a pitch went out.
    #[schema(as = PitchSendRoute)]
    pub(crate) enum SendRoute {
        /// From the mail app the hand-off opened.
        MailApp = "mail-app",
        /// Copied into a form or a mail.
        Copy = "copy",
        /// By an agent of the person.
        Agent = "agent",
    }
}

word_list! {
    /// Where the writing of a pitch by a model stands.
    #[schema(as = PitchWriteState)]
    pub(crate) enum WriteState {
        /// Waiting.
        Queued = "queued",
        /// The model is asked.
        Running = "running",
        /// Written.
        Done = "done",
        /// Ended with a sentence.
        Failed = "failed",
    }
}

word_list! {
    /// A country whose rules ask for more care with a message to one person.
    #[schema(as = PitchConsentRegion)]
    pub(crate) enum ConsentRegion {
        /// The United Kingdom.
        Uk = "uk",
        /// Canada.
        Ca = "ca",
    }
}
