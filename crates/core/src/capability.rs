// SPDX-License-Identifier: Apache-2.0
//! What a plugin may do. The list is closed: a plugin can ask for nothing that is not here.
//!
//! Three gates open a capability. The manifest declares it, the operator grants it, and an owner of the workspace
//! switches the plugin on. It is enforced where the plugin asks for the thing, in the host handle.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::name::EventType;

/// An address a plugin may call.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostRule {
    /// This host name, and no other.
    Named(String),
    /// This domain and every name below it.
    Below(String),
    /// The host of the address in this setting, credential field or environment variable.
    InSetting(String),
    /// The site of the project the call is about.
    ProjectSite,
    /// That site on the installation's own network too, while the operator sets this environment variable to `true`.
    PrivateSiteWhen(String),
}

/// Servers a plugin may open a connection to that carries no HTTP, and the ports it may use there.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TcpRule {
    /// The server.
    pub host: HostRule,
    /// The ports, at least one.
    pub ports: Vec<u16>,
}

/// One thing a plugin asks for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", content = "for")]
pub enum Capability {
    /// Call these hosts over HTTP, through the guarded client.
    #[serde(rename = "net.http")]
    Http(Vec<HostRule>),
    /// Open encrypted connections to these servers, for a language that is no HTTP. Only a plugin of the build gets this.
    #[serde(rename = "net.tcp")]
    Tcp(Vec<TcpRule>),
    /// Read these secrets: credential fields of its own, or secret variables it declares.
    #[serde(rename = "secrets.read")]
    Secrets(Vec<String>),
    /// Be told of these events.
    #[serde(rename = "events.subscribe")]
    Subscribe(Vec<EventType>),
    /// Publish these events.
    #[serde(rename = "events.publish")]
    Publish(Vec<EventType>),
    /// Read these kinds of workspace data.
    #[serde(rename = "data.read")]
    ReadData(Vec<String>),
    /// Change these kinds of workspace data.
    #[serde(rename = "data.write")]
    WriteData(Vec<String>),
    /// Ask a model.
    #[serde(rename = "model.call")]
    Model,
    /// Send mail.
    #[serde(rename = "mail.send")]
    Mail,
    /// Keep small values of its own.
    #[serde(rename = "store")]
    KeyValue,
    /// Write files into the folder this setting names.
    #[serde(rename = "files.write")]
    Folder(String),
}

impl Capability {
    /// The name of the capability, without what it is for.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Http(_) => "net.http",
            Self::Tcp(_) => "net.tcp",
            Self::Secrets(_) => "secrets.read",
            Self::Subscribe(_) => "events.subscribe",
            Self::Publish(_) => "events.publish",
            Self::ReadData(_) => "data.read",
            Self::WriteData(_) => "data.write",
            Self::Model => "model.call",
            Self::Mail => "mail.send",
            Self::KeyValue => "store",
            Self::Folder(_) => "files.write",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capability_reads_the_same_in_a_manifest() {
        let asked = Capability::Http(vec![
            HostRule::Named("api.example.com".into()),
            HostRule::ProjectSite,
        ]);
        let json = serde_json::to_value(&asked).expect("a capability");
        assert_eq!(
            json,
            serde_json::json!({ "name": "net.http", "for": [{ "named": "api.example.com" }, "project_site"] })
        );
        assert_eq!(json["name"], asked.name());
        let back: Capability = serde_json::from_value(json).expect("the same capability");
        assert_eq!(back, asked);
    }

    #[test]
    fn a_connection_names_its_server_and_its_ports() {
        let asked = Capability::Tcp(vec![TcpRule {
            host: HostRule::InSetting("host".into()),
            ports: vec![465, 587],
        }]);
        let json = serde_json::to_value(&asked).expect("a capability");
        let rule = serde_json::json!({ "host": { "in_setting": "host" }, "ports": [465, 587] });
        assert_eq!(
            json,
            serde_json::json!({ "name": "net.tcp", "for": [rule] })
        );
        assert_eq!(json["name"], asked.name());
        let back: Capability = serde_json::from_value(json).expect("the same capability");
        assert_eq!(back, asked);
    }

    #[test]
    fn an_unknown_capability_is_refused() {
        let read: Result<Capability, _> =
            serde_json::from_value(serde_json::json!({ "name": "db.connect" }));
        assert!(read.is_err());
    }
}
