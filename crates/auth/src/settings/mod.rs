// SPDX-License-Identifier: Apache-2.0
//! The settings of sign-in, read once at start: the operator's keys, the address and secret of sign-in, the workspaces
//! bound to people, the demo, the limits of visitors and which sign-in methods count. A setting that makes no sense
//! stops the start with the old sentence behind the name of its setting. No value is ever shown.
//!
//! The checks run in the order of the old server, because an operator with two wrong settings reads the first one:
//! the demo, then sign-in, then visitors, then the operator's keys.

mod address;
mod demo;
mod old_reading;
mod variables;

use std::fmt;

use ever_pinler_core::env::Source;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::secret::Secret;
use serde_json::Value;
use url::Url;

pub use demo::{DEMO_ROLES, DemoRole};
pub use variables::variables;

use old_reading::{length, number, object_members, whole_number};

use crate::credential::has_key_form;

const API_KEYS: &str = "PINLER_API_KEYS";
const AUTH_URL: &str = "PINLER_AUTH_URL";
const PUBLIC_URL: &str = "PINLER_PUBLIC_URL";
const AUTH_SECRET: &str = "PINLER_AUTH_SECRET";
const EVER_ID_ISSUER: &str = "PINLER_EVER_ID_ISSUER";
const EVER_ID_CLIENT_ID: &str = "PINLER_EVER_ID_CLIENT_ID";
const EVER_ID_CLIENT_SECRET: &str = "PINLER_EVER_ID_CLIENT_SECRET";
const SMTP_URL: &str = "PINLER_AUTH_SMTP_URL";
const EMAIL_FROM: &str = "PINLER_AUTH_EMAIL_FROM";
const EMAIL_PASSWORD: &str = "PINLER_AUTH_EMAIL_PASSWORD";
const MAGIC_LINK: &str = "PINLER_AUTH_MAGIC_LINK";
const BINDINGS: &str = "PINLER_AUTH_WORKSPACE_BINDINGS";
const RELAY_SECRET: &str = "PINLER_AUTH_RELAY_SECRET";
const DEMO: &str = "PINLER_DEMO";
const DEMO_SECRET: &str = "PINLER_DEMO_SECRET";
const DEMO_RESET_HOURS: &str = "PINLER_DEMO_RESET_HOURS";
const DEMO_SIGN_UP_URL: &str = "PINLER_DEMO_SIGN_UP_URL";
const PROOF_BITS: &str = "PINLER_ANONYMOUS_PROOF_BITS";
const DAILY_LIMIT: &str = "PINLER_ANONYMOUS_DAILY_LIMIT";
const WEB_SESSION_SECRET: &str = "PINLER_WEB_SESSION_SECRET";

const OPERATOR_KEYS_MISSING: &str =
    "Configure PINLER_API_KEYS with tenant names and distinct bearer credentials.";
const OPERATOR_KEYS_INVALID: &str =
    "PINLER_API_KEYS contains an invalid tenant, duplicate credential or invalid token length.";
const OPERATOR_KEY_OF_DEMO: &str = "PINLER_API_KEYS reuses a demo role key.";
const NO_ORIGIN: &str = "Identity URLs require an HTTPS origin or a local development origin.";
const SIGN_IN_HALF_SET: &str =
    "Set the public Pinler auth origin and a dedicated signing secret of at least 32 characters.";
const BINDINGS_INVALID: &str = "Invalid browser workspace bindings.";
const BINDING_INVALID: &str = "Invalid browser workspace binding.";
const DEMO_SECRET_SHORT: &str =
    "Set PINLER_DEMO_SECRET to a random secret of at least 32 characters.";
const DEMO_HOURS_INVALID: &str =
    "Set PINLER_DEMO_RESET_HOURS to a whole number of hours from 1 to 720.";
const PROOF_BITS_INVALID: &str = "Invalid PINLER_ANONYMOUS_PROOF_BITS.";
const DAILY_LIMIT_INVALID: &str = "Invalid PINLER_ANONYMOUS_DAILY_LIMIT.";
const WEB_SESSION_SECRET_SHORT: &str =
    "Set PINLER_WEB_SESSION_SECRET to a random secret of at least 32 characters.";

const RELAY_NOT_NEEDED: &str =
    "PINLER_AUTH_RELAY_SECRET is no longer needed: one server answers the app and the API.";
const ADDRESSES_DIFFER: &str =
    "PINLER_AUTH_URL and PINLER_PUBLIC_URL name different addresses: sign-in uses PINLER_AUTH_URL.";

/// Where a person makes an account when the operator named no other place.
const SIGN_UP_URL: &str = "https://app.pinler.com/account/sign-in?mode=signup";

/// The shortest secret the server takes.
const SHORTEST_SECRET: usize = 32;

/// What kind of installation starts. Two rules differ between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    /// For many customers.
    Hosted,
    /// On the server of a company or a person.
    SelfHosted,
    /// On the computer of one person.
    Desktop,
    /// A development build, which takes what a developer has on their computer.
    Development,
}

impl Installation {
    /// Whether a sign-in address may be plain http on this computer.
    const fn takes_local_http(self) -> bool {
        !matches!(self, Self::Hosted)
    }

    /// Whether the secret of the sessions of a key must be set. Elsewhere a random one is made at start.
    const fn needs_web_session_secret(self) -> bool {
        matches!(self, Self::Hosted | Self::SelfHosted)
    }
}

/// A setting that stops the start: its name and the sentence an operator reads. Never its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartRefusal {
    /// The setting to correct.
    pub setting: &'static str,
    /// What is wrong with it, in the words of the old server.
    pub sentence: &'static str,
}

impl fmt::Display for StartRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.setting, self.sentence)
    }
}

impl std::error::Error for StartRefusal {}

const fn refusal(setting: &'static str, sentence: &'static str) -> StartRefusal {
    StartRefusal { setting, sentence }
}

/// A provider of social sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocialProvider {
    /// Google.
    Google,
    /// GitHub.
    Github,
    /// Facebook.
    Facebook,
    /// LinkedIn.
    Linkedin,
}

impl SocialProvider {
    /// Every one, in the order of the sign-in page.
    pub const ALL: [Self; 4] = [Self::Google, Self::Github, Self::Facebook, Self::Linkedin];

    /// Its id, as the settings and the sign-in page write it.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::Github => "github",
            Self::Facebook => "facebook",
            Self::Linkedin => "linkedin",
        }
    }

    /// The settings of its client: id and secret.
    fn settings(self) -> [String; 2] {
        let prefix = format!("PINLER_AUTH_{}", self.id().to_ascii_uppercase());
        [
            format!("{prefix}_CLIENT_ID"),
            format!("{prefix}_CLIENT_SECRET"),
        ]
    }
}

/// The ways a person can sign in. A method counts when all of its settings are there; anything half set counts as not
/// there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignInMethods {
    /// Ever ID: issuer, client id and client secret.
    pub ever_id: bool,
    /// A password, by mail: mail server and sender, unless `PINLER_AUTH_EMAIL_PASSWORD` is `false`.
    pub email_password: bool,
    /// A link by mail: mail server and sender, unless `PINLER_AUTH_MAGIC_LINK` is `false`.
    pub magic_link: bool,
    /// The social providers whose client id and secret are both set.
    pub social: Vec<SocialProvider>,
}

impl SignInMethods {
    /// Whether people can sign in at all.
    #[must_use]
    pub fn any(&self) -> bool {
        self.ever_id || self.email_password || self.magic_link || !self.social.is_empty()
    }
}

/// A key the operator set for one workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorKey {
    /// The workspace it opens.
    pub workspace: WorkspaceName,
    /// The key.
    pub key: Secret,
}

/// A person whose own workspace the operator named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The id of the person.
    pub person: String,
    /// Their own workspace.
    pub workspace: WorkspaceName,
}

/// The public demo, when it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoSettings {
    /// What its role keys are derived from.
    pub secret: Secret,
    /// The hours between two resets of its data.
    pub reset_hours: u32,
    /// The https address where a person who tried the demo makes an account of their own.
    pub sign_up_url: String,
}

impl DemoSettings {
    /// The key of each role.
    pub fn role_keys(&self) -> impl Iterator<Item = (&'static DemoRole, Secret)> + '_ {
        let keyed = |role: &'static DemoRole| Some((role, demo::role_key(&self.secret, role.id)?));
        DEMO_ROLES.iter().filter_map(keyed)
    }
}

/// What a visitor without an account may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisitorLimits {
    /// The leading zero bits of the proof of work a start without an account asks for.
    pub proof_bits: u32,
    /// How many starts without an account a day allows.
    pub daily_limit: u32,
}

/// Everything the server reads at start about who may sign in and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthSettings {
    /// The keys of `PINLER_API_KEYS`, in their order.
    pub operator_keys: Vec<OperatorKey>,
    /// The origin of every sign-in address: `PINLER_AUTH_URL`, or else `PINLER_PUBLIC_URL`.
    pub address: Option<Url>,
    /// The origin of the Ever ID issuer.
    pub ever_id_issuer: Option<Url>,
    /// How people can sign in.
    pub methods: SignInMethods,
    /// What the keys of sign-in are derived from.
    pub secret: Option<Secret>,
    /// People whose own workspace the operator named.
    pub bindings: Vec<Binding>,
    /// The public demo.
    pub demo: Option<DemoSettings>,
    /// What a visitor may do.
    pub visitors: VisitorLimits,
    /// Lines for the operator about settings that work but are worth a look.
    pub notes: Vec<&'static str>,
}

impl AuthSettings {
    /// Reads the settings, in the order of the old server.
    pub fn read(source: &impl Source, installation: Installation) -> Result<Self, StartRefusal> {
        let demo = read_demo(source)?;
        let sign_in = read_sign_in(source, installation)?;
        let visitors = VisitorLimits {
            proof_bits: visitor_number(source, PROOF_BITS, 16, (1, 24), PROOF_BITS_INVALID)?,
            daily_limit: visitor_number(
                source,
                DAILY_LIMIT,
                200,
                (0, 100_000),
                DAILY_LIMIT_INVALID,
            )?,
        };
        let others_sign_in = sign_in.methods.any() || demo.is_some();
        let operator_keys = read_operator_keys(source, others_sign_in, demo.as_ref())?;
        Ok(Self {
            operator_keys,
            notes: notes(source, sign_in.address.as_ref()),
            address: sign_in.address,
            ever_id_issuer: sign_in.ever_id_issuer,
            methods: sign_in.methods,
            secret: sign_in.secret,
            bindings: sign_in.bindings,
            demo,
            visitors,
        })
    }

    /// The workspaces the settings name, each once: those of the operator's keys and of the bindings, then the three of
    /// the demo when it is on. The server makes sure each exists at start. Nothing here removes one, so a name that
    /// leaves the settings keeps its workspace and its data.
    #[must_use]
    pub fn named_workspaces(&self) -> Vec<NamedWorkspace> {
        let keyed = self.operator_keys.iter().map(|key| &key.workspace);
        let bound = self.bindings.iter().map(|binding| &binding.workspace);
        let of_operator = keyed
            .chain(bound)
            .map(|name| (name, WorkspaceKind::Operator));
        let roles = self.demo.iter().flat_map(|_| DEMO_ROLES.iter());
        let of_demo = roles.map(|role| (&role.workspace, WorkspaceKind::Demo));
        let mut named: Vec<NamedWorkspace> = Vec::new();
        for (name, kind) in of_operator.chain(of_demo) {
            let known = named.iter().any(|one| &one.name == name);
            if !known {
                named.push(NamedWorkspace {
                    name: name.clone(),
                    kind,
                });
            }
        }
        named
    }
}

/// A workspace named in the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedWorkspace {
    /// Its name.
    pub name: WorkspaceName,
    /// `Operator` for a name of the operator, `Demo` for a role of the demo.
    pub kind: WorkspaceKind,
}

/// The secret that seals the session of a key in a browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebSessionKey {
    /// `PINLER_WEB_SESSION_SECRET`.
    Configured(Secret),
    /// None was set where none is needed: a random one is made at start, and such sessions end with a restart.
    Random,
}

impl WebSessionKey {
    /// Reads `PINLER_WEB_SESSION_SECRET`. A short one is refused everywhere, a missing one where it is needed.
    pub fn read(source: &impl Source, installation: Installation) -> Result<Self, StartRefusal> {
        let short = refusal(WEB_SESSION_SECRET, WEB_SESSION_SECRET_SHORT);
        let Some(secret) = set(source, WEB_SESSION_SECRET) else {
            if installation.needs_web_session_secret() {
                return Err(short);
            }
            return Ok(Self::Random);
        };
        if length(&secret) < SHORTEST_SECRET {
            return Err(short);
        }
        Ok(Self::Configured(Secret::new(secret)))
    }
}

/// A setting with a value, the way the old server tested one: an empty text counts as not set.
fn set(source: &impl Source, name: &str) -> Option<String> {
    source.get(name).filter(|value| !value.is_empty())
}

fn read_demo(source: &impl Source) -> Result<Option<DemoSettings>, StartRefusal> {
    // Only this spelling switches it on, as before.
    if source.get(DEMO).as_deref() != Some("true") {
        return Ok(None);
    }
    let secret = source
        .get(DEMO_SECRET)
        .filter(|secret| length(secret) >= SHORTEST_SECRET);
    let secret = secret.ok_or(refusal(DEMO_SECRET, DEMO_SECRET_SHORT))?;
    // An empty number of hours is 0, and refused, as before.
    let hours = source
        .get(DEMO_RESET_HOURS)
        .unwrap_or_else(|| "24".to_owned());
    let hours = number(&hours).and_then(|hours| whole_number(hours, 1, 720));
    let reset_hours = hours.ok_or(refusal(DEMO_RESET_HOURS, DEMO_HOURS_INVALID))?;
    Ok(Some(DemoSettings {
        secret: Secret::new(secret),
        reset_hours,
        sign_up_url: sign_up_url(source),
    }))
}

/// Any address that is no https address counts as not set, as before.
fn sign_up_url(source: &impl Source) -> String {
    let is_encrypted = |text: &String| Url::parse(text).is_ok_and(|url| url.scheme() == "https");
    let own = source.get(DEMO_SIGN_UP_URL).filter(is_encrypted);
    own.unwrap_or_else(|| SIGN_UP_URL.to_owned())
}

struct SignIn {
    address: Option<Url>,
    ever_id_issuer: Option<Url>,
    methods: SignInMethods,
    secret: Option<Secret>,
    bindings: Vec<Binding>,
}

fn read_sign_in(source: &impl Source, installation: Installation) -> Result<SignIn, StartRefusal> {
    let local_http = installation.takes_local_http();
    let named = checked_origin(source, AUTH_URL, local_http)?;
    let ever_id_issuer = checked_origin(source, EVER_ID_ISSUER, local_http)?;
    let address = named.or_else(|| public_origin(source, local_http));
    let methods = methods(source, ever_id_issuer.is_some());
    let secret = set(source, AUTH_SECRET).filter(|secret| length(secret) >= SHORTEST_SECRET);
    let half_set = address.is_none() || secret.is_none();
    if methods.any() && half_set {
        let setting = if address.is_none() {
            AUTH_URL
        } else {
            AUTH_SECRET
        };
        return Err(refusal(setting, SIGN_IN_HALF_SET));
    }
    Ok(SignIn {
        address,
        ever_id_issuer,
        methods,
        secret: secret.map(Secret::new),
        bindings: read_bindings(source)?,
    })
}

/// The origin a setting names. A setting that is there and names no origin stops the start, also when no sign-in
/// method needs it, as before.
fn checked_origin(
    source: &impl Source,
    name: &'static str,
    local_http: bool,
) -> Result<Option<Url>, StartRefusal> {
    let Some(text) = set(source, name) else {
        return Ok(None);
    };
    let origin = address::origin(&text, local_http);
    origin.map(Some).ok_or(refusal(name, NO_ORIGIN))
}

/// The public address stands in for a missing sign-in address when it is an origin by the same rule.
fn public_origin(source: &impl Source, local_http: bool) -> Option<Url> {
    let text = set(source, PUBLIC_URL)?;
    address::origin(&text, local_http)
}

fn methods(source: &impl Source, has_issuer: bool) -> SignInMethods {
    let is_set = |name: &str| set(source, name).is_some();
    let is_off = |name: &str| source.get(name).as_deref() == Some("false");
    let mail = is_set(SMTP_URL) && is_set(EMAIL_FROM);
    let social = SocialProvider::ALL
        .into_iter()
        .filter(|provider| provider.settings().iter().all(|name| is_set(name)));
    SignInMethods {
        ever_id: has_issuer && is_set(EVER_ID_CLIENT_ID) && is_set(EVER_ID_CLIENT_SECRET),
        email_password: mail && !is_off(EMAIL_PASSWORD),
        magic_link: mail && !is_off(MAGIC_LINK),
        social: social.collect(),
    }
}

fn read_bindings(source: &impl Source) -> Result<Vec<Binding>, StartRefusal> {
    let Some(text) = set(source, BINDINGS) else {
        return Ok(Vec::new());
    };
    let members = object_members(&text).ok_or(refusal(BINDINGS, BINDINGS_INVALID))?;
    let binding = |(person, workspace): (String, Value)| {
        let workspace = workspace.as_str().and_then(operator_workspace);
        let person = Some(person).filter(|person| is_person_id(person));
        let binding = person
            .zip(workspace)
            .map(|(person, workspace)| Binding { person, workspace });
        binding.ok_or(refusal(BINDINGS, BINDING_INVALID))
    };
    members.into_iter().map(binding).collect()
}

/// 16 to 64 letters, digits and hyphens.
fn is_person_id(text: &str) -> bool {
    let fits = (16..=64).contains(&text.len());
    fits && text
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// A workspace the operator may name: up to 80 lower-case letters, digits and hyphens. The workspace of a person
/// (`user:`) is not one of them.
fn operator_workspace(text: &str) -> Option<WorkspaceName> {
    let name = WorkspaceName::parse(text).ok()?;
    let personal = name.as_str().starts_with("user:");
    (!personal).then_some(name)
}

fn visitor_number(
    source: &impl Source,
    name: &'static str,
    fallback: u32,
    (least, most): (u32, u32),
    sentence: &'static str,
) -> Result<u32, StartRefusal> {
    let Some(text) = set(source, name) else {
        return Ok(fallback);
    };
    let read = number(&text).and_then(|value| whole_number(value, least, most));
    read.ok_or(refusal(name, sentence))
}

fn read_operator_keys(
    source: &impl Source,
    others_sign_in: bool,
    demo: Option<&DemoSettings>,
) -> Result<Vec<OperatorKey>, StartRefusal> {
    let missing = refusal(API_KEYS, OPERATOR_KEYS_MISSING);
    // Without a value, an installation where people sign in has no keys, one without has a missing setting.
    let fallback = if others_sign_in { "{}" } else { "null" };
    let text = set(source, API_KEYS).unwrap_or_else(|| fallback.to_owned());
    let members = object_members(&text).ok_or(missing)?;
    if members.is_empty() && !others_sign_in {
        return Err(missing);
    }
    let mut keys: Vec<OperatorKey> = Vec::with_capacity(members.len());
    for (name, value) in members {
        let key = value.as_str().filter(|key| has_key_form(key));
        let repeated = key.is_some_and(|key| keys.iter().any(|kept| kept.key.reveal() == key));
        let workspace = operator_workspace(&name).filter(|_| !repeated);
        let Some((workspace, key)) = workspace.zip(key) else {
            return Err(refusal(API_KEYS, OPERATOR_KEYS_INVALID));
        };
        let key = Secret::new(key);
        keys.push(OperatorKey { workspace, key });
    }
    let mut role_keys = demo.into_iter().flat_map(DemoSettings::role_keys);
    let reused = role_keys.any(|(_, role_key)| keys.iter().any(|kept| kept.key == role_key));
    if reused {
        return Err(refusal(API_KEYS, OPERATOR_KEY_OF_DEMO));
    }
    Ok(keys)
}

fn notes(source: &impl Source, address: Option<&Url>) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if set(source, RELAY_SECRET).is_some() {
        notes.push(RELAY_NOT_NEEDED);
    }
    let named = set(source, AUTH_URL).is_some();
    let public = set(source, PUBLIC_URL).and_then(|text| Url::parse(&text).ok());
    let differs = public
        .zip(address)
        .is_some_and(|(public, address)| public.origin() != address.origin());
    if named && differs {
        notes.push(ADDRESSES_DIFFER);
    }
    notes
}
