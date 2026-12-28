// SPDX-License-Identifier: Apache-2.0
//! How long texts and lists may be. A limit stands here when the server and another part, such as a check, a tool or a
//! screen, need the same number.

/// A message to whoever runs a page.
pub mod pitch {
    /// The subject.
    pub const SUBJECT: usize = 200;
    /// The message.
    pub const BODY: usize = 5000;
    /// The name of the recipient.
    pub const RECIPIENT_NAME: usize = 120;
    /// The name of the sender.
    pub const SENDER_NAME: usize = 120;
    /// The company of the sender.
    pub const COMPANY: usize = 120;
    /// The postal address of the sender.
    pub const POSTAL_ADDRESS: usize = 300;
    /// The sentence on how to hear no more.
    pub const OPT_OUT: usize = 300;
    /// Why a message is skipped.
    pub const SKIP_REASON: usize = 300;
    /// A note on a message.
    pub const NOTE: usize = 300;
    /// How much of a page is kept to check quotes.
    pub const PAGE_TEXT: usize = 24_000;
    /// The longest address that opens a mail app with the message filled in.
    pub const MAILTO: usize = 1800;
    /// From how many words on a message is called long.
    pub const LONG_WORDS: usize = 180;
}

/// The answers to a message.
pub mod outreach {
    /// The answer, as it was pasted.
    pub const REPLY_TEXT: usize = 20_000;
    /// A note on an answer.
    pub const NOTE: usize = 300;
}

/// The pages worth a message.
pub mod prospects {
    /// How many addresses one import takes.
    pub const IMPORTS: usize = 200;
    /// A note on a page.
    pub const NOTE: usize = 300;
    /// Why a page is skipped.
    pub const SKIP_REASON: usize = 300;
    /// How many languages a targeting names.
    pub const LANGUAGES: usize = 20;
    /// How many sites a targeting leaves out.
    pub const BLOCKED_DOMAINS: usize = 500;
}

/// The questions buyers ask.
pub mod buyer_questions {
    /// How many questions a project keeps.
    pub const QUESTIONS: usize = 50;
    /// The length of a question.
    pub const QUESTION_LENGTH: usize = 300;
    /// How many competitors a project keeps.
    pub const COMPETITORS: usize = 10;
    /// How many suggestions one call gives at most.
    pub const SUGGESTIONS: usize = 50;
    /// How many suggestions a call gives that names no number.
    pub const DEFAULT_SUGGESTIONS: usize = 15;
}

/// A press release.
pub mod press_release {
    /// The headline.
    pub const HEADLINE: usize = 200;
    /// The line under the headline.
    pub const SUBHEADING: usize = 300;
    /// The city it is sent from.
    pub const CITY: usize = 120;
    /// The text.
    pub const BODY: usize = 12_000;
    /// How many quotes it holds.
    pub const QUOTES: usize = 5;
    /// The text of a quote.
    pub const QUOTE_TEXT: usize = 600;
    /// The name of a speaker.
    pub const SPEAKER: usize = 120;
    /// The role of a speaker.
    pub const ROLE: usize = 160;
    /// How many facts it rests on.
    pub const EVIDENCE: usize = 10;
    /// The text about the company.
    pub const ABOUT: usize = 2000;
    /// The name of the contact.
    pub const CONTACT_NAME: usize = 120;
    /// How many releases a project keeps.
    pub const PER_PROJECT: usize = 200;
}

/// Headlines and articles.
pub mod content {
    /// A headline.
    pub const HEADLINE: usize = 160;
    /// The brief of an article.
    pub const BRIEF: usize = 5000;
    /// The last part of the address of an article.
    pub const SLUG: usize = 100;
    /// How many headlines of a project wait to be written.
    pub const OPEN_HEADLINES: usize = 5000;
}
