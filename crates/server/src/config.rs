// SPDX-License-Identifier: Apache-2.0
//! The settings of a server, read once at its start.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use axum::http::HeaderName;
use ever_pinler_core::env::{ConfigError, Env, EnvVar, Source};
use ever_pinler_db::DatabaseSettings;
use ever_pinler_http::{ClassLimits, OtherOrigins, RateClass};
use ever_pinler_metrics::LogFormat;
use ever_pinler_web::Legal;
use url::Url;

use crate::local::DataFolder;
use crate::role::Roles;

/// The longest body of an operation that does not say otherwise.
const BODY_BYTES: usize = 2 * 1024 * 1024;
/// For a database with one role, which its row policies do not bind.
const ONE_ROLE: &str = "the database itself does not keep workspaces apart, only the program does: set \
    PINLER_RUNTIME_DATABASE_URL to the same database with a role that does not own the tables";
/// Nothing is reachable from another computer until the operator says so.
const LOCAL: &str = "127.0.0.1";

/// The other Ever apps the App Launcher links to: `id=address` pairs joined by commas, as every Ever app reads them.
const EVER_APP_LINKS: &str = "PINLER_EVER_APP_LINKS";

/// The ids of the Ever apps the launcher knows, in the order of the list.
const EVER_APPS: [&str; 9] = [
    "platform", "works", "teams", "gauzy", "rec", "traduora", "demand", "tech", "pinler",
];

/// What kind of installation a server is for. It chooses the defaults, and on a desktop the one owner is the only one who
/// can sign in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// For many customers, in a cluster.
    Hosted,
    /// For a company or a person, on their own server.
    SelfHost,
    /// For one person, on their computer.
    Desktop,
}

impl FromStr for Profile {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "hosted" => Ok(Self::Hosted),
            "selfhost" => Ok(Self::SelfHost),
            "desktop" => Ok(Self::Desktop),
            _ => Err("it must be hosted, selfhost or desktop"),
        }
    }
}

/// An address a server listens at, and the setting that changes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// A name or an address of this computer.
    pub host: String,
    /// The port. With 0 the system chooses one.
    pub port: u16,
    /// The setting that holds the port.
    pub setting: &'static str,
}

impl Address {
    /// Whether one listener can serve both.
    #[must_use]
    pub fn is(&self, other: &Self) -> bool {
        self.host == other.host && self.port == other.port
    }
}

/// Where a server listens. A role without its address here is not served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addresses {
    /// For the API.
    pub api: Address,
    /// For the web app.
    pub web: Address,
    /// For agents.
    pub mcp: Address,
    /// For whoever runs the server: measurements and readiness. It must not be reachable from outside.
    pub private: Option<Address>,
}

/// The addresses people and programs use, where the operator named them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublicAddresses {
    /// Of the web app. An operator who named only the address of sign-in named this one with it.
    pub web: Option<Url>,
    /// Of the API.
    pub api: Option<Url>,
    /// Of the agent tools.
    pub mcp: Option<Url>,
}

/// How the log is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogSettings {
    /// The form of a line.
    pub format: LogFormat,
    /// What is written.
    pub filter: String,
}

/// Everything a server reads from its environment.
#[derive(Debug, Clone)]
pub struct Config {
    /// The kind of parts.
    pub profile: Profile,
    /// What this server does.
    pub roles: Roles,
    /// Where it listens.
    pub listen: Addresses,
    /// Where it is reached.
    pub public: PublicAddresses,
    /// The database, where the operator named one.
    pub database: Option<DatabaseSettings>,
    /// The header in which a proxy says where a request comes from.
    pub client_address: Option<HeaderName>,
    /// The other sites whose pages may call the operations that are open to them.
    pub origins: OtherOrigins,
    /// The sites whose pages may call the tool server, each written as a browser sends it.
    pub tool_origins: Vec<String>,
    /// How often somebody may call.
    pub limits: HashMap<RateClass, ClassLimits>,
    /// The longest body of an operation that does not say otherwise.
    pub body_bytes: usize,
    /// The built web app. Absent: beside the program.
    pub web_folder: Option<PathBuf>,
    /// Where an installation on the computer of one person keeps its files.
    pub data_folder: Option<DataFolder>,
    /// What a person agrees to by signing in. The operator names these pages; nobody else can.
    pub legal: Legal,
    /// The other Ever apps the app links to, by their id. Without them it shows no launcher of the Ever apps, so an
    /// installation that somebody else runs names none of them.
    pub ever_apps: BTreeMap<String, Url>,
    /// What is passed over in the settings and why, one line for each, for the log once it runs.
    pub remarks: Vec<String>,
    /// How long a stopping server waits for what is running.
    pub stop_within: Duration,
    /// The log.
    pub log: LogSettings,
}

/// Every setting that cannot be read, so an operator corrects them in one go.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .0.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))]
pub struct ConfigProblems(pub Vec<ConfigError>);

/// Reads settings and collects what is wrong with them.
struct Reader<'a, S> {
    env: &'a Env<S>,
    problems: Vec<ConfigError>,
    remarks: Vec<String>,
}

impl<S: Source> Reader<'_, S> {
    fn take<T>(&mut self, read: Result<T, ConfigError>, instead: T) -> T {
        read.unwrap_or_else(|problem| {
            self.problems.push(problem);
            instead
        })
    }

    fn maybe<T>(&mut self, name: &str) -> Option<T>
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        let read = self.env.parse(name);
        self.take(read, None)
    }

    fn or<T>(&mut self, name: &str, default: T) -> T
    where
        T: FromStr,
        T::Err: std::fmt::Display,
    {
        self.maybe(name).unwrap_or(default)
    }

    fn port(&mut self, name: &str) -> Option<u16> {
        let port = self.maybe::<u16>(name)?;
        if port > 0 {
            return Some(port);
        }
        self.problems.push(ConfigError::Malformed {
            name: name.to_owned(),
            reason: "it must be a port from 1 to 65535".to_owned(),
        });
        None
    }

    fn url(&mut self, name: &str) -> Option<Url> {
        let read = self.env.url(name);
        self.take(read, None)
    }

    /// The address of a page the app links to. One that cannot be opened in a browser leaves the link out, as the old
    /// app did, and the server starts all the same. The settings are read before the log runs, so the reason waits in
    /// [`Config::advice`].
    fn link(&mut self, name: &str) -> Option<Url> {
        match self.env.url(name) {
            Ok(link) => link,
            Err(problem) => {
                let left_out = format!("{problem}: the app shows no link to this page");
                self.remarks.push(left_out);
                None
            }
        }
    }

    /// `PORT`, which many hosting services set.
    fn port_of_the_service(&mut self) -> Option<u16> {
        let port = EnvVar::optional("PORT", "The port of the API").kept_name();
        let read = self.env.declared(&[port]).map(|env| env.parse("PORT"));
        match read {
            Ok(Ok(port)) => port,
            Ok(Err(problem)) => {
                self.problems.push(problem);
                None
            }
            Err(problems) => {
                self.problems.extend(problems);
                None
            }
        }
    }
}

impl Config {
    /// Reads the settings. `roles` comes from the command line and wins over `PINLER_ROLES`.
    pub fn read<S: Source>(env: &Env<S>, roles: Option<Roles>) -> Result<Self, ConfigProblems> {
        let mut reader = Reader {
            env,
            problems: Vec::new(),
            remarks: Vec::new(),
        };
        let profile = reader.or("PINLER_PROFILE", Profile::SelfHost);
        let set = reader.maybe("PINLER_ROLES");
        let config = Self {
            profile,
            roles: roles.or(set).unwrap_or_else(Roles::all),
            listen: addresses(&mut reader, profile),
            public: PublicAddresses {
                web: reader
                    .url("PINLER_PUBLIC_URL")
                    .or_else(|| reader.url("PINLER_AUTH_URL")),
                api: reader.url("PINLER_API_PUBLIC_URL"),
                mcp: reader.url("PINLER_MCP_PUBLIC_URL"),
            },
            database: database(&mut reader),
            client_address: client_address(&mut reader),
            origins: other_origins(&mut reader),
            tool_origins: tool_origins(&mut reader),
            limits: limits(&mut reader, profile),
            body_bytes: BODY_BYTES,
            web_folder: reader.maybe("PINLER_WEB_DIR"),
            data_folder: data_folder(&mut reader, profile),
            legal: Legal {
                terms: reader.link("PINLER_TERMS_URL"),
                privacy: reader.link("PINLER_PRIVACY_URL"),
            },
            ever_apps: ever_apps(&mut reader),
            stop_within: Duration::from_secs(reader.or("PINLER_STOP_SECONDS", 20)),
            log: log(&mut reader, profile),
            remarks: std::mem::take(&mut reader.remarks),
        };
        if reader.problems.is_empty() {
            return Ok(config);
        }
        Err(ConfigProblems(reader.problems))
    }

    /// What whoever runs the server should know about its settings, though it starts with them, one line each.
    #[must_use]
    pub fn advice(&self) -> Vec<String> {
        let mut advice = Vec::new();
        let one_role = self
            .database
            .as_ref()
            .is_some_and(|database| database.runtime.is_none());
        if one_role {
            advice.push(ONE_ROLE.to_owned());
        }
        if self.profile == Profile::Hosted && self.client_address.is_none() {
            advice.push(NO_CLIENT_ADDRESS.to_owned());
        }
        advice.extend(self.remarks.iter().cloned());
        advice
    }
}

/// The Ever apps of [`EVER_APP_LINKS`]. A pair that names no Ever app or no http or https address is left out, and the
/// log says why.
fn ever_apps<S: Source>(reader: &mut Reader<'_, S>) -> BTreeMap<String, Url> {
    let read = reader.env.list(EVER_APP_LINKS);
    let pairs = reader.take(read, Vec::new());
    let mut links = BTreeMap::new();
    for pair in pairs {
        match ever_app(&pair) {
            Ok((id, link)) => {
                links.insert(id.to_owned(), link);
            }
            Err(reason) => {
                // Only the id: an address may carry a password.
                let id = pair
                    .split_once('=')
                    .map_or(pair.as_str(), |(id, _)| id.trim());
                let left_out =
                    format!("{EVER_APP_LINKS}: \"{id}\" {reason}: the App Launcher leaves it out");
                reader.remarks.push(left_out);
            }
        }
    }
    links
}

fn ever_app(pair: &str) -> Result<(&str, Url), &'static str> {
    let (id, address) = pair.split_once('=').ok_or("is no id=address pair")?;
    let id = id.trim();
    if !EVER_APPS.contains(&id) {
        return Err("names no Ever app");
    }
    let link = Url::parse(address.trim()).map_err(|_| "has no address")?;
    let web = matches!(link.scheme(), "http" | "https");
    let plain = link.username().is_empty() && link.password().is_none();
    if !web || !plain {
        return Err("has no plain http or https address");
    }
    Ok((id, link))
}

fn addresses<S: Source>(reader: &mut Reader<'_, S>, profile: Profile) -> Addresses {
    let web = Address {
        host: reader.or("PINLER_WEB_HOST", LOCAL.to_owned()),
        port: reader.port("PINLER_WEB_PORT").unwrap_or(4311),
        setting: "PINLER_WEB_PORT",
    };
    // On a desktop everything is at one address, so there is one port to find and one to free.
    let shared = (profile == Profile::Desktop).then(|| web.clone());
    let host = shared.as_ref().map_or(LOCAL, |web| web.host.as_str());
    let port = shared.as_ref().map(|web| web.port);
    Addresses {
        api: Address {
            host: reader.or("PINLER_API_HOST", host.to_owned()),
            port: api_port(reader, port),
            setting: "PINLER_API_PORT",
        },
        mcp: Address {
            host: reader.or("PINLER_MCP_HOST", host.to_owned()),
            port: reader.port("PINLER_MCP_PORT").or(port).unwrap_or(4312),
            setting: "PINLER_MCP_PORT",
        },
        private: private_address(reader, profile),
        web,
    }
}

fn api_port<S: Source>(reader: &mut Reader<'_, S>, shared: Option<u16>) -> u16 {
    if let Some(port) = reader.port("PINLER_API_PORT").or(shared) {
        return port;
    }
    reader.port_of_the_service().unwrap_or(4310)
}

/// In a cluster something always asks for it. Elsewhere it is there when the operator names a port.
fn private_address<S: Source>(reader: &mut Reader<'_, S>, profile: Profile) -> Option<Address> {
    let host = reader.or("PINLER_PRIVATE_HOST", LOCAL.to_owned());
    let always = (profile == Profile::Hosted).then_some(4313);
    let port = reader.port("PINLER_PRIVATE_PORT").or(always)?;
    Some(Address {
        host,
        port,
        setting: "PINLER_PRIVATE_PORT",
    })
}

/// A server in a cluster keeps nothing on its disk, so nothing is looked up there.
fn data_folder<S: Source>(reader: &mut Reader<'_, S>, profile: Profile) -> Option<DataFolder> {
    if profile != Profile::Desktop {
        return reader.maybe("PINLER_DATA_DIR").map(DataFolder::at);
    }
    let found = DataFolder::find(reader.env).map(Some);
    reader.take(found, None)
}

/// None when no address is named, which a server without modules can do without.
fn database<S: Source>(reader: &mut Reader<'_, S>) -> Option<DatabaseSettings> {
    let declared = match reader.env.declared(&DatabaseSettings::variables()) {
        Ok(declared) => declared,
        Err(problems) => {
            reader.problems.extend(problems);
            return None;
        }
    };
    match DatabaseSettings::read(&declared) {
        Ok(settings) => Some(settings),
        Err(ConfigError::Missing(_)) => None,
        Err(problem) => {
            reader.problems.push(problem);
            None
        }
    }
}

/// The new name first, then the two names that operators set today. The old server read each of those for a part of its
/// own, so names with different headers are pointed out.
fn client_address<S: Source>(reader: &mut Reader<'_, S>) -> Option<HeaderName> {
    let names = [
        "PINLER_CLIENT_IP_HEADER",
        "PINLER_AUTH_CLIENT_IP_HEADER",
        "PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER",
    ];
    let source = reader.env.source();
    let set = names.into_iter().filter_map(|name| {
        let header = source.get(name)?.trim().to_owned();
        (!header.is_empty()).then_some((name, header))
    });
    let set: Vec<(&str, String)> = set.collect();
    let (used, header) = set.first()?;
    let others = set
        .iter()
        .filter(|(_, other)| !other.eq_ignore_ascii_case(header));
    let others: Vec<&str> = others.map(|(name, _)| *name).collect();
    if !others.is_empty() {
        let others = others.join(" and ");
        reader.remarks.push(format!(
            "{used} and {others} name different headers: the address of a visitor is read from \"{header}\", the header of {used}"
        ));
    }
    reader.maybe(used)
}

/// The websites of Pinler when the operator says nothing, and no website when the operator sets it to nothing.
fn other_origins<S: Source>(reader: &mut Reader<'_, S>) -> OtherOrigins {
    let name = "PINLER_PUBLIC_TOOLS_ORIGINS";
    if reader.env.source().get(name).is_some() {
        let read = reader.env.list(name);
        return OtherOrigins::new(reader.take(read, Vec::new()));
    }
    let own = ["https://pinler.com", "https://www.pinler.com"];
    OtherOrigins::new(own.map(str::to_owned).to_vec())
}

/// Nobody when the operator names none: an agent calls from a program, which sends no origin.
fn tool_origins<S: Source>(reader: &mut Reader<'_, S>) -> Vec<String> {
    let read = reader.env.list("PINLER_MCP_ORIGINS");
    reader.take(read, Vec::new())
}

/// Behind a proxy every request comes from the address of the proxy.
const NO_CLIENT_ADDRESS: &str = "PINLER_CLIENT_IP_HEADER is not set: behind a proxy everybody who is not signed in \
     counts as one network and shares its limits. Name the header in which the proxy writes the address of a visitor";

/// How often somebody may call when the operator says nothing: each person, each key and each network where nobody is
/// signed in 1200 times a minute. Even with 30 requests for one page of the app that is a new page every one and a half
/// seconds, or an office of 40 people who open the app in the same minute before they sign in. Everybody who has the key
/// of the operator shares one count, so it holds more.
const USUAL_STANDARD: &str = "1200/60, operator_key=6000/60";
/// How often one network may try what can be guessed when the operator says nothing: twice a second. That is enough for a
/// meeting of a hundred people who open the same report, and too little to find a key of 32 characters. A password has a
/// narrower limit of its own, which all servers count together.
const USUAL_ATTEMPT: &str = "120/60";

/// The limits of a server. One person on their own computer has none, unless they ask for one.
fn limits<S: Source>(
    reader: &mut Reader<'_, S>,
    profile: Profile,
) -> HashMap<RateClass, ClassLimits> {
    let names = [
        (
            RateClass::Standard,
            "PINLER_RATE_LIMIT_STANDARD",
            USUAL_STANDARD,
        ),
        (
            RateClass::Costly,
            "PINLER_RATE_LIMIT_COSTLY",
            USUAL_STANDARD,
        ),
        (
            RateClass::Attempt,
            "PINLER_RATE_LIMIT_ATTEMPT",
            USUAL_ATTEMPT,
        ),
    ];
    let read = |(class, name, usual): (RateClass, &str, &str)| {
        let said: Option<ClassLimits> = reader.maybe(name);
        let usual = usual.parse::<ClassLimits>().ok();
        let usual = usual.filter(|_| profile != Profile::Desktop);
        let limits = match (said, usual) {
            (Some(said), Some(usual)) => said.or_usual(usual),
            (said, usual) => said.or(usual)?,
        };
        Some((class, limits))
    };
    names.into_iter().filter_map(read).collect()
}

fn log<S: Source>(reader: &mut Reader<'_, S>, profile: Profile) -> LogSettings {
    let format = match profile {
        Profile::Hosted => LogFormat::Json,
        Profile::SelfHost | Profile::Desktop => LogFormat::Text,
    };
    LogSettings {
        format: reader.or("PINLER_LOG_FORMAT", format),
        filter: reader.or("PINLER_LOG", "info".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, HeaderValue, header};

    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Result<Config, ConfigProblems> {
        let pairs = pairs.iter();
        let values: HashMap<String, String> = pairs
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Config::read(&Env::from_source(values), None)
    }

    fn ports(pairs: &[(&str, &str)]) -> (u16, u16, u16, Option<u16>) {
        let listen = read(pairs).expect("a configuration").listen;
        let private = listen.private.map(|one| one.port);
        (listen.web.port, listen.api.port, listen.mcp.port, private)
    }

    #[test]
    fn a_server_that_others_reach_has_limits_and_a_desktop_has_none() {
        let limits: fn(&str) -> ClassLimits = |text| text.parse().expect("limits");
        let usual = HashMap::from([
            (RateClass::Standard, limits("1200/60, operator_key=6000/60")),
            (RateClass::Costly, limits("1200/60, operator_key=6000/60")),
            (RateClass::Attempt, limits("120/60")),
        ]);
        let of = |pairs: &[(&str, &str)]| read(pairs).expect("a configuration").limits;
        assert_eq!(of(&[]), usual);
        assert_eq!(of(&[("PINLER_PROFILE", "hosted")]), usual);
        let desktop = [("PINLER_PROFILE", "desktop"), ("PINLER_DATA_DIR", "/data")];
        assert_eq!(of(&desktop), HashMap::new());

        let raised = of(&[
            ("PINLER_RATE_LIMIT_STANDARD", "integration_key=9000/60"),
            ("PINLER_RATE_LIMIT_ATTEMPT", "600/60"),
        ]);
        let standard = limits("1200/60, operator_key=6000/60, integration_key=9000/60");
        assert_eq!(raised[&RateClass::Standard], standard);
        assert_eq!(raised[&RateClass::Attempt], limits("600/60"));
        assert_eq!(raised[&RateClass::Costly], usual[&RateClass::Costly]);
    }

    #[test]
    fn a_hosted_server_that_cannot_tell_its_visitors_apart_says_so() {
        let says = |pairs: &[(&str, &str)]| {
            let advice = read(pairs).expect("a configuration").advice();
            advice.iter().any(|line| line == NO_CLIENT_ADDRESS)
        };
        let hosted = ("PINLER_PROFILE", "hosted");
        assert!(says(&[hosted]));
        assert!(!says(&[]));
        assert!(!says(&[hosted, ("PINLER_CLIENT_IP_HEADER", "x-real-ip")]));
    }

    #[test]
    fn without_a_setting_the_addresses_are_the_known_ones() {
        assert_eq!(ports(&[]), (4311, 4310, 4312, None));
        let hosted = ports(&[("PINLER_PROFILE", "hosted")]);
        assert_eq!(hosted, (4311, 4310, 4312, Some(4313)));
        let config = read(&[]).expect("a configuration");
        assert_eq!(config.listen.api.host, "127.0.0.1");
        assert_eq!(config.roles, Roles::all());
    }

    #[test]
    fn the_port_of_the_api_has_three_sources() {
        let service = ("PORT", "8080");
        assert_eq!(ports(&[service]).1, 8080);
        assert_eq!(ports(&[service, ("PINLER_API_PORT", "8081")]).1, 8081);
        let unused = [("PORT", "tcp"), ("PINLER_API_PORT", "8081")];
        assert_eq!(ports(&unused).1, 8081);
    }

    #[test]
    fn the_address_of_sign_in_alone_is_the_one_of_the_app() {
        let web = |pairs: &[(&str, &str)]| {
            let web = read(pairs).expect("a configuration").public.web;
            web.map(String::from)
        };
        let sign_in = ("PINLER_AUTH_URL", "https://sign-in.example.test");
        let app = ("PINLER_PUBLIC_URL", "https://app.example.test");
        assert_eq!(web(&[]), None);
        let alone = web(&[sign_in]);
        assert_eq!(alone.as_deref(), Some("https://sign-in.example.test/"));
        let both = web(&[sign_in, app]);
        assert_eq!(both.as_deref(), Some("https://app.example.test/"));
    }

    #[test]
    fn a_desktop_has_one_address() {
        let desktop = ("PINLER_PROFILE", "desktop");
        let folder = ("PINLER_DATA_DIR", "/data");
        assert_eq!(ports(&[desktop, folder]), (4311, 4311, 4311, None));
        let moved = [
            desktop,
            folder,
            ("PINLER_WEB_PORT", "5000"),
            ("PORT", "8080"),
        ];
        assert_eq!(ports(&moved), (5000, 5000, 5000, None));
    }

    #[test]
    fn everything_wrong_is_reported_at_once() {
        let refused = read(&[
            ("PINLER_PROFILE", "cloud"),
            ("PINLER_WEB_PORT", "0"),
            ("PINLER_RATE_LIMIT_COSTLY", "many"),
            ("PORT", "tcp"),
        ]);
        let problems = refused.expect_err("four problems").to_string();
        let lines: Vec<&str> = problems.lines().collect();
        assert_eq!(lines.len(), 4, "{problems}");
        assert!(problems.contains("PINLER_WEB_PORT"), "{problems}");
    }

    #[test]
    fn the_names_of_today_keep_working() {
        let config = read(&[("PINLER_AUTH_CLIENT_IP_HEADER", "X-Real-Ip")]);
        let config = config.expect("a configuration");
        assert_eq!(
            config.client_address,
            Some(HeaderName::from_static("x-real-ip"))
        );
        let both = read(&[
            ("PINLER_CLIENT_IP_HEADER", "X-Client"),
            ("PINLER_AUTH_CLIENT_IP_HEADER", "X-Real-Ip"),
        ]);
        let named = both.expect("a configuration").client_address;
        assert_eq!(named, Some(HeaderName::from_static("x-client")));
    }

    #[test]
    fn different_headers_for_the_address_of_a_visitor_are_pointed_out() {
        let new = "PINLER_CLIENT_IP_HEADER";
        let sign_in = "PINLER_AUTH_CLIENT_IP_HEADER";
        let tools = "PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER";
        let of = |pairs: &[(&str, &str)]| read(pairs).expect("a configuration");
        for fitting in [
            &[(tools, "X-Real-Ip")][..],
            &[(new, "X-Client"), (sign_in, " x-client "), (tools, " ")],
        ] {
            assert_eq!(of(fitting).advice(), Vec::<String>::new());
        }
        let old = of(&[(sign_in, "X-Real-Ip"), (tools, "CF-Connecting-IP")]);
        let used = Some(HeaderName::from_static("x-real-ip"));
        assert_eq!(old.client_address, used);
        assert_eq!(
            old.advice(),
            [
                "PINLER_AUTH_CLIENT_IP_HEADER and PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER name different headers: the address of a visitor is read from \"X-Real-Ip\", the header of PINLER_AUTH_CLIENT_IP_HEADER"
            ]
        );
        let all = of(&[
            (new, "X-Client"),
            (sign_in, "X-Real-Ip"),
            (tools, "x-real-ip"),
        ]);
        assert_eq!(all.advice().len(), 1, "one line for all of them");
    }

    #[test]
    fn the_free_tools_answer_the_websites_the_operator_names() {
        let may_read = |origins: &[(&'static str, &'static str)], origin: &'static str| {
            let config = read(origins).expect("a configuration");
            let asked = HeaderValue::from_static(origin);
            let asked = HeaderMap::from_iter([(header::ORIGIN, asked)]);
            let answer = config.origins.preflight(&asked);
            answer.headers().contains_key("access-control-allow-origin")
        };
        assert!(may_read(&[], "https://pinler.com"));
        assert!(may_read(&[], "https://www.pinler.com"));
        assert!(!may_read(&[], "https://elsewhere.example"));
        let named = [(
            "PINLER_PUBLIC_TOOLS_ORIGINS",
            "https://a.example, https://b.example",
        )];
        assert!(may_read(&named, "https://b.example"));
        assert!(!may_read(&named, "https://pinler.com"));
        let none = [("PINLER_PUBLIC_TOOLS_ORIGINS", " ")];
        assert!(!may_read(&none, "https://pinler.com"));
        let any = [("PINLER_PUBLIC_TOOLS_ORIGINS", "*")];
        assert!(may_read(&any, "https://elsewhere.example"));
    }

    #[test]
    fn the_header_of_the_free_tools_names_the_visitor() {
        let config = read(&[("PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER", "CF-Connecting-IP")]);
        let config = config.expect("a configuration");
        assert_eq!(
            config.client_address,
            Some(HeaderName::from_static("cf-connecting-ip"))
        );
    }

    #[test]
    fn the_tool_server_listens_where_the_operator_says() {
        let moved = [("PINLER_MCP_HOST", "0.0.0.0"), ("PINLER_MCP_PORT", "5312")];
        let listen = read(&moved).expect("a configuration").listen;
        assert_eq!(
            (listen.mcp.host.as_str(), listen.mcp.port),
            ("0.0.0.0", 5312)
        );
        assert_eq!(listen.api.port, 4310);
    }

    #[test]
    fn the_tool_server_trusts_the_origins_the_operator_names() {
        let none = read(&[]).expect("a configuration");
        assert_eq!(none.tool_origins, Vec::<String>::new());
        let named = (
            "PINLER_MCP_ORIGINS",
            "https://other.example.com, https://agent.example.com",
        );
        let named = read(&[named]).expect("a configuration");
        let expected = ["https://other.example.com", "https://agent.example.com"];
        assert_eq!(named.tool_origins, expected);
    }

    #[test]
    fn a_database_with_one_role_is_pointed_out() {
        let owner = ("DATABASE_URL", "postgres://owner:x@db.example.com/pinler");
        let runtime = "postgres://runtime:x@db.example.com/pinler";
        let advice = |pairs: &[(&str, &str)]| read(pairs).expect("settings").advice();
        assert_eq!(advice(&[]), Vec::<String>::new());
        let [one_role] = <[String; 1]>::try_from(advice(&[owner])).expect("a line for the log");
        assert!(one_role.contains("PINLER_RUNTIME_DATABASE_URL"));
        assert!(!one_role.contains('\n'), "{one_role}");
        let both = [owner, ("PINLER_RUNTIME_DATABASE_URL", runtime)];
        assert_eq!(advice(&both), Vec::<String>::new());
    }

    #[test]
    fn a_link_that_cannot_be_opened_is_left_out() {
        let privacy = ("PINLER_PRIVACY_URL", "http://example.com/privacy");
        for wrong in [
            "example.com/terms",
            "javascript:alert(1)",
            "mailto:legal@example.com",
            "ftp://example.com/terms",
            "https://",
        ] {
            let config = read(&[("PINLER_TERMS_URL", wrong), privacy]);
            let config = config.expect("a configuration");
            let [said] = <[String; 1]>::try_from(config.advice()).expect("one line for the log");
            assert!(said.contains("PINLER_TERMS_URL"), "{said}");
            let legal = config.legal;
            assert_eq!(legal.terms, None, "{wrong}");
            let kept = legal.privacy.map(String::from);
            assert_eq!(kept.as_deref(), Some(privacy.1), "{wrong}");
        }
        let written = read(&[("PINLER_TERMS_URL", " HTTPS://EXAMPLE.COM/Terms ")]);
        let terms = written.expect("a configuration").legal.terms;
        let terms = terms.map(String::from);
        assert_eq!(terms.as_deref(), Some("https://example.com/Terms"));
    }

    #[test]
    fn the_ever_apps_are_those_the_operator_links_to() {
        let none = read(&[]).expect("a configuration");
        assert_eq!(none.ever_apps, BTreeMap::new());
        let pairs = " platform=https://platform.example.com, works = http://works.example.com/start ,\
                     shop=https://shop.example.com,teams=ftp://teams.example.com,rec,\
                     gauzy=https://name:word@gauzy.example.com";
        let config = read(&[(EVER_APP_LINKS, pairs)]).expect("a configuration");
        let kept: Vec<_> = config
            .ever_apps
            .iter()
            .map(|(id, link)| (id.as_str(), link.as_str()))
            .collect();
        let expected = [
            ("platform", "https://platform.example.com/"),
            ("works", "http://works.example.com/start"),
        ];
        assert_eq!(kept, expected);
        let advice = config.advice();
        assert_eq!(advice.len(), 4, "{advice:?}");
        for left_out in ["\"shop\"", "\"teams\"", "\"rec\"", "\"gauzy\""] {
            assert!(
                advice.iter().any(|said| said.contains(left_out)),
                "{left_out}: {advice:?}"
            );
        }
        assert!(
            advice.iter().all(|said| !said.contains("word")),
            "{advice:?}"
        );
    }

    #[test]
    fn a_database_address_that_cannot_be_read_stops_the_start() {
        let refused = read(&[("DATABASE_URL", "mysql://x")]);
        let refused = refused.expect_err("no database of ours").to_string();
        assert!(refused.contains("DATABASE_URL"), "{refused}");
    }
}
