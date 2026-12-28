// SPDX-License-Identifier: Apache-2.0
//! The tools of this module for agents. A secret never goes through an agent: it gets a link, and a person enters the
//! secret there.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::ToolName;
use ever_pinler_module_api::PartRefusal;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{
    HandlerTurn, Member, ToolCalls, ToolHandler, ToolHints, ToolNote, ToolPolicy, ToolRefusal,
    ToolStep,
};
use serde_json::{Map, Value, json};

pub(crate) const CONNECT_PLUGIN: ToolName = ToolName::from_static("connect_plugin");
/// The page with the forms, below the address of the web app.
const PAGE: [&str; 2] = ["settings", "modules"];
const PLUGIN: &str = "pluginId";

pub(crate) fn get_me() -> ToolNote {
    note("who_am_i", "Read which workspace this credential works in, what kind of caller it is and what it may do there.")
        .no_outside_text()
        .hints(ToolHints::reads())
}

pub(crate) fn list_modules() -> ToolNote {
    note("list_modules", "List the modules of the workspace: what each one does, whether it is on, and why one cannot be switched off.")
        .no_outside_text()
        .hints(ToolHints::reads())
}

pub(crate) fn switch_module() -> ToolNote {
    note("switch_module", "Switch a module on or off for the workspace. While it is off, its pages, its operations and its background work are refused, and its data stays.")
        .no_outside_text()
        .rename(Member::path("id"), "moduleId")
        .hints(changes())
}

pub(crate) fn list_plugins() -> ToolNote {
    note("list_plugins", "List the plugins of the workspace: what each one does, whether it is on and connected, its settings, and what the last check of its account found. Secrets are never returned.")
        .hints(ToolHints::reads())
}

pub(crate) fn switch_plugin() -> ToolNote {
    note(
        "switch_plugin",
        "Switch a plugin on or off for the workspace. Its settings and its account stay.",
    )
    .rename(Member::path("id"), PLUGIN)
    .hints(changes())
}

pub(crate) fn save_settings() -> ToolNote {
    note("save_plugin_settings", "Save every setting of a plugin by the names of its fields. A setting that is missing goes back to its default. This takes no secrets: use connect_plugin.")
        .rename(Member::path("id"), PLUGIN)
        .hints(changes())
}

/// The operation takes secrets, so its tool does not call it.
pub(crate) fn connect_plugin() -> ToolNote {
    ToolNote::new(CONNECT_PLUGIN)
        .no_outside_text()
        .description("Get the workspace link where a person enters the account or the key of a plugin. Secrets are never passed through an agent.")
        .rename(Member::path("id"), PLUGIN)
        .hide(Member::body("fields"))
        .handler(HandlerTurn::Instead)
        .hints(ToolHints::reads())
}

pub(crate) fn remove_account() -> ToolNote {
    note("disconnect_plugin", "Delete the account a workspace saved for a plugin, with its secrets. The plugin stays on and cannot use that account any more.")
        .rename(Member::path("id"), PLUGIN)
        .hints(ToolHints::writes().destructive(true).idempotent(true))
}

/// An account beside the first one takes secrets too, so an agent gives the link of `connect_plugin` instead.
pub(crate) fn takes_secrets() -> ToolPolicy {
    ToolPolicy::exempt(
        "It takes secrets, which never pass through an agent: connect_plugin gives the link where a person enters them.",
    )
}

pub(crate) fn remove_more_account() -> ToolNote {
    note("disconnect_plugin_account", "Delete an account a workspace saved for a plugin beside its first one, with its secrets. What a module read with it stays.")
        .changes(of_account("Deletes the keys of this account."))
        .rename(Member::path("id"), PLUGIN)
        .hints(ToolHints::writes().destructive(true).idempotent(true))
}

pub(crate) fn list_seams() -> ToolNote {
    note("list_seams", "List what this installation runs, what fills each contract between the parts, and what does nothing and why. Only for whoever runs the installation.")
        .no_outside_text()
        .hints(ToolHints::reads())
}

/// The account of a plugin a change is about, as a person sees it when the call has to wait.
fn of_account(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_plugins"))
        .shows("Plugin", "[id=input.pluginId].title")
        .shows(
            "Account",
            "[id=input.pluginId].moreAccounts[id=input.accountId].label",
        )
}

fn note(name: &'static str, description: &str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).description(description)
}

const fn changes() -> ToolHints {
    ToolHints::writes().destructive(false).idempotent(true)
}

/// Answers with the link to the form of a plugin.
pub(crate) struct ConnectPlugin;

#[async_trait]
impl ToolHandler for ConnectPlugin {
    async fn run(
        &self,
        input: Map<String, Value>,
        calls: &dyn ToolCalls,
    ) -> Result<ToolStep, ToolRefusal> {
        let id = input.get(PLUGIN).and_then(Value::as_str);
        let id = id.unwrap_or_default();
        let plugins = calls.call("listPlugins", Map::new()).await?;
        let mut plugins = plugins.as_array().into_iter().flatten();
        let plugin = plugins.find(|plugin| plugin["id"] == id);
        let plugin = plugin.ok_or_else(|| ToolRefusal(PartRefusal::Unknown.to_string()))?;
        if plugin["accountForm"].is_null() {
            let title = plugin["title"].as_str().unwrap_or(id);
            let sentence = format!("{title} takes no account of a workspace.");
            return Err(ToolRefusal(sentence));
        }
        let url = calls.public_url().map(|app| {
            let mut page = app.clone();
            if let Ok(mut path) = page.path_segments_mut() {
                path.pop_if_empty().extend(PAGE);
            }
            page.set_fragment(Some(&format!("plugin-{id}")));
            page.to_string()
        });
        let next = if url.is_some() {
            "Ask a person to open this link and to enter the account there."
        } else {
            "Ask a person to open Modules and plugins in the settings of the workspace and to enter the account there."
        };
        Ok(ToolStep::Answer(
            json!({ PLUGIN: id, "url": url, "next": next }),
        ))
    }
}
