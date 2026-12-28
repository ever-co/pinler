// SPDX-License-Identifier: Apache-2.0
//! Calls to other servers, limited to the hosts a plugin was granted.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::HostRule;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::mail_services::{ONE_WAY_OUT, is_one};
use ever_pinler_core::name::PartId;
use ever_pinler_plugin_api::outbound::{
    AllowedHost, CallOptions, HttpRequest, HttpStream, LeadsTo, Outbound, OutboundError, Reason,
};
use url::Url;

use crate::given_secrets::GivenSecrets;

/// Who chose a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChosenBy {
    /// The operator, in the environment.
    Operator,
    /// The plugin, as the default in its manifest.
    Plugin,
    /// Somebody in the workspace.
    Workspace,
}

/// A value a rule can name.
pub(crate) struct NamedValue {
    pub(crate) value: String,
    pub(crate) by: ChosenBy,
}

impl NamedValue {
    pub(crate) fn new(value: &str, by: ChosenBy) -> Self {
        Self {
            value: value.to_owned(),
            by,
        }
    }

    /// Whether the operator opened something with it. A workspace opens nothing.
    fn opens(&self) -> bool {
        self.by == ChosenBy::Operator && self.value == "true"
    }
}

/// The hosts a plugin may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GrantedHosts {
    /// Those the plugin, the operator or the workspace names.
    named: Vec<AllowedHost>,
    /// Whether any public host is granted beside them, because the site of a project can be each of them.
    any_site: bool,
    /// Whether the operator opened the installation's own network to the sites of projects.
    private_sites: bool,
    /// The hosts a workspace chose that are not granted beside a secret of the operator, by the settings that name them.
    withheld: BTreeMap<String, String>,
}

/// Why a host is out of reach.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Refused {
    NotGranted,
    /// The workspace chose it in this setting.
    BesideOperatorsSecret(String),
    CarriesSecret,
    /// It sends mail to people, and this plugin may not.
    SendsMail,
}

impl GrantedHosts {
    /// The hosts these rules stand for. A host the workspace chose could be its own server, and the plugin would send the
    /// operator's secret there, so such a host is granted only to a plugin that holds none.
    pub(crate) fn of(
        rules: &[HostRule],
        holds_operators_secret: bool,
        value_of: impl Fn(&str) -> Option<NamedValue>,
    ) -> Self {
        let mut named = Vec::new();
        let mut withheld = BTreeMap::new();
        let mut private_sites = false;
        for rule in rules {
            match rule {
                HostRule::Named(name) => named.push(host(name, false)),
                HostRule::Below(name) => named.push(host(name, true)),
                HostRule::InSetting(setting) => {
                    let Some((name, by)) = value_of(setting).and_then(|value| host_in(&value))
                    else {
                        continue;
                    };
                    if by == ChosenBy::Workspace && holds_operators_secret {
                        withheld.insert(name, setting.clone());
                        continue;
                    }
                    named.push(AllowedHost {
                        by_operator: by == ChosenBy::Operator,
                        ..host(&name, false)
                    });
                }
                HostRule::ProjectSite => {}
                HostRule::PrivateSiteWhen(variable) => {
                    private_sites |= value_of(variable).is_some_and(|value| value.opens());
                }
            }
        }
        Self {
            named,
            any_site: rules.contains(&HostRule::ProjectSite),
            private_sites,
            withheld,
        }
    }

    /// The hosts a call may reach that starts at this one. None: any public host.
    ///
    /// A call that carries a secret reaches the named hosts alone, also when an answer leads it on, so a mistake in a
    /// plugin sends no key to a site somebody typed in. So does a call to a host of the operator: the client lets it
    /// through to a private address only when the list says whose host it is.
    fn reach(&self, name: &str, carries_secret: bool) -> Result<Option<Vec<AllowedHost>>, Refused> {
        let mut covering = self
            .named
            .iter()
            .filter(|host| host.covers(name))
            .peekable();
        if covering.peek().is_some() {
            let is_operators = covering.any(|host| host.by_operator);
            if self.any_site && !carries_secret && !is_operators {
                return Ok(self.site(name));
            }
            return Ok(Some(self.named.clone()));
        }
        if let Some(setting) = self.withheld.get(&name.to_ascii_lowercase()) {
            return Err(Refused::BesideOperatorsSecret(setting.clone()));
        }
        match (self.any_site, carries_secret) {
            (true, false) => Ok(self.site(name)),
            (true, true) => Err(Refused::CarriesSecret),
            (false, _) => Err(Refused::NotGranted),
        }
    }

    /// What a call to the site of a project may reach: any public host, or, where the operator opened the installation's
    /// own network, this host alone, wherever it is. An answer of such a site leads nowhere else.
    fn site(&self, name: &str) -> Option<Vec<AllowedHost>> {
        self.private_sites.then(|| {
            vec![AllowedHost {
                by_operator: true,
                ..host(name, false)
            }]
        })
    }
}

fn host_in(named: &NamedValue) -> Option<(String, ChosenBy)> {
    let url = Url::parse(&named.value).ok()?;
    Some((url.host_str()?.to_ascii_lowercase(), named.by))
}

fn host(name: &str, below: bool) -> AllowedHost {
    AllowedHost {
        name: name.to_ascii_lowercase(),
        below,
        by_operator: false,
    }
}

/// The guarded client as one plugin sees it. It refuses a host that was not granted, and tells the client which ones
/// were, so an answer that leads elsewhere is refused as well. It tells it the workspace too, whatever the plugin wrote.
pub(crate) struct GrantedOutbound {
    pub(crate) part: PartId,
    pub(crate) client: Arc<dyn Outbound>,
    pub(crate) hosts: GrantedHosts,
    pub(crate) secrets: GivenSecrets,
    /// Whether it may call a service that sends mail, whoever named its address.
    pub(crate) may_send_mail: bool,
    /// The workspace its calls are made for. None: the installation itself.
    pub(crate) workspace: Option<WorkspaceId>,
}

impl GrantedOutbound {
    /// The hosts this call may reach.
    fn reach(
        &self,
        host: &str,
        carries_secret: bool,
    ) -> Result<Option<Vec<AllowedHost>>, OutboundError> {
        let reach = if !self.may_send_mail && is_one(host) {
            Err(Refused::SendsMail)
        } else {
            self.hosts.reach(host, carries_secret)
        };
        reach.map_err(|why| self.refusal(host, &why))
    }

    /// The refusal for the log. It never shows a secret, also where the name of the host holds one.
    fn refusal(&self, host: &str, refused: &Refused) -> OutboundError {
        let host = if self.secrets.are_in(host.as_bytes()) {
            "a host whose name holds a secret"
        } else {
            host
        };
        let why = match refused {
            Refused::NotGranted => String::new(),
            Refused::BesideOperatorsSecret(setting) => format!(
                ": the workspace chose this host in {setting}, and the plugin holds a secret of the operator, \
                 which goes only to hosts the operator or the plugin names"
            ),
            Refused::CarriesSecret => {
                ": the request carries a secret of the plugin, and this host is granted only as the site of a project"
                    .to_owned()
            }
            Refused::SendsMail => format!(": it is a mail service. {ONE_WAY_OUT}"),
        };
        let log = format!("calls of {} to {host} were not granted{why}", self.part);
        OutboundError::new(Reason::HostNotGranted, log)
    }
}

#[async_trait]
impl Outbound for GrantedOutbound {
    async fn open(&self, mut request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let host = request.url.host_str().unwrap_or_default();
        let carries_secret = self.secrets.are_in_request(&request);
        request.options.allowed_hosts = self.reach(host, carries_secret)?;
        request.options.workspace = self.workspace;
        self.client.open(request).await
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        let carries_secret = self.secrets.are_in(name.as_bytes());
        self.reach(name, carries_secret)?;
        self.client.text_records(name).await
    }

    async fn look_up(&self, url: &Url, options: &CallOptions) -> Result<LeadsTo, OutboundError> {
        let host = url.host_str().unwrap_or_default();
        let carries_secret = self.secrets.are_in(url.as_str().as_bytes());
        let reach = self.hosts.reach(host, carries_secret);
        let options = CallOptions {
            allowed_hosts: reach.map_err(|why| self.refusal(host, &why))?,
            ..options.clone()
        };
        self.client.look_up(url, &options).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn granted(rules: &[HostRule], holds_operators_secret: bool) -> GrantedHosts {
        GrantedHosts::of(rules, holds_operators_secret, |name| {
            let (value, by) = match name {
                "PINLER_SEARCH_ORIGIN" => ("http://Search.internal:8080/api", ChosenBy::Operator),
                "origin" => ("https://api.example.com/v1", ChosenBy::Plugin),
                "site" => ("https://Blog.example.com/wp-json", ChosenBy::Workspace),
                "broken" => ("no address", ChosenBy::Workspace),
                "PINLER_OPEN" => ("true", ChosenBy::Operator),
                "PINLER_ALMOST" => ("yes", ChosenBy::Operator),
                "open" => ("true", ChosenBy::Workspace),
                _ => return None,
            };
            Some(NamedValue::new(value, by))
        })
    }

    fn setting(name: &str) -> HostRule {
        HostRule::InSetting(name.to_owned())
    }

    #[test]
    fn a_setting_grants_the_host_of_its_address() {
        let rules = [
            setting("PINLER_SEARCH_ORIGIN"),
            setting("site"),
            setting("broken"),
            setting("empty"),
        ];
        let found = granted(&rules, false).named;
        let found: Vec<(&str, bool)> = found
            .iter()
            .map(|host| (host.name.as_str(), host.by_operator))
            .collect();
        assert_eq!(
            found,
            [("search.internal", true), ("blog.example.com", false)]
        );
    }

    #[test]
    fn the_site_of_a_project_is_any_public_host() {
        let rules = [
            HostRule::Named("api.example.com".into()),
            HostRule::ProjectSite,
        ];
        assert_eq!(granted(&rules, false).reach("example.org", false), Ok(None));
        let nothing = granted(&[], false).reach("example.org", false);
        assert_eq!(nothing, Err(Refused::NotGranted));
    }

    #[test]
    fn only_the_operator_opens_the_own_network_to_the_site_of_a_project() {
        let opened_by = |name: &str| {
            let rules = [
                HostRule::Named("api.example.com".into()),
                HostRule::ProjectSite,
                HostRule::PrivateSiteWhen(name.to_owned()),
            ];
            granted(&rules, false)
        };
        let open = opened_by("PINLER_OPEN");
        for site in ["Intranet.test", "api.example.com"] {
            let alone = AllowedHost {
                by_operator: true,
                ..host(site, false)
            };
            assert_eq!(open.reach(site, false), Ok(Some(vec![alone])));
        }
        let with_a_secret = open.reach("intranet.test", true);
        assert_eq!(with_a_secret, Err(Refused::CarriesSecret));
        for name in ["PINLER_ALMOST", "open", "PINLER_NOT_SET"] {
            let closed = opened_by(name).reach("intranet.test", false);
            assert_eq!(closed, Ok(None), "{name}");
        }
    }

    #[test]
    fn the_own_network_is_no_grant_by_itself() {
        let rules = [HostRule::PrivateSiteWhen("PINLER_OPEN".to_owned())];
        let reached = granted(&rules, false).reach("intranet.test", false);
        assert_eq!(reached, Err(Refused::NotGranted));
    }

    #[test]
    fn a_call_with_a_secret_reaches_the_named_hosts_alone() {
        let rules = [
            HostRule::Named("api.example.com".into()),
            HostRule::ProjectSite,
        ];
        let hosts = granted(&rules, false);
        assert_eq!(hosts.reach("api.example.com", false), Ok(None));
        let reach = hosts.reach("api.example.com", true).expect("it is named");
        assert_eq!(reach, Some(vec![host("api.example.com", false)]));
        assert_eq!(
            hosts.reach("example.org", true),
            Err(Refused::CarriesSecret)
        );
    }

    #[test]
    fn a_host_the_workspace_chose_is_withheld_beside_a_secret_of_the_operator() {
        let mut rules = vec![
            setting("PINLER_SEARCH_ORIGIN"),
            setting("origin"),
            setting("site"),
        ];
        for site_of_the_project in [false, true] {
            if site_of_the_project {
                rules.push(HostRule::ProjectSite);
            }
            let hosts = granted(&rules, true);
            assert!(hosts.reach("search.internal", true).is_ok());
            assert!(hosts.reach("api.example.com", true).is_ok());
            let refused = hosts.reach("BLOG.example.com", false);
            let setting = "site".to_owned();
            assert_eq!(refused, Err(Refused::BesideOperatorsSecret(setting)));
            let without_secret = granted(&rules, false);
            assert!(without_secret.reach("blog.example.com", false).is_ok());
        }
    }

    #[test]
    fn a_host_the_plugin_names_itself_stays_granted_when_a_workspace_names_it_too() {
        let rules = [HostRule::Below("example.com".into()), setting("site")];
        assert!(
            granted(&rules, true)
                .reach("blog.example.com", true)
                .is_ok()
        );
    }
}
