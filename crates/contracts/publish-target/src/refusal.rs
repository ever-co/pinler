// SPDX-License-Identifier: Apache-2.0
//! Every failure of a site, worded as the first release worded it, with its old retry flag.

use ever_pinler_core::contract::CallError;

use crate::failure::codes;

/// What a person reads when the address of a site leads into a private network.
pub const NOT_PUBLIC: &str = "The site must resolve exclusively to public internet addresses.";

/// The most a person reads of what a site said, in UTF-16 units, as the first release counted.
const SAID_LENGTH: usize = 200;

/// A step at a site, in the words of the old sentences: the site "did not let this account ...", or "answered 409 while
/// trying to ...".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Read the account that signs in.
    ReadAccount,
    /// Read what the site is.
    ReadSite,
    /// Read the posts of the site.
    ReadPosts,
    /// Look up a slug.
    FindSlug(String),
    /// Read one post.
    ReadPost,
    /// Make a post.
    Create,
    /// Write a post again.
    Update,
    /// Take a post back.
    Draft,
    /// Look for the copy of a cover.
    FindCover,
    /// Copy a cover to the site.
    UploadCover,
    /// Say what a cover shows and who made it.
    DescribeCover,
}

impl Step {
    /// The step in the old words.
    #[must_use]
    pub fn words(&self) -> String {
        let words = match self {
            Self::ReadAccount => "read its own account",
            Self::ReadSite => "read the site",
            Self::ReadPosts => "read its posts",
            Self::FindSlug(slug) => return format!("look up the slug {slug}"),
            Self::ReadPost => "read the post",
            Self::Create => "create the post",
            Self::Update => "update the post",
            Self::Draft => "turn the post back into a draft",
            Self::FindCover => "look up the cover image",
            Self::UploadCover => "upload the cover image",
            Self::DescribeCover => "describe the cover image",
        };
        words.to_owned()
    }
}

/// The failures of one content system, named as a person knows it.
///
/// Only [`Step::Create`] can end with an unknown outcome. Every other step may be repeated, so it is a plain retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cms<'a>(pub &'a str);

impl Cms<'_> {
    /// The person entered something that cannot be a sign-in. `sentence` says what to enter.
    #[must_use]
    pub fn sign_in_incomplete(self, sentence: &str) -> CallError {
        let log = format!("the account of {} has no whole sign-in", self.0);
        CallError::halt(codes::SIGN_IN_INCOMPLETE, log).person(sentence)
    }

    /// The account holds something that is no address of a site. `sentence` comes from
    /// [`site_address`](crate::site_address).
    #[must_use]
    pub fn bad_address(self, sentence: &str) -> CallError {
        let log = format!("the address of the {} site cannot be one", self.0);
        CallError::permanent(codes::BAD_ADDRESS, log).person(sentence)
    }

    /// Nothing at the address speaks the language of this content system. `sentence` says what was looked for.
    #[must_use]
    pub fn no_interface(self, sentence: impl Into<String>) -> CallError {
        let log = format!("no {} answers at this address", self.0);
        CallError::permanent(codes::NO_INTERFACE, log).person(sentence)
    }

    fn not_reached_sentence(self, origin: &str) -> String {
        format!("{} at {origin} could not be reached.", self.0)
    }

    /// The caller stopped waiting before the request left.
    #[must_use]
    pub fn too_late(self, origin: &str) -> CallError {
        let log = "the caller stopped waiting before the request was sent";
        CallError::retry(codes::DEADLINE_PASSED, log).person(self.not_reached_sentence(origin))
    }

    /// No connection was made, so nothing was sent.
    #[must_use]
    pub fn not_reached(self, origin: &str, log: impl Into<String>) -> CallError {
        CallError::retry(codes::NOT_REACHED, log).person(self.not_reached_sentence(origin))
    }

    /// The request may have arrived, and no answer came back.
    #[must_use]
    pub fn answer_lost(self, origin: &str, step: &Step, log: impl Into<String>) -> CallError {
        let lost = match step {
            Step::Create => CallError::answer_lost(log),
            _ => CallError::retry(codes::NO_ANSWER, log),
        };
        lost.person(self.not_reached_sentence(origin))
    }

    /// The site is in a private network the operator did not open.
    #[must_use]
    pub fn not_public(self, log: impl Into<String>) -> CallError {
        CallError::permanent(codes::NOT_PUBLIC, log).person(NOT_PUBLIC)
    }

    /// The site answered that it is done, without the post. A new post may be there.
    #[must_use]
    pub fn no_post(self, step: &Step) -> CallError {
        let log = format!("{} answered without the post", self.0);
        let missing = match step {
            Step::Create => CallError::outcome_unknown(log),
            _ => CallError::retry(codes::NO_POST, log),
        };
        missing.person(format!("{} did not return the post.", self.0))
    }

    /// The site answered a step with this status, which is no success. `said` is what it said about it. The person
    /// reads that, and the log does not hold it.
    #[must_use]
    pub fn refused(self, status: u16, step: &Step, said: Option<&str>) -> CallError {
        let name = self.0;
        let what = step.words();
        let log = format!("{name} answered {status} while trying to {what}");
        match status {
            401 => CallError::halt(codes::SIGN_IN_REFUSED, log).person(format!(
                "{name} refused the saved credentials. Replace them on the connection, then send this again."
            )),
            403 => CallError::permanent(codes::NOT_ALLOWED, log)
                .person(format!("{name} did not let this account {what}.")),
            300..=399 => CallError::permanent(codes::OTHER_ADDRESS, log).person(format!(
                "{name} answered from another address. Connect the address the site answers on, with https:// and the same www or not."
            )),
            _ => {
                let mut sentence = format!("{name} answered {status} while trying to {what}.");
                let said = said.map(shortened).filter(|said| !said.is_empty());
                if let Some(said) = said {
                    sentence.push_str(" It said: ");
                    sentence.push_str(&said);
                }
                by_status(status, step, log).person(sentence)
            }
        }
    }
}

fn by_status(status: u16, step: &Step, log: String) -> CallError {
    let is_for_now = matches!(status, 404 | 408 | 409 | 429) || status >= 500;
    if !is_for_now {
        return CallError::permanent(codes::REFUSED, log);
    }
    // A site that does not know the route, sees a conflict or is asked too often says so before it makes a post. Any
    // other failure can come after the post was made: 503 too, from the server in front of a site that is still at work.
    let says_nothing_was_made = matches!(status, 404 | 409 | 429);
    if *step == Step::Create && !says_nothing_was_made {
        return CallError::outcome_unknown(log);
    }
    CallError::retry(codes::REFUSED_FOR_NOW, log)
}

/// What a site said, on one line, without control characters and at most [`SAID_LENGTH`] long. It never ends inside a
/// character.
fn shortened(said: &str) -> String {
    let is_readable = |character: &char| character.is_whitespace() || !character.is_control();
    let said: String = said.chars().filter(is_readable).collect();
    let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.encode_utf16().count() <= SAID_LENGTH {
        return line;
    }
    format!("{}…", start_of(&line, SAID_LENGTH - 1))
}

/// The start of a text, at most this many UTF-16 units long, as the first release cut its texts. It never ends inside a
/// character, so it can be one unit shorter.
#[must_use]
pub fn start_of(text: &str, most: usize) -> &str {
    let mut units = 0;
    let end = text.char_indices().find(|(_, character)| {
        units += character.len_utf16();
        units > most
    });
    end.map_or(text, |(at, _)| &text[..at])
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Failure, Resend};

    use super::*;
    use crate::failure::{is_worth_another_try, may_have_been_made, nothing_was_sent};

    const SITE: Cms<'static> = Cms("WordPress");
    const ORIGIN: &str = "https://blog.example.com";

    fn person(error: &CallError) -> &str {
        error.person.as_deref().unwrap_or_default()
    }

    #[test]
    fn every_step_keeps_its_old_words() {
        let steps = [
            (Step::ReadAccount, "read its own account"),
            (Step::ReadSite, "read the site"),
            (Step::ReadPosts, "read its posts"),
            (
                Step::FindSlug("no-shows".to_owned()),
                "look up the slug no-shows",
            ),
            (Step::ReadPost, "read the post"),
            (Step::Create, "create the post"),
            (Step::Update, "update the post"),
            (Step::Draft, "turn the post back into a draft"),
            (Step::FindCover, "look up the cover image"),
            (Step::UploadCover, "upload the cover image"),
            (Step::DescribeCover, "describe the cover image"),
        ];
        for (step, words) in steps {
            assert_eq!(step.words(), words);
        }
    }

    #[test]
    fn a_status_keeps_its_old_retry_flag_whatever_the_step_is() {
        for step in [Step::Create, Step::Update, Step::FindCover] {
            for status in [404, 408, 409, 429, 500, 502, 503, 504, 522] {
                let error = SITE.refused(status, &step, None);
                assert!(is_worth_another_try(&error), "{status}: {error:?}");
                assert!(!nothing_was_sent(&error), "{status}: {error:?}");
            }
            for status in [301, 302, 308, 400, 401, 403, 405, 410, 413, 422] {
                let error = SITE.refused(status, &step, None);
                assert!(!is_worth_another_try(&error), "{status}: {error:?}");
            }
        }
        assert_eq!(SITE.refused(401, &Step::Draft, None).kind, Failure::Halt);
    }

    #[test]
    fn a_new_post_is_unknown_where_the_site_may_have_made_it() {
        for status in [408, 500, 502, 503, 504] {
            let error = SITE.refused(status, &Step::Create, None);
            assert_eq!(error.code, codes::OUTCOME_UNKNOWN, "{status}");
            assert!(may_have_been_made(&error), "{status}");
            let error = SITE.refused(status, &Step::UploadCover, None);
            assert_eq!(error.code, codes::REFUSED_FOR_NOW, "{status}");
            assert!(!may_have_been_made(&error), "{status}");
        }
        for status in [404, 409, 429] {
            let error = SITE.refused(status, &Step::Create, None);
            assert_eq!(error.code, codes::REFUSED_FOR_NOW, "{status}");
            assert!(!may_have_been_made(&error), "{status}");
        }
        assert_eq!(SITE.no_post(&Step::Create).code, codes::OUTCOME_UNKNOWN);
        assert_eq!(SITE.no_post(&Step::Update).code, codes::NO_POST);
        let lost = SITE.answer_lost(ORIGIN, &Step::Create, "no answer in time");
        assert!(may_have_been_made(&lost), "in the program of the plugin");
        let settled = Resend::Never.settle::<()>(Err(lost));
        let settled = settled.expect_err("lost");
        assert_eq!(settled.code, codes::OUTCOME_UNKNOWN);
        assert_eq!(
            person(&settled),
            "WordPress at https://blog.example.com could not be reached."
        );
        let lost = SITE.answer_lost(ORIGIN, &Step::UploadCover, "no answer in time");
        assert_eq!((lost.kind, &*lost.code), (Failure::Retry, codes::NO_ANSWER));
    }

    #[test]
    fn a_person_reads_what_the_site_said_on_one_short_line() {
        let refuse = |said: &str| {
            let error = SITE.refused(400, &Step::Create, Some(said));
            assert!(!error.log.contains("Sorry"), "{}", error.log);
            person(&error).to_owned()
        };
        assert_eq!(
            refuse(" Sorry,\n  you are not allowed. "),
            "WordPress answered 400 while trying to create the post. It said: Sorry, you are not allowed."
        );
        assert_eq!(
            refuse("Not\u{0} now.\u{1b}[2J\u{7}"),
            "WordPress answered 400 while trying to create the post. It said: Not now.[2J"
        );
        let plain = "WordPress answered 400 while trying to create the post.";
        assert_eq!(refuse(" \n "), plain);
        assert_eq!(refuse("\u{0}\u{1}"), plain);
        let start = format!("{plain} It said: ");
        assert_eq!(refuse(&"a".repeat(200)), start.clone() + &"a".repeat(200));
        assert_eq!(
            refuse(&"a".repeat(201)),
            start.clone() + &"a".repeat(199) + "…"
        );
        // A character of two units that would be cut in half stays out.
        let between = "a".repeat(198) + "😀😀";
        assert_eq!(refuse(&between), start + &"a".repeat(198) + "…");
    }
}
