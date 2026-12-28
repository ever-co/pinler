// SPDX-License-Identifier: Apache-2.0
//! The tools of this module for agents. A key never goes through an agent: `connect_provider` gives the link where a
//! person enters it, and `update_provider_settings` refuses a secret before anything is called.

use ever_pinler_core::access::AccessRule;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::ToolName;
use ever_pinler_module_api::LoneTool;
use ever_pinler_plugin_api::tool::{
    HandlerTurn, Member, ToolCalls, ToolHandler, ToolHints, ToolNote, ToolRefusal, ToolStep,
};
use serde_json::{Map, Value, json};

pub(crate) const UPDATE_SETTINGS: ToolName = ToolName::from_static("update_provider_settings");
const CONNECT: ToolName = ToolName::from_static("connect_provider");
const PROVIDER: &str = "providerId";
const VALUES: &str = "values";
const SETTINGS: &str = "getProviderSettings";

fn note(name: &'static str, description: &str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).description(description)
}

const fn changes() -> ToolHints {
    ToolHints::writes()
        .destructive(false)
        .idempotent(true)
        .open_world(false)
}

pub(crate) fn list_providers() -> ToolNote {
    note(
        "list_providers",
        "Discover research operations, inputs and supplier availability.",
    )
    .no_outside_text()
    .hints(ToolHints::reads())
}

pub(crate) fn get_settings() -> ToolNote {
    note("get_provider_settings", "Read whether a provider is enabled and configured, its credential fields and its non-secret values. Secret values are never returned.")
        .hints(ToolHints::reads())
}

/// Takes no secret: its handler refuses one before the operation is called.
pub(crate) fn update_settings() -> ToolNote {
    ToolNote::new(UPDATE_SETTINGS)
        .description("Enable or disable a provider, or set its non-secret values such as the selected reporting property. A null value clears it. Secret fields are refused: use connect_provider.")
        .rename(Member::body("credentials"), VALUES)
        .differs(VALUES, "The operation checks each name and value itself and refuses a wrong one with the sentence of the old API, so its schema leaves out the limits the tool shows.")
        .handler(HandlerTurn::Before)
        .hints(changes())
}

pub(crate) fn disconnect() -> ToolNote {
    note(
        "disconnect_provider",
        "Disable a provider and delete its stored credentials for this workspace.",
    )
    .hints(
        ToolHints::writes()
            .destructive(true)
            .idempotent(true)
            .open_world(false),
    )
}

pub(crate) fn check() -> ToolNote {
    note("check_provider", "Ask the service of a provider whether the keys this workspace saved work. What it says is kept and shown with the settings of the provider.")
        .hints(
            ToolHints::writes()
                .destructive(false)
                .idempotent(true)
                .open_world(true),
        )
}

/// The tool that answers with a link and calls no operation of its own.
pub(crate) fn connect_provider() -> LoneTool {
    let input = schemars::json_schema!({
        "type": "object",
        "properties": {
            "providerId": {
                "type": "string",
                "minLength": 1,
                "maxLength": 96,
                "pattern": "^[a-z0-9][a-z0-9.-]*$"
            }
        },
        "required": ["providerId"]
    });
    let note = ToolNote::new(CONNECT)
        .description("Get the workspace link where the person enters a provider key or signs in to Google. Credentials are never passed through an agent.")
        .hints(ToolHints::reads())
        .no_outside_text();
    LoneTool {
        note,
        input,
        access: AccessRule::signed_in(),
    }
}

fn provider_of(input: &Map<String, Value>) -> Map<String, Value> {
    let id = input.get(PROVIDER).cloned().unwrap_or(Value::Null);
    Map::from_iter([(PROVIDER.to_owned(), id)])
}

/// The names among these that the provider keeps as a secret, or does not know.
fn secrets_among(settings: &Value, names: &[&str]) -> Vec<String> {
    let fields = settings["credentialFields"].as_array();
    let fields: &[Value] = fields.map_or(&[], Vec::as_slice);
    let is_plain = |name: &str| {
        let field = fields.iter().find(|field| field["name"] == name);
        field.is_some_and(|field| field["secret"] == false)
    };
    let refused = names.iter().filter(|name| !is_plain(name));
    refused.map(|name| (*name).to_owned()).collect()
}

/// Refuses a secret before anything is called.
pub(crate) struct NoSecrets;

#[async_trait]
impl ToolHandler for NoSecrets {
    async fn run(
        &self,
        input: Map<String, Value>,
        calls: &dyn ToolCalls,
    ) -> Result<ToolStep, ToolRefusal> {
        let values = input.get(VALUES).and_then(Value::as_object);
        let names: Vec<&str> = values
            .into_iter()
            .flatten()
            .map(|(name, _)| name.as_str())
            .collect();
        if names.is_empty() {
            return Ok(ToolStep::Call(input));
        }
        let settings = calls.call(SETTINGS, provider_of(&input)).await?;
        let refused = secrets_among(&settings, &names);
        if refused.is_empty() {
            return Ok(ToolStep::Call(input));
        }
        let names = refused.join(", ");
        Err(ToolRefusal(format!(
            "Enter {names} in the workspace. Call connect_provider for the link."
        )))
    }
}

/// Answers with the link of the providers page, after the settings were read, so an unknown provider is refused.
pub(crate) struct ConnectProvider;

#[async_trait]
impl ToolHandler for ConnectProvider {
    async fn run(
        &self,
        input: Map<String, Value>,
        calls: &dyn ToolCalls,
    ) -> Result<ToolStep, ToolRefusal> {
        calls.call(SETTINGS, provider_of(&input)).await?;
        let id = input
            .get(PROVIDER)
            .and_then(Value::as_str)
            .unwrap_or_default();
        let url = calls.public_url().and_then(|app| {
            let page = app.join("/providers").ok();
            page.map(|mut page| {
                page.set_fragment(Some(&format!("provider-{id}")));
                page.to_string()
            })
        });
        let next = if url.is_some() {
            "Open this link to connect the provider."
        } else {
            "Open Providers in the Pinler workspace to connect it."
        };
        Ok(ToolStep::Answer(
            json!({ PROVIDER: id, "url": url, "next": next }),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use url::Url;

    use super::*;

    /// Reads the settings of one made-up provider, and nothing else.
    struct Settings {
        app: Option<Url>,
        asked: Mutex<usize>,
    }

    impl Settings {
        fn at(app: Option<&str>) -> Self {
            let app = app.map(|app| Url::parse(app).expect("an address"));
            Self {
                app,
                asked: Mutex::new(0),
            }
        }

        fn asked(&self) -> usize {
            *self.asked.lock().expect("the count")
        }
    }

    #[async_trait]
    impl ToolCalls for Settings {
        async fn call(
            &self,
            operation: &str,
            input: Map<String, Value>,
        ) -> Result<Value, ToolRefusal> {
            assert_eq!(operation, SETTINGS);
            *self.asked.lock().expect("the count") += 1;
            if input[PROVIDER] != "made-up-visits" {
                return Err(ToolRefusal("Provider was not found.".to_owned()));
            }
            Ok(json!({ "credentialFields": [
                { "name": "apiKey", "label": "API key", "secret": true },
                { "name": "siteUrl", "label": "Site", "secret": false },
            ]}))
        }

        fn public_url(&self) -> Option<&Url> {
            self.app.as_ref()
        }
    }

    fn input(value: Value) -> Map<String, Value> {
        let Value::Object(input) = value else {
            return Map::new();
        };
        input
    }

    #[tokio::test]
    async fn a_secret_never_goes_through_an_agent() {
        let calls = Settings::at(None);
        let switch = input(json!({ PROVIDER: "made-up-visits", "enabled": false }));
        let step = NoSecrets.run(switch.clone(), &calls).await;
        assert_eq!(step, Ok(ToolStep::Call(switch)));
        assert_eq!(calls.asked(), 0, "nothing to look at without values");
        let plain = input(
            json!({ PROVIDER: "made-up-visits", VALUES: { "siteUrl": "https://example.com" } }),
        );
        let step = NoSecrets.run(plain.clone(), &calls).await;
        assert_eq!(step, Ok(ToolStep::Call(plain)));
        let secret = input(
            json!({ PROVIDER: "made-up-visits", VALUES: { "apiKey": "x", "siteUrl": null } }),
        );
        let refused = NoSecrets.run(secret, &calls).await;
        let sentence = "Enter apiKey in the workspace. Call connect_provider for the link.";
        assert_eq!(refused, Err(ToolRefusal(sentence.to_owned())));
    }

    #[tokio::test]
    async fn the_link_leads_to_the_provider_on_the_providers_page() {
        let asked = input(json!({ PROVIDER: "made-up-visits" }));
        let calls = Settings::at(Some("https://pinler.example.com/app/"));
        let answer = ConnectProvider.run(asked.clone(), &calls).await;
        let link = json!({
            PROVIDER: "made-up-visits",
            "url": "https://pinler.example.com/providers#provider-made-up-visits",
            "next": "Open this link to connect the provider.",
        });
        assert_eq!(answer, Ok(ToolStep::Answer(link)));
        let answer = ConnectProvider.run(asked, &Settings::at(None)).await;
        let page = json!({
            PROVIDER: "made-up-visits",
            "url": null,
            "next": "Open Providers in the Pinler workspace to connect it.",
        });
        assert_eq!(answer, Ok(ToolStep::Answer(page)));
        let unknown = input(json!({ PROVIDER: "ever.nothing" }));
        let refused = ConnectProvider.run(unknown, &Settings::at(None)).await;
        assert_eq!(
            refused,
            Err(ToolRefusal("Provider was not found.".to_owned()))
        );
    }

    #[test]
    fn a_secret_or_an_unknown_field_is_named() {
        let settings = json!({ "credentialFields": [
            { "name": "apiKey", "label": "API key", "secret": true },
            { "name": "siteUrl", "label": "Site", "secret": false },
        ]});
        let found = secrets_among(&settings, &["siteUrl", "apiKey", "other"]);
        assert_eq!(found, ["apiKey", "other"]);
        assert_eq!(secrets_among(&settings, &["siteUrl"]), Vec::<String>::new());
    }
}
