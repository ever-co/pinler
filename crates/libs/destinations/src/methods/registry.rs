// SPDX-License-Identifier: Apache-2.0
//! The official registry of servers. Pinler only reads it: the person's own agent publishes, with the person's own
//! login.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, Handoff, HandoffAsked, Hearing, Method, Pause, Receipt,
    ReceiptAsked, Refused, SendAsked, Serves, Standing, Stands, Step, TargetAsked, TargetRead,
    step,
};
use serde_json::Value;

use super::{NO_LISTING, NOT_FOLLOWED, by_hand};
use crate::handoff::{agent_steps, manual_link, receipt_for};
use crate::registry::{MCP_REGISTRY_ORIGIN, mcp_listing_url, mcp_server_name};

/// The setting that points the reads at another registry, such as a stand-in in tests.
pub const REGISTRY_URL: &str = "PINLER_MCP_REGISTRY_URL";
/// The member of a version that holds what the registry itself says of it.
const OFFICIAL_META: &str = "io.modelcontextprotocol.registry/official";
const UNREACHABLE: &str = "The MCP registry could not be reached. Try again later.";
const BY_HAND: &str = "The registry takes a server from its own maker. Publish it from your agent.";

/// The way in of the registry.
#[derive(Debug, Clone)]
pub struct RegistryMethod {
    origin: String,
}

/// What the registry says of a server's newest version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Active,
    Deprecated,
    Deleted,
}

impl Status {
    /// A state it does not know counts as active.
    fn of(body: &Value) -> Self {
        let status = body
            .get("_meta")
            .and_then(|meta| meta.get(OFFICIAL_META))
            .and_then(|official| official.get("status"));
        match status.and_then(Value::as_str) {
            Some("deprecated") => Self::Deprecated,
            Some("deleted") => Self::Deleted,
            _ => Self::Active,
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Deprecated => "deprecated",
            Self::Deleted => "deleted",
        }
    }
}

impl RegistryMethod {
    /// The registry at this address. An empty one means the official registry.
    #[must_use]
    pub fn at(address: &str) -> Self {
        let chosen = if address.is_empty() {
            MCP_REGISTRY_ORIGIN
        } else {
            address
        };
        Self {
            origin: chosen.trim_end_matches('/').to_owned(),
        }
    }

    /// The state of a server's newest version, or nothing when the registry does not list it.
    fn status(&self, hearing: &mut Hearing<'_>, name: &str) -> Result<Option<Status>, Pause> {
        let official = mcp_listing_url(name);
        let path = official.strip_prefix(MCP_REGISTRY_ORIGIN);
        let url = format!("{}{}", self.origin, path.unwrap_or(&official));
        let page = match hearing.get(url) {
            Err(Pause::Failed(error)) => {
                let log = format!("{}: {}", error.code, error.log);
                let failed = CallError::retry("registry_unreachable", log);
                return Err(failed.person(UNREACHABLE).into());
            }
            other => other?,
        };
        if page.status == 404 {
            return Ok(None);
        }
        let failed = || {
            let log = format!("the registry answered {}", page.status);
            let sentence = format!("The MCP registry returned an error for {name}.");
            CallError::retry("registry_failed", log).person(sentence)
        };
        if !(200..300).contains(&page.status) {
            return Err(failed().into());
        }
        let body: Value = serde_json::from_str(&page.body).map_err(|_| failed())?;
        Ok(Some(Status::of(&body)))
    }

    /// A server the registry lists already gets its next version from its own release, never a second entry. Once the
    /// entry is approved, a listing under the product's name is the person's own publish, to be recorded.
    fn target(&self, asked: &TargetAsked) -> Result<TargetRead, Pause> {
        let mut read = TargetRead::default();
        let registry = asked.playbook.registry.as_ref();
        let is_official = registry.is_some_and(|registry| registry.api == "mcp-registry");
        let name = mcp_server_name(asked.product.repository_url.as_deref());
        if let (true, false, Some(name)) = (is_official, asked.approved, name) {
            let status = self.status(&mut Hearing::of(&asked.heard), &name)?;
            read.exists = status.is_some_and(|status| status != Status::Deleted);
        }
        Ok(read)
    }

    /// Listed while the registry names the server and has not deleted it.
    fn standing(&self, asked: &CheckAsked) -> Result<Standing, Pause> {
        if asked.receipt.kind != "listing" {
            return Ok(Standing::at(Stands::NotFollowed).note(NOT_FOLLOWED));
        }
        let registry = asked.change.registry.as_ref();
        let Some(name) = registry.map(|registry| registry.name.as_str()) else {
            return Ok(Standing::at(Stands::NotFollowed).note(NO_LISTING));
        };
        let status = self.status(&mut Hearing::of(&asked.heard), name)?;
        let url = mcp_listing_url(name);
        let reason = status.map_or("missing", Status::word);
        if status.is_some_and(|status| status != Status::Deleted) {
            return Ok(Standing::at(Stands::Listed).reason(reason).url(url));
        }
        let missing = Standing::at(Stands::Missing).reason(reason).url(url);
        Ok(missing.note(format!("The registry does not list {name} yet.")))
    }
}

#[async_trait]
impl DestinationMethod for RegistryMethod {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Serves> {
        Ok(Serves {
            serves: vec![Method::RegistryApi],
            sends: Vec::new(),
        })
    }

    async fn read_target(&self, _: &Call, asked: TargetAsked) -> Answer<Step<TargetRead>> {
        step(self.target(&asked))
    }

    async fn receipt(&self, _: &Call, asked: ReceiptAsked) -> Answer<Result<Receipt, Refused>> {
        let receipt = receipt_for(&asked.change, &asked.url, asked.site.as_deref());
        Ok(receipt.map_err(|sentence| Refused { sentence }))
    }

    async fn handoff(&self, _: &Call, asked: HandoffAsked) -> Answer<Handoff> {
        Ok(Handoff {
            steps: agent_steps(&asked.change),
            link: manual_link(&asked.change),
        })
    }

    async fn find_sent(&self, _: &Call, _: SendAsked) -> Answer<Step<Option<Receipt>>> {
        Ok(Step::Done(None))
    }

    async fn send(&self, _: &Call, _: SendAsked) -> Answer<Step<Receipt>> {
        Err(by_hand(BY_HAND))
    }

    async fn check(&self, _: &Call, asked: CheckAsked) -> Answer<Step<Standing>> {
        step(self.standing(&asked))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::write_json;
    use ever_pinler_destination_api::{Fetched, Heard, Question, Reply};
    use serde_json::json;

    use super::*;

    const ORIGIN: &str = "https://registry.example.test";

    fn path(name: &str) -> String {
        format!("/v0.1/servers/io.github.example-org%2F{name}/versions/latest")
    }

    fn page(status: u16, body: &Value) -> Reply {
        let body = body.to_string();
        write_json(&Fetched { status, body })
    }

    /// What the method makes of this answer about a server.
    fn status_of(name: &str, answer: Reply) -> Result<Option<Status>, Pause> {
        let url = format!("{ORIGIN}{}", path(name));
        let question = Question::Get { url };
        let heard = [Heard { question, answer }];
        let method = RegistryMethod::at(&format!("{ORIGIN}/"));
        let server = format!("io.github.example-org/{name}");
        method.status(&mut Hearing::of(&heard), &server)
    }

    fn sentence(refused: Result<Option<Status>, Pause>) -> Option<String> {
        match refused {
            Err(Pause::Failed(error)) => error.person,
            other => panic!("no refusal: {other:?}"),
        }
    }

    #[test]
    fn the_registry_says_whether_it_lists_a_server_with_the_old_sentences() {
        let listed = json!({ "server": { "name": "io.github.example-org/pg-bridge" } });
        let listed = status_of("pg-bridge", page(200, &listed));
        assert_eq!(listed, Ok(Some(Status::Active)));
        for (word, expected) in [
            ("deleted", Status::Deleted),
            ("deprecated", Status::Deprecated),
            ("active", Status::Active),
        ] {
            let official = json!({ "status": word });
            let body =
                json!({ "_meta": { "io.modelcontextprotocol.registry/official": official } });
            assert_eq!(
                status_of("one", page(200, &body)),
                Ok(Some(expected)),
                "{word}"
            );
        }
        let unknown = json!({ "detail": "Server not found" });
        assert_eq!(status_of("new", page(404, &unknown)), Ok(None));
        for answer in [page(500, &json!("down")), page(302, &json!("elsewhere"))] {
            let expected = "The MCP registry returned an error for io.github.example-org/broken.";
            let broken = sentence(status_of("broken", answer));
            assert_eq!(broken.as_deref(), Some(expected));
        }
        let far = Err(CallError::retry("unreachable", "timed out"));
        let expected = "The MCP registry could not be reached. Try again later.";
        assert_eq!(sentence(status_of("far", far)).as_deref(), Some(expected));
    }

    #[test]
    fn it_reads_the_official_registry_or_the_one_the_installation_names() {
        let asked_at = |address: &str| {
            let method = RegistryMethod::at(address);
            let server = "io.github.example-org/pg-bridge";
            method.status(&mut Hearing::of(&[]), server)
        };
        let asks = |origin: &str| {
            let url = format!("{origin}{}", path("pg-bridge"));
            Err(Pause::Ask(Question::Get { url }))
        };
        assert_eq!(
            asked_at(""),
            asks("https://registry.modelcontextprotocol.io")
        );
        assert_eq!(asked_at("https://registry.example.test/"), asks(ORIGIN));
    }
}
