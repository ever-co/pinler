// SPDX-License-Identifier: Apache-2.0
//! Pinler's own channels of a visit, from the words of its source.
//!
//! The channel is kept as the source's grouping maps it, with the source's own words beside it.

/// The channel of a visit, in Pinler's own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Channel {
    /// From the free results of a search engine.
    OrganicSearch,
    /// From an answer engine.
    AnswerEngine,
    /// From a paid search result.
    PaidSearch,
    /// From a link on another site.
    Referral,
    /// From a social network.
    Social,
    /// From a mail.
    Email,
    /// Typed or from a bookmark.
    Direct,
    /// None of these.
    Other,
}

impl Channel {
    /// Every channel.
    pub const ALL: [Self; 8] = [
        Self::OrganicSearch,
        Self::AnswerEngine,
        Self::PaidSearch,
        Self::Referral,
        Self::Social,
        Self::Email,
        Self::Direct,
        Self::Other,
    ];

    /// The word that answers and tables have for it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::OrganicSearch => "organic_search",
            Self::AnswerEngine => "answer_engine",
            Self::PaidSearch => "paid_search",
            Self::Referral => "referral",
            Self::Social => "social",
            Self::Email => "email",
            Self::Direct => "direct",
            Self::Other => "other",
        }
    }
}

/// The host of a source: lower case, without a scheme, a path or `www.`; nothing for a source that names no host.
#[must_use]
pub fn host_of(source: &str) -> Option<String> {
    let source = source.trim().to_lowercase();
    let rest = source
        .split_once("://")
        .map_or(source.as_str(), |(_, rest)| rest);
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].trim_start_matches("www.");
    let named = host.contains('.') && !host.starts_with('(');
    named.then(|| host.to_owned())
}

/// Pinler's channel for the source's own channel words. Words it does not know are `other`.
#[must_use]
pub fn channel_of(source_channel: &str) -> Channel {
    let words = source_channel.trim().to_lowercase();
    match words.as_str() {
        "organic search" | "organic" | "search" | "search engines" => Channel::OrganicSearch,
        "paid search" | "cpc" | "ppc" => Channel::PaidSearch,
        "organic social" | "paid social" | "social" | "social networks" => Channel::Social,
        "email" | "e-mail" | "newsletter" => Channel::Email,
        "referral" | "referrals" | "websites" => Channel::Referral,
        "direct" | "(none)" | "direct entry" => Channel::Direct,
        "ai assistant" | "ai assistants" | "answer engine" | "answer engines" => {
            Channel::AnswerEngine
        }
        _ => Channel::Other,
    }
}

/// The channel of a visit whose source gives no channel words: direct without a source, referral from a host.
#[must_use]
pub fn channel_without_words(source: Option<&str>) -> Channel {
    let host = source.and_then(host_of);
    if host.is_some() {
        Channel::Referral
    } else {
        Channel::Direct
    }
}

#[cfg(test)]
mod tests {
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
    fn each_channel_has_a_word_of_its_own() {
        let words = Channel::ALL.map(Channel::name);
        let mut single = words.to_vec();
        single.sort_unstable();
        single.dedup();
        assert_eq!(single.len(), words.len());
    }

    #[test]
    fn a_source_names_its_host_or_none() {
        for (source, host) in [
            (
                "https://www.News.example.org/a?b=1#c",
                Some("news.example.org"),
            ),
            ("news.example.org:8443", Some("news.example.org")),
            (" news.example.org ", Some("news.example.org")),
            ("(direct)", None),
            ("(not.set)", None),
            ("google", None),
            ("", None),
        ] {
            assert_eq!(host_of(source).as_deref(), host, "{source}");
        }
    }
}
