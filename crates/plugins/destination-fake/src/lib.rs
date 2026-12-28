// SPDX-License-Identifier: Apache-2.0
//! A way into one made-up destination, the shelf, for tests. What it serves, what it sends and what it tells a person
//! to do stands in a file. Everything else it asks: the pages of the shelf by their address, and `source.control@1` for
//! the pull request it opens. The plugin carries the fake mark.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, Fetched, Handoff, HandoffAsked, Hearing, Method, Pause, Receipt,
    ReceiptAsked, Refused, SendAsked, Serves, Standing, Stands, Step, TargetAsked, TargetFile,
    TargetRead, step,
};
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::{Capability, HostRule, Version};
use ever_pinler_source_control_api::{OpenPull, SourceControl, ThreadRef};
use serde::Deserialize;

/// The file of the built-in fake.
pub const SHELF: &str = include_str!("../fixtures/shelf.json");
/// The host of the shelf.
const HOST: &str = "shelf.test";

/// What the file says.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shelf {
    /// The site of the shelf.
    pub site: String,
    /// The ways in it knows.
    pub serves: Vec<Method>,
    /// Those it sends.
    pub sends: Vec<Method>,
    /// What a person's agent does.
    pub steps: Vec<String>,
}

impl Shelf {
    /// The shelf of the crate's own file.
    ///
    /// # Errors
    ///
    /// What is wrong with the file.
    pub fn built_in() -> Result<Self, String> {
        Self::from_file(SHELF)
    }

    /// The shelf of a file.
    ///
    /// # Errors
    ///
    /// What is wrong with the file.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let shelf: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if shelf.serves.is_empty() {
            return Err("the file serves nothing".to_owned());
        }
        Ok(shelf)
    }

    fn page(&self, path: &str) -> String {
        format!("{}/{path}", self.site)
    }

    /// The list of the shelf: what stands on it.
    fn target(&self, asked: &TargetAsked) -> Result<TargetRead, Pause> {
        let list = Hearing::of(&asked.heard).get(self.page("list"))?;
        let Some(content) = text(list)? else {
            return Ok(TargetRead::default());
        };
        Ok(TargetRead {
            exists: content.contains(&asked.product.name),
            file: Some(TargetFile {
                branch: "main".to_owned(),
                sha: "shelf-1".to_owned(),
                content,
            }),
            ..TargetRead::default()
        })
    }

    fn sent(&self, asked: &SendAsked) -> Result<Option<Receipt>, Pause> {
        let page = self.page(&format!("sent/{}", asked.branch));
        let number = text(Hearing::of(&asked.heard).get(page)?)?;
        let number = number.and_then(|number| number.trim().parse().ok());
        Ok(number.map(|number| self.entry(number)))
    }

    fn send_now(&self, asked: &SendAsked) -> Result<Receipt, Pause> {
        let change = &asked.change;
        let (true, Some(repository), Some(words), Some(base)) = (
            self.sends.contains(&change.method),
            &change.repository,
            &change.pull_request,
            &change.base,
        ) else {
            let refused = CallError::permanent("not_sent", "the shelf sends pull requests");
            return Err(refused.person("The shelf takes this entry by hand.").into());
        };
        let pull = OpenPull {
            repository: repository.clone(),
            title: words.title.clone(),
            body: words.body.clone(),
            head: format!("{}:{}", asked.login, asked.branch),
            base: base.branch.clone(),
            from_fork: true,
        };
        let mut hearing = Hearing::of(&asked.heard);
        let opened: ThreadRef = hearing.call::<dyn SourceControl, _, _>("open-pull", &pull)?;
        Ok(self.entry(opened.number))
    }

    fn entry(&self, number: u64) -> Receipt {
        Receipt {
            kind: "listing".to_owned(),
            url: self.page(&format!("entries/{number}")),
            number: Some(number),
        }
    }
}

/// Where an entry stands: the shelf shows it, or does not yet.
fn standing(asked: &CheckAsked) -> Result<Standing, Pause> {
    let Some(product) = &asked.product else {
        let nobody = Standing::at(Stands::NotFollowed);
        return Ok(nobody.note("The shelf needs the name of the product."));
    };
    let url = &asked.receipt.url;
    let Some(page) = text(Hearing::of(&asked.heard).get(url)?)? else {
        let missing = Standing::at(Stands::Missing).reason("missing").url(url);
        return Ok(missing.note("The shelf does not show the entry yet."));
    };
    if page.contains(&product.name) {
        return Ok(Standing::at(Stands::Listed).reason("shown").url(url));
    }
    let sentence = format!("The shelf does not mention {}.", product.name);
    Ok(Standing::at(Stands::Unknown).note(sentence))
}

/// The text of a page of the shelf, or nothing where there is none.
fn text(page: Fetched) -> Result<Option<String>, CallError> {
    match page.status {
        200 => Ok(Some(page.body)),
        404 => Ok(None),
        status => {
            let closed = CallError::retry("shelf_closed", format!("the shelf answered {status}"));
            Err(closed.person("The shelf could not be read. Try again later."))
        }
    }
}

#[async_trait]
impl DestinationMethod for Shelf {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Serves> {
        Ok(Serves {
            serves: self.serves.clone(),
            sends: self.sends.clone(),
        })
    }

    async fn read_target(&self, _: &Call, asked: TargetAsked) -> Answer<Step<TargetRead>> {
        step(self.target(&asked))
    }

    async fn receipt(&self, _: &Call, asked: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        let entries = self.page("entries/");
        let number = asked.url.strip_prefix(&entries);
        let number = number.and_then(|number| number.parse().ok());
        let refused = || Refused {
            sentence: format!("Give the address of the entry on the shelf, such as {entries}12."),
        };
        Ok(number.map(|number| self.entry(number)).ok_or_else(refused))
    }

    async fn handoff(&self, _: &Call, _: HandoffAsked) -> Answer<Handoff> {
        Ok(Handoff {
            steps: self.steps.clone(),
            link: Some(self.page("new")),
        })
    }

    async fn find_sent(&self, _: &Call, asked: SendAsked) -> Answer<Step<Option<Receipt>>> {
        step(self.sent(&asked))
    }

    async fn send(&self, _: &Call, asked: SendAsked) -> Answer<Step<Receipt>> {
        step(self.send_now(&asked))
    }

    async fn check(&self, _: &Call, asked: CheckAsked) -> Answer<Step<Standing>> {
        step(standing(&asked))
    }
}

/// The plugin.
#[derive(Debug, Clone)]
pub struct DestinationFake(pub Shelf);

impl Plugin for DestinationFake {
    fn manifest(&self) -> Manifest {
        let methods = self.0.serves.iter();
        let offers =
            methods.map(|method| Offer::new(method.as_str(), "Puts an entry on the shelf."));
        Manifest::plugin(
            PluginId::from_static("ever.destination.fake"),
            "Made-up shelf",
            "A way into one made-up destination, for tests.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn DestinationMethod>(offers.collect())
        .uses::<dyn SourceControl>()
        .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let fake = self.0.clone();
        registrar.provide::<dyn DestinationMethod>(move |_| Ok(Arc::new(fake.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        let plugin = DestinationFake(Shelf::built_in().expect("the file of the crate"));
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }

    #[test]
    fn a_file_that_serves_nothing_is_refused() {
        let file = r#"{ "site": "https://shelf.test", "serves": [], "sends": [], "steps": [] }"#;
        let refused = Shelf::from_file(file).expect_err("nothing served");
        assert_eq!(refused, "the file serves nothing");
    }
}
