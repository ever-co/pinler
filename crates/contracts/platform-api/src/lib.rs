// SPDX-License-Identifier: Apache-2.0
//! What the module `platform` tells others: which parts of a workspace were switched, set and connected.

use ever_pinler_core::name::{EventType, ModuleId, PluginId};
use ever_pinler_events_api::{Audience, Event};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A module was switched on or off for a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSwitched {
    /// The module.
    #[schemars(with = "String", extend("x-public" = "the ids of modules are in the documentation"))]
    pub module: ModuleId,
    /// Whether it is on now.
    pub on: bool,
}

impl Event for ModuleSwitched {
    const TYPE: EventType = EventType::from_static("platform.module.switched.v1");
    const DESCRIPTION: &'static str = "An owner switched a module on or off for the workspace.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        None
    }
}

/// What was changed about a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PluginChange {
    /// It is on now.
    SwitchedOn,
    /// It is off now.
    SwitchedOff,
    /// It has other settings.
    SettingsSaved,
    /// Its account has other values.
    AccountSaved,
    /// Its account is gone.
    AccountRemoved,
}

impl PluginChange {
    /// A switch to this state.
    #[must_use]
    pub const fn switched(on: bool) -> Self {
        if on {
            Self::SwitchedOn
        } else {
            Self::SwitchedOff
        }
    }
}

/// A plugin was switched, set or connected for a workspace. The event never says with which values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginConfigured {
    /// The plugin.
    #[schemars(with = "String", extend("x-public" = "the ids of plugins are in the documentation"))]
    pub plugin: PluginId,
    /// What was changed.
    pub change: PluginChange,
}

impl Event for PluginConfigured {
    const TYPE: EventType = EventType::from_static("platform.plugin.configured.v1");
    const DESCRIPTION: &'static str =
        "An owner switched a plugin, saved its settings or changed its account.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        None
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_events_hold_nothing_about_a_person() {
        for event in [
            EventDecl::of::<ModuleSwitched>(),
            EventDecl::of::<PluginConfigured>(),
        ] {
            assert_eq!(personal_data(&event), Vec::<String>::new());
        }
    }

    #[test]
    fn the_events_keep_their_form() {
        let switched = ModuleSwitched {
            module: ModuleId::from_static("research"),
            on: false,
        };
        let written = serde_json::to_value(&switched).expect("an event");
        assert_eq!(written, json!({ "module": "research", "on": false }));
        let configured = PluginConfigured {
            plugin: PluginId::from_static("ever.mail.smtp"),
            change: PluginChange::AccountSaved,
        };
        let written = serde_json::to_value(&configured).expect("an event");
        let form = json!({ "plugin": "ever.mail.smtp", "change": "account_saved" });
        assert_eq!(written, form);
    }
}
