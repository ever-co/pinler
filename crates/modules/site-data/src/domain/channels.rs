// SPDX-License-Identifier: Apache-2.0
//! Pinler's own channels of a visit, as the tables keep them.
//!
//! The library `visit-channels` has the rules. The channel is kept as the source's grouping maps it, with the source's
//! own words beside it.

use ever_pinler_visit_channels::{self as rules, AnswerEngines};

use crate::tables::kinds::Channel;

/// Pinler's channel for the source's own channel words. Words it does not know are `other`.
#[must_use]
pub(crate) fn channel_of(source_channel: &str) -> Channel {
    rules::channel_of(source_channel).into()
}

/// The channel of a visit whose source gives no channel words: direct without a source, referral from a host.
#[must_use]
pub(crate) fn channel_without_words(source: Option<&str>) -> Channel {
    rules::channel_without_words(source).into()
}

/// The channel of a visit as it is read: answer engine for a source on the list, whatever the source said.
#[must_use]
pub(crate) fn channel_as_read(
    engines: &AnswerEngines,
    stored: Channel,
    source: Option<&str>,
) -> Channel {
    engines.channel_of(stored.into(), source).into()
}

impl From<rules::Channel> for Channel {
    fn from(channel: rules::Channel) -> Self {
        match channel {
            rules::Channel::OrganicSearch => Self::OrganicSearch,
            rules::Channel::AnswerEngine => Self::AnswerEngine,
            rules::Channel::PaidSearch => Self::PaidSearch,
            rules::Channel::Referral => Self::Referral,
            rules::Channel::Social => Self::Social,
            rules::Channel::Email => Self::Email,
            rules::Channel::Direct => Self::Direct,
            rules::Channel::Other => Self::Other,
        }
    }
}

impl From<Channel> for rules::Channel {
    fn from(channel: Channel) -> Self {
        match channel {
            Channel::OrganicSearch => Self::OrganicSearch,
            Channel::AnswerEngine => Self::AnswerEngine,
            Channel::PaidSearch => Self::PaidSearch,
            Channel::Referral => Self::Referral,
            Channel::Social => Self::Social,
            Channel::Email => Self::Email,
            Channel::Direct => Self::Direct,
            Channel::Other => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use sea_orm::{ActiveEnum, Iterable};

    use super::*;

    #[test]
    fn the_words_of_a_source_map_to_pinlers_channels() {
        let cases = [
            ("Organic Search", Channel::OrganicSearch),
            ("organic", Channel::OrganicSearch),
            ("Paid Search", Channel::PaidSearch),
            ("cpc", Channel::PaidSearch),
            ("Organic Social", Channel::Social),
            ("Paid Social", Channel::Social),
            ("Email", Channel::Email),
            ("Referral", Channel::Referral),
            ("Direct", Channel::Direct),
            ("(none)", Channel::Direct),
            ("Display", Channel::Other),
            ("", Channel::Other),
        ];
        for (words, channel) in cases {
            assert_eq!(channel_of(words), channel, "{words}");
        }
        assert_eq!(channel_without_words(None), Channel::Direct);
        assert_eq!(channel_without_words(Some("(direct)")), Channel::Direct);
        assert_eq!(
            channel_without_words(Some("news.example.org")),
            Channel::Referral
        );
    }

    #[test]
    fn a_column_keeps_the_word_of_the_library() {
        for channel in rules::Channel::ALL {
            let stored = Channel::from(channel);
            assert_eq!(stored.to_value(), channel.name());
            assert_eq!(rules::Channel::from(stored), channel);
        }
    }

    #[test]
    fn a_visit_from_an_answer_engine_is_read_as_one() {
        let engines = AnswerEngines::built_in();
        for stored in Channel::iter() {
            let from_engine = channel_as_read(&engines, stored, Some("chatgpt.com"));
            assert_eq!(from_engine, Channel::AnswerEngine);
            assert_eq!(channel_as_read(&engines, stored, None), stored);
        }
    }
}
