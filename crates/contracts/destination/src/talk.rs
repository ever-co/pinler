// SPDX-License-Identifier: Apache-2.0
//! A task put to a method, with its questions answered until it is done. The talk always ends: a method gets a fixed
//! number of answers, and one that asks the same thing twice is stopped.

use std::future::Future;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Contract as _};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::{Capability, HostRule};
use url::Url;

use crate::{
    CheckAsked, DestinationMethod, Heard, Method, Question, Receipt, Reply, SendAsked, Standing,
    Step, TargetAsked, TargetRead,
};

/// The most questions a method gets answered for one task.
pub const MOST_QUESTIONS: usize = 16;

/// Who answers the questions of a method.
#[async_trait]
pub trait Answering: Send + Sync {
    /// The answer, or why the question has none. An error of the call itself ends the talk: the method asked for
    /// something it may not have.
    async fn answer(&self, question: &Question) -> Answer<Reply>;
}

/// A method and who answers it.
pub struct Talk<'a> {
    method: &'a dyn DestinationMethod,
    call: &'a Call,
    answering: &'a dyn Answering,
}

impl<'a> Talk<'a> {
    /// A talk about one entry.
    #[must_use]
    pub const fn new(
        method: &'a dyn DestinationMethod,
        call: &'a Call,
        answering: &'a dyn Answering,
    ) -> Self {
        Self {
            method,
            call,
            answering,
        }
    }

    /// What is at the destination now.
    ///
    /// # Errors
    ///
    /// Why the method failed or was stopped.
    pub async fn read_target(&self, asked: &TargetAsked) -> Answer<TargetRead> {
        self.until_done(|heard| {
            let asked = TargetAsked {
                heard,
                ..asked.clone()
            };
            self.method.read_target(self.call, asked)
        })
        .await
    }

    /// What an earlier try opened.
    ///
    /// # Errors
    ///
    /// Why the method failed or was stopped.
    pub async fn find_sent(&self, asked: &SendAsked) -> Answer<Option<Receipt>> {
        self.until_done(|heard| {
            let asked = SendAsked {
                heard,
                ..asked.clone()
            };
            self.method.find_sent(self.call, asked)
        })
        .await
    }

    /// Sends the entry.
    ///
    /// # Errors
    ///
    /// Why the method failed or was stopped. Something may be open on the other side then.
    pub async fn send(&self, asked: &SendAsked) -> Answer<Receipt> {
        self.until_done(|heard| {
            let asked = SendAsked {
                heard,
                ..asked.clone()
            };
            self.method.send(self.call, asked)
        })
        .await
    }

    /// Where a sent entry stands.
    ///
    /// # Errors
    ///
    /// Why the method failed or was stopped.
    pub async fn check(&self, asked: &CheckAsked) -> Answer<Standing> {
        self.until_done(|heard| {
            let asked = CheckAsked {
                heard,
                ..asked.clone()
            };
            self.method.check(self.call, asked)
        })
        .await
    }

    async fn until_done<T, Turn, Next>(&self, turn: Turn) -> Answer<T>
    where
        Turn: Fn(Vec<Heard>) -> Next + Send + Sync,
        Next: Future<Output = Answer<Step<T>>> + Send,
        T: Send,
    {
        let mut heard: Vec<Heard> = Vec::new();
        loop {
            let question = match turn(heard.clone()).await? {
                Step::Done(done) => return Ok(done),
                Step::Ask(question) => question,
            };
            if heard.iter().any(|one| one.question == question) {
                return Err(asked_twice());
            }
            if heard.len() == MOST_QUESTIONS {
                return Err(too_many_questions());
            }
            let answer = self.answering.answer(&question).await?;
            heard.push(Heard { question, answer });
        }
    }
}

/// The refusal of a method that asks the same thing twice.
#[must_use]
pub fn asked_twice() -> CallError {
    CallError::permanent("asked_twice", "the method asked the same question twice").person(
        "Pinler stopped here: the plugin for this destination asked for the same thing twice.",
    )
}

/// The refusal of a method that never comes to an end.
#[must_use]
pub fn too_many_questions() -> CallError {
    let log = format!("the method asked more than {MOST_QUESTIONS} questions");
    CallError::permanent("too_many_questions", log).person(format!(
        "Pinler stopped here: the plugin for this destination asked for more than {MOST_QUESTIONS} things."
    ))
}

/// The refusal of a question the manifest of the plugin does not name.
#[must_use]
pub fn not_named(question: &Question) -> CallError {
    let what = match question {
        Question::Call {
            contract,
            operation,
            ..
        } => format!("{contract}, {operation}"),
        Question::Get { url } => format!("the address {url}"),
    };
    let log = format!("the method asked for {what}, which its manifest does not name");
    CallError::permanent("not_named", log).person(
        "Pinler stopped here: the plugin for this destination asked for something its manifest does not name.",
    )
}

/// Whether a plugin serves a way in, as its manifest offers it. It says so without being asked, so it is known of a
/// plugin that is switched off too.
#[must_use]
pub fn is_served(manifest: &Manifest, method: Method) -> bool {
    let mut provided = manifest.provides.iter();
    provided.any(|provided| {
        let is_method = provided.contract == <dyn DestinationMethod>::CONTRACT;
        let mut offers = provided.offers.iter();
        is_method && offers.any(|offer| offer.key == method.as_str())
    })
}

/// Whether the manifest of a plugin names what a question needs: the contract under `uses`, or the host of the address
/// under `net.http`. `setting` gives the value of a setting or a variable, for a host the manifest names that way. A
/// manifest that names nothing gets nothing.
pub fn is_named(
    manifest: &Manifest,
    question: &Question,
    setting: impl Fn(&str) -> Option<String>,
) -> bool {
    match question {
        Question::Call { contract, .. } => manifest.uses.contains(contract),
        Question::Get { url } => {
            let Ok(url) = Url::parse(url) else {
                return false;
            };
            let mut capabilities = manifest.capabilities.iter();
            capabilities.any(|capability| match capability {
                Capability::Http(rules) => rules.iter().any(|rule| covers(rule, &url, &setting)),
                _ => false,
            })
        }
    }
}

/// A host in the manifest is read over `https`. A setting names a whole address, so its own scheme and port count.
fn covers(rule: &HostRule, url: &Url, setting: &impl Fn(&str) -> Option<String>) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let is_secure = url.scheme() == "https" && url.port().is_none();
    match rule {
        HostRule::Named(name) => is_secure && host.eq_ignore_ascii_case(name),
        HostRule::Below(name) => {
            let name = name.to_ascii_lowercase();
            is_secure && (host == name || host.ends_with(&format!(".{name}")))
        }
        HostRule::InSetting(name) => {
            let set = setting(name).and_then(|value| Url::parse(&value).ok());
            set.is_some_and(|set| set.origin() == url.origin())
        }
        HostRule::ProjectSite | HostRule::PrivateSiteWhen(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{OperationName, PluginId};
    use ever_pinler_plugin_api::Version;
    use serde_json::json;

    use super::*;
    use crate::{DestinationPages, Question};

    fn manifest() -> Manifest {
        Manifest::plugin(
            PluginId::from_static("example.shelf"),
            "Shelf",
            "A made-up method.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn DestinationMethod>()
    }

    fn get(url: &str) -> Question {
        Question::Get {
            url: url.to_owned(),
        }
    }

    fn page() -> Question {
        Question::Call {
            contract: <dyn DestinationPages as ever_pinler_core::contract::Contract>::CONTRACT,
            operation: OperationName::from_static("read"),
            input: json!({}),
        }
    }

    fn is_given(manifest: &Manifest, question: &Question) -> bool {
        is_named(manifest, question, |name| {
            (name == "PINLER_SHELF_URL").then(|| "http://127.0.0.1:4010/api".to_owned())
        })
    }

    #[test]
    fn a_manifest_that_names_nothing_gets_nothing() {
        let silent = manifest();
        assert!(!is_given(&silent, &page()));
        assert!(!is_given(&silent, &get("https://shelf.test/list")));
        let refused = not_named(&page());
        assert_eq!(refused.code, "not_named");
        assert!(refused.person.is_some(), "a sentence for a person");
    }

    #[test]
    fn a_contract_is_given_when_the_manifest_names_it() {
        let reads_pages = manifest().uses::<dyn DestinationPages>();
        assert!(is_given(&reads_pages, &page()));
        assert!(!is_given(&reads_pages, &get("https://shelf.test/list")));
    }

    #[test]
    fn an_address_is_given_only_on_a_host_the_manifest_names() {
        let rules = vec![
            HostRule::Named("shelf.test".to_owned()),
            HostRule::Below("lists.test".to_owned()),
            HostRule::InSetting("PINLER_SHELF_URL".to_owned()),
            HostRule::ProjectSite,
        ];
        let reads = manifest().capability(Capability::Http(rules));
        for named in [
            "https://shelf.test/list",
            "https://lists.test/",
            "https://all.lists.test/a?b=c",
            "http://127.0.0.1:4010/list",
        ] {
            assert!(is_given(&reads, &get(named)), "{named}");
        }
        for other in [
            "http://shelf.test/list",
            "https://shelf.test:8443/list",
            "https://not-shelf.test/list",
            "https://shelf.test.example/list",
            "https://badlists.test/",
            "https://shelf.test@evil.test/list",
            "http://127.0.0.1:4011/list",
            "file:///etc/hosts",
            "shelf.test/list",
        ] {
            assert!(!is_given(&reads, &get(other)), "{other}");
        }
    }
}
