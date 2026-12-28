// SPDX-License-Identifier: Apache-2.0
//! Connections to mail servers, limited to the servers and ports a plugin was granted.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{HostRule, TcpRule};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PartId;
use ever_pinler_plugin_api::outbound::{AllowedHost, OutboundError, Reason};
use ever_pinler_plugin_api::wire::{PlainWire, Wire, WireTarget, Wires};
use url::{Host, Url};

use crate::outbound::{ChosenBy, NamedValue};

/// A server and its ports.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Granted {
    host: AllowedHost,
    ports: Vec<u16>,
}

/// The servers a plugin may connect to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GrantedServers {
    granted: Vec<Granted>,
    /// The servers a workspace chose that are not granted beside a secret of the operator, by the settings that name them.
    withheld: BTreeMap<String, String>,
}

impl GrantedServers {
    /// The servers these rules stand for. One that the workspace chose could be its own, and the plugin would sign in there
    /// with the operator's password, so it is granted only to a plugin that holds no secret of the operator.
    pub(crate) fn of(
        rules: &[TcpRule],
        holds_operators_secret: bool,
        value_of: impl Fn(&str) -> Option<NamedValue>,
    ) -> Self {
        let mut servers = Self::default();
        for rule in rules {
            if let Some(host) = named(&rule.host) {
                servers.grant(host, &rule.ports);
            }
            let HostRule::InSetting(setting) = &rule.host else {
                continue;
            };
            let Some(chosen) = value_of(setting) else {
                continue;
            };
            let Some(name) = server_in(&chosen.value) else {
                continue;
            };
            if chosen.by == ChosenBy::Workspace && holds_operators_secret {
                servers.withheld.insert(name, setting.clone());
                continue;
            }
            let host = AllowedHost {
                name,
                below: false,
                by_operator: chosen.by == ChosenBy::Operator,
            };
            servers.grant(host, &rule.ports);
        }
        servers
    }

    fn grant(&mut self, host: AllowedHost, ports: &[u16]) {
        let ports = ports.to_vec();
        self.granted.push(Granted { host, ports });
    }

    /// What the client is told about a connection to this server and port. An error says why there is none.
    fn reach(&self, server: &str, port: u16) -> Result<Vec<AllowedHost>, String> {
        let covering = self.granted.iter().filter(|one| one.host.covers(server));
        let covering: Vec<&Granted> = covering.collect();
        let at_port = covering.iter().filter(|one| one.ports.contains(&port));
        let hosts: Vec<AllowedHost> = at_port.map(|one| one.host.clone()).collect();
        if !hosts.is_empty() {
            return Ok(hosts);
        }
        if !covering.is_empty() {
            return Err(format!(" at port {port}"));
        }
        let withheld = self.withheld.get(server);
        Err(withheld.map_or_default(|setting| {
            format!(
                ": the workspace chose this server in {setting}, and the plugin holds a secret of the operator, which \
                 goes only to servers the operator or the plugin names"
            )
        }))
    }
}

/// A server the plugin names itself.
fn named(rule: &HostRule) -> Option<AllowedHost> {
    let (name, below) = match rule {
        HostRule::Named(name) => (name, false),
        HostRule::Below(name) => (name, true),
        _ => return None,
    };
    Some(AllowedHost {
        name: name.to_ascii_lowercase(),
        below,
        by_operator: false,
    })
}

/// The server in a value: a plain name, as a person types it, or the host of a whole address, as an operator sets it.
fn server_in(value: &str) -> Option<String> {
    let plain = Host::parse(value.trim()).ok();
    if let Some(plain) = plain {
        return Some(plain.to_string());
    }
    let address = Url::parse(value).ok()?;
    let host = Host::parse(address.host_str()?).ok()?;
    Some(host.to_string())
}

/// The connections as one plugin sees them. It refuses a server that was not granted, and tells the client which ones were.
pub(crate) struct GrantedWires {
    pub(crate) part: PartId,
    pub(crate) client: Arc<dyn Wires>,
    pub(crate) servers: GrantedServers,
    /// Whether they may go to the mail servers inside the operator's network.
    pub(crate) may_go_inside: bool,
    /// The workspace they are opened for. None: the installation itself.
    pub(crate) workspace: Option<WorkspaceId>,
}

impl GrantedWires {
    /// The connection with its grant, whatever the plugin wrote there. What names no server is not repeated.
    fn granted(&self, mut to: WireTarget) -> Result<WireTarget, OutboundError> {
        let part = &self.part;
        let refused = |reason, what: &str| {
            let log = format!("connections of {part} to {what} were not granted");
            OutboundError::new(reason, log)
        };
        let server = Host::parse(&to.host).map(|host| host.to_string());
        let server = server.map_err(|_| refused(Reason::RequestNotValid, "no name of a server"))?;
        let hosts = self.servers.reach(&server, to.port);
        to.options.allowed_hosts = hosts.map_err(|why| {
            let log = format!("connections of {part} to {server} were not granted{why}");
            OutboundError::new(Reason::HostNotGranted, log)
        })?;
        to.options.may_go_inside = self.may_go_inside;
        to.options.workspace = self.workspace;
        Ok(to)
    }
}

#[async_trait]
impl Wires for GrantedWires {
    async fn open(&self, to: WireTarget) -> Result<Box<dyn Wire>, OutboundError> {
        self.client.open(self.granted(to)?).await
    }

    async fn open_plainly(&self, to: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError> {
        self.client.open_plainly(self.granted(to)?).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPERATORS: &str = "smtp://ada:made-up@Mail.internal:1025";

    fn servers(rules: &[(HostRule, &[u16])], holds_operators_secret: bool) -> GrantedServers {
        let rules = rules.iter().map(|(host, ports)| TcpRule {
            host: host.clone(),
            ports: ports.to_vec(),
        });
        let rules: Vec<TcpRule> = rules.collect();
        GrantedServers::of(&rules, holds_operators_secret, |name| {
            let (value, by) = match name {
                "PINLER_MAIL_URL" => (OPERATORS, ChosenBy::Operator),
                "host" => (" SMTP.example.com ", ChosenBy::Workspace),
                "whole" => ("https://mail.example.com:8443/x", ChosenBy::Workspace),
                "broken" => ("no server", ChosenBy::Workspace),
                _ => return None,
            };
            Some(NamedValue::new(value, by))
        })
    }

    fn setting(name: &str) -> HostRule {
        HostRule::InSetting(name.to_owned())
    }

    #[test]
    fn a_setting_grants_its_server_at_the_ports_of_the_rule() {
        let servers = servers(
            &[
                (setting("host"), &[465, 587]),
                (setting("whole"), &[465]),
                (setting("broken"), &[465]),
                (setting("empty"), &[465]),
                (HostRule::Below("example.net".into()), &[587]),
            ],
            false,
        );
        for (server, port, is_granted) in [
            ("smtp.example.com", 465, true),
            ("smtp.example.com", 587, true),
            ("smtp.example.com", 2525, false),
            ("other.smtp.example.com", 465, false),
            ("mail.example.com", 465, true),
            ("mail.example.com", 587, false),
            ("eu.example.net", 587, true),
            ("example.org", 465, false),
        ] {
            let reached = servers.reach(server, port);
            assert_eq!(reached.is_ok(), is_granted, "{server}:{port}: {reached:?}");
        }
    }

    #[test]
    fn only_a_server_of_the_operator_may_be_inside() {
        let servers = servers(
            &[
                (setting("PINLER_MAIL_URL"), &[587]),
                (setting("host"), &[587]),
            ],
            false,
        );
        let by_operator = |server| {
            let reached = servers.reach(server, 587).expect("it is granted");
            reached.iter().any(|host| host.by_operator)
        };
        assert!(by_operator("mail.internal"));
        assert!(!by_operator("smtp.example.com"));
    }

    #[test]
    fn a_server_the_workspace_chose_is_withheld_beside_a_secret_of_the_operator() {
        let rules = [
            (setting("PINLER_MAIL_URL"), &[587][..]),
            (setting("host"), &[587][..]),
        ];
        let servers = servers(&rules, true);
        assert!(servers.reach("mail.internal", 587).is_ok());
        let refused = servers.reach("smtp.example.com", 587);
        let refused = refused.expect_err("it is withheld");
        assert!(refused.contains("chose this server in host"), "{refused}");
    }
}
