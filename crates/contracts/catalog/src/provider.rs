// SPDX-License-Identifier: Apache-2.0

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::{Day, Named};

/// One outside service: where it is, how to connect, how fast to ask and what its terms allow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provider {
    /// Always `provider`.
    pub kind: String,
    /// The version of the format.
    pub version: u32,
    /// Its name, which its tools start with.
    pub id: String,
    /// What people call it.
    pub title: String,
    /// What it offers.
    pub about: String,
    /// Its home page.
    pub home: String,
    /// Its documentation for developers.
    pub docs: String,
    /// Where it describes its own interface, when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openapi: Option<String>,
    /// The areas its tools belong to.
    pub areas: Vec<String>,
    /// Where its calls start. It may hold fields of the connection that are no secret.
    pub origin: String,
    /// Further hosts its tools may call. A `*` stands for one part of a host name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_origins: Vec<String>,
    /// How to connect.
    pub access: Access,
    /// Lists that several tools translate with, such as countries into the codes of the service.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub words: Named<Map<String, Value>>,
    /// Headers that every call has.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub headers: Named<String>,
    /// How fast it may be asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<Pace>,
    /// What an answer that is no result means, where the service leaves the usual statuses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<ErrorRule>,
    /// What its terms allow.
    pub terms: Terms,
    /// Where it has the addresses of persons from. Without it, no address is taken from the service.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<PeopleSource>,
    /// A free call that proves a connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe: Option<Probe>,
    /// The day somebody last read its documentation.
    pub checked: Day,
}

/// How a workspace connects to a service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Access {
    /// The way in.
    pub way: AccessWay,
    /// Whether calls also work without a connection.
    #[serde(default)]
    pub optional: bool,
    /// What a person fills in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<AccessField>,
    /// Where the filled-in fields go in a call.
    #[serde(default, skip_serializing_if = "OneOrMore::is_empty")]
    pub send: OneOrMore<Send>,
    /// How a short-lived token is got, for [`AccessWay::Oauth`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<OAuth>,
}

/// The way into a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AccessWay {
    /// Everybody may ask.
    None,
    /// A key.
    Key,
    /// A name with a password.
    Basic,
    /// A short-lived token.
    Oauth,
}

/// Something a person fills in to connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccessField {
    /// Its name in the file.
    pub id: String,
    /// What the form calls it.
    pub label: String,
    /// Whether nobody may see it again.
    pub secret: bool,
    /// Whether it can stay empty.
    #[serde(default)]
    pub optional: bool,
    /// Where to find it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// What it looks like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// What it is, when that is an address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<FieldFormat>,
    /// The values it can have.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// What it is when nobody fills it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

impl AccessField {
    /// Whether a value looks as the field says it does. A field without a pattern takes any value.
    #[must_use]
    pub fn fits(&self, value: &str) -> bool {
        let pattern = self.pattern.as_deref();
        pattern.is_none_or(|pattern| crate::fields::matches(pattern, value))
    }
}

/// What a field of a connection holds, when that is an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FieldFormat {
    /// The address of a server the person runs.
    Origin,
    /// A mail address.
    Email,
}

/// One place of a call that a credential goes to: a header, a value of the query, a member of the body, or a name with a
/// password.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Send {
    /// The header.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    /// The value of the query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// The member of the body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// What stands there, for one of these three.
    #[serde(rename = "as", skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The name, beside a password.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// The password.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// How a short-lived token is got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OAuth {
    /// Who signs in.
    #[serde(default)]
    pub grant: Grant,
    /// The page where a person signs in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorize: Option<String>,
    /// Where the token comes from.
    pub token: String,
    /// What the token is for.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Whether the sign-in carries a proof key.
    #[serde(default)]
    pub pkce: bool,
    /// The page where an operator registers the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_help: Option<String>,
    /// How the exchange is written, for [`Grant::Account`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send: Option<TokenSend>,
}

/// Who signs in at the service.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Grant {
    /// A person, on a page of the service.
    #[default]
    Person,
    /// The account itself, with a client id and a client secret.
    Account,
}

/// How an account asks for its token.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TokenSend {
    /// As the fields of a form.
    #[default]
    Form,
    /// As JSON.
    Json,
    /// As a name with a password.
    Basic,
}

/// How fast a service may be asked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Pace {
    /// Calls in a second. Less than one is a call every so many seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_second: Option<f64>,
    /// Calls in a minute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_minute: Option<f64>,
    /// Calls in a day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_day: Option<f64>,
    /// Calls at the same time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_once: Option<u32>,
    /// What else there is to know.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What an answer that is no result means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ErrorRule {
    /// The statuses it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Statuses>,
    /// An expression over the answer that holds for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// What it means.
    pub is: FailureKind,
    /// Where the service says what went wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub say: Option<String>,
}

/// One status or several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Statuses {
    /// Only this one.
    One(u16),
    /// Any of these.
    Any(Vec<u16>),
}

impl Statuses {
    /// Whether this status is one of them.
    #[must_use]
    pub fn contains(&self, status: u16) -> bool {
        match self {
            Self::One(only) => *only == status,
            Self::Any(all) => all.contains(&status),
        }
    }
}

/// Why a service gave no result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FailureKind {
    /// It does not accept the key.
    KeyRefused,
    /// The account has nothing left to pay with.
    OutOfCredit,
    /// It was asked too often.
    TooManyRequests,
    /// It does not accept what was asked.
    InputRefused,
    /// It cannot answer at the moment.
    Busy,
    /// Something went wrong there.
    Failed,
}

/// What the terms of a service allow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Terms {
    /// Whether one account may serve others.
    pub resale: Resale,
    /// The page that says so.
    pub source: String,
    /// The day somebody read it.
    pub checked: Day,
    /// What else there is to know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// A text that must stand beside the results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<String>,
    /// The most days results may be kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_days: Option<u32>,
}

/// Whether one account at a service may serve others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Resale {
    /// It may.
    Allowed,
    /// Everybody needs an account of their own.
    OwnKeyOnly,
    /// The terms do not say, so nobody else is served with it.
    Unclear,
}

/// What a service that finds persons says about their addresses, on its own pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PeopleSource {
    /// Where the addresses are from. A service names one or more.
    pub from: Vec<AddressOrigin>,
    /// Whether its customers may write to these persons.
    pub mail: MailWord,
    /// The page that says so.
    pub source: String,
    /// The day somebody read it.
    pub checked: Day,
    /// What else there is to know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Where a service has an address from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AddressOrigin {
    /// Pages everybody can read, such as the site of a company or a public profile.
    PublicPages,
    /// Public registers.
    Registers,
    /// Others who sold or licensed the data.
    Partners,
    /// The customers of the service.
    Customers,
    /// Nobody: the address was concluded from the way a company builds its addresses.
    Patterns,
    /// A host of source code, whose rules forbid mail to the addresses found there.
    SourceControl,
}

/// What a service says about writing to the persons it finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MailWord {
    /// Its customers may, within the law.
    Allowed,
    /// They may not.
    Forbidden,
    /// Its pages do not speak of it.
    Unsaid,
}

/// A free call that proves a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Probe {
    /// The tool that is asked.
    pub tool: String,
    /// What it is given.
    #[serde(default)]
    pub input: Map<String, Value>,
}

/// One entry, or a list of them. A file may write a single one without the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneOrMore<T>(pub Vec<T>);

impl<T> OneOrMore<T> {
    /// Whether there is none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Every entry.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.0.iter()
    }
}

impl<T> Default for OneOrMore<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'a, T> IntoIterator for &'a OneOrMore<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<T: Serialize> Serialize for OneOrMore<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [only] => only.serialize(serializer),
            all => all.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for OneOrMore<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Entries(PhantomData))
    }
}

struct Entries<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
    type Value = OneOrMore<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("one entry or a list of them")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let only = T::deserialize(MapAccessDeserializer::new(map))?;
        Ok(OneOrMore(vec![only]))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, list: A) -> Result<Self::Value, A::Error> {
        Vec::deserialize(SeqAccessDeserializer::new(list)).map(OneOrMore)
    }
}

impl<T: JsonSchema> JsonSchema for OneOrMore<T> {
    fn schema_name() -> Cow<'static, str> {
        format!("OneOrMore_{}", T::schema_name()).into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let entry = generator.subschema_for::<T>();
        json_schema!({ "anyOf": [entry, { "type": "array", "items": entry }] })
    }
}
