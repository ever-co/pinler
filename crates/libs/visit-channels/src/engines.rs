// SPDX-License-Identifier: Apache-2.0
//! The answer engines a visit can come from, told by the host of its source.
//!
//! The list is a data file of this library, `lists/answer-engines.json`, applied when visits are read: a change to it
//! changes the answers without an import.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::{Channel, host_of};

const LIST: &str = include_str!("../lists/answer-engines.json");

#[derive(Debug, Default, Deserialize)]
struct ListFile {
    engines: Vec<Listed>,
}

#[derive(Debug, Deserialize)]
struct Listed {
    host: String,
    engine: String,
}

/// Hosts of answer engines, each with the id of its engine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnswerEngines {
    hosts: BTreeMap<String, String>,
}

impl AnswerEngines {
    /// The list of this library.
    #[must_use]
    pub fn built_in() -> Self {
        let file: ListFile = serde_json::from_str(LIST).unwrap_or_default();
        let pairs = file
            .engines
            .iter()
            .map(|one| (one.host.as_str(), one.engine.as_str()));
        Self::of(pairs)
    }

    /// A list of hosts and their engines.
    #[must_use]
    pub fn of<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let named = pairs.into_iter().filter_map(|(host, engine)| {
            let host = host_of(host)?;
            Some((host, engine.trim().to_owned()))
        });
        Self {
            hosts: named.collect(),
        }
    }

    /// The engine a source belongs to: its host, or a host it sits under, is on the list.
    #[must_use]
    pub fn engine_of(&self, source: Option<&str>) -> Option<&str> {
        let host = host_of(source?)?;
        let mut rest = host.as_str();
        loop {
            if let Some(engine) = self.hosts.get(rest) {
                return Some(engine.as_str());
            }
            let (_, parent) = rest.split_once('.')?;
            if !parent.contains('.') {
                return None;
            }
            rest = parent;
        }
    }

    /// The channel of a visit as it is read: answer engine for a source on the list, whatever the source said.
    #[must_use]
    pub fn channel_of(&self, stored: Channel, source: Option<&str>) -> Channel {
        if self.engine_of(source).is_some() {
            Channel::AnswerEngine
        } else {
            stored
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_the_module_reads_and_tells_hosts_and_the_hosts_under_them() {
        let engines = AnswerEngines::built_in();
        assert!(engines.hosts.len() >= 10, "{engines:?}");
        assert_eq!(engines.engine_of(Some("chatgpt.com")), Some("openai"));
        assert_eq!(
            engines.engine_of(Some("https://www.perplexity.ai/search")),
            Some("perplexity")
        );
        assert_eq!(
            engines.engine_of(Some("labs.perplexity.ai")),
            Some("perplexity")
        );
        assert_eq!(
            engines.engine_of(Some("google.com")),
            None,
            "a search engine is not an answer engine"
        );
        assert_eq!(engines.engine_of(Some("(direct)")), None);
        assert_eq!(engines.engine_of(None), None);
        let read = engines.channel_of(Channel::Referral, Some("chatgpt.com"));
        assert_eq!(read, Channel::AnswerEngine);
        assert_eq!(
            engines.channel_of(Channel::Social, Some("social.example.net")),
            Channel::Social
        );
    }

    #[test]
    fn another_list_changes_the_channel_of_the_same_visit() {
        let none = AnswerEngines::default();
        let more = AnswerEngines::of([("answers.example.net", "example")]);
        let source = Some("answers.example.net");
        assert_eq!(
            none.channel_of(Channel::Referral, source),
            Channel::Referral
        );
        assert_eq!(
            more.channel_of(Channel::Referral, source),
            Channel::AnswerEngine
        );
        assert_eq!(more.engine_of(source), Some("example"));
    }
}
