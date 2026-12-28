// SPDX-License-Identifier: Apache-2.0
//! What a workspace filled in to connect, and where it goes in a call.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_catalog_api::{OneOrMore, Send};
use serde_json::{Map, Value, json};
use url::Url;

use crate::call::{Body, Call, CallError};
use crate::template::{Template, TemplateError};

/// What a workspace filled in to connect, with a token when there is one.
#[derive(Clone, Default)]
pub struct Credentials(Map<String, Value>);

/// Shows the names only.
impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.0.keys()).finish()
    }
}

impl Credentials {
    /// One more under this name, which is the id of a field, or `token`.
    #[must_use]
    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.0.insert(name.to_owned(), value.into());
        self
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The text with every credential, and the login made of them, put out of sight. A service may repeat a key in its
    /// own message, and that message goes to a log.
    #[must_use]
    pub fn hidden_in(&self, text: &str) -> String {
        let values = self.0.values().filter_map(Value::as_str);
        let mut secrets: Vec<String> = values
            .filter(|value| value.len() >= 4)
            .map(str::to_owned)
            .collect();
        let logins = secrets
            .iter()
            .flat_map(|one| secrets.iter().map(move |other| format!("{one}:{other}")));
        let encoded: Vec<String> = logins.map(|login| STANDARD.encode(login)).collect();
        secrets.extend(encoded);
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        secrets.iter().fold(text.to_owned(), |text, secret| {
            text.replace(secret.as_str(), "[hidden]")
        })
    }
}

/// One place of a call that a credential goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PreparedSend {
    Header(String, Template),
    Query(String, Template),
    Body(String, Template),
    Login(Template, Template),
}

impl PreparedSend {
    pub(crate) fn read_all(sends: &OneOrMore<Send>) -> Result<Vec<Self>, TemplateError> {
        sends.iter().map(Self::read).collect()
    }

    fn read(send: &Send) -> Result<Self, TemplateError> {
        let template = |text: &Option<String>| Template::read(text.as_deref().unwrap_or_default());
        if let Some(name) = &send.header {
            return Ok(Self::Header(name.clone(), template(&send.text)?));
        }
        if let Some(name) = &send.query {
            return Ok(Self::Query(name.clone(), template(&send.text)?));
        }
        if let Some(name) = &send.body {
            return Ok(Self::Body(name.clone(), template(&send.text)?));
        }
        Ok(Self::Login(
            template(&send.user)?,
            template(&send.password)?,
        ))
    }

    pub(crate) fn names(&self) -> Vec<&str> {
        match self {
            Self::Header(_, text) | Self::Query(_, text) | Self::Body(_, text) => {
                text.names().collect()
            }
            Self::Login(user, password) => user.names().chain(password.names()).collect(),
        }
    }

    /// Adds the credential. A part whose field nobody filled in is left out.
    pub(crate) fn add(&self, call: &mut Call, credentials: &Credentials) -> Result<(), CallError> {
        let fields = Value::Object(credentials.0.clone());
        let fill = |text: &Template| text.fill_text(&fields, str::to_owned);
        match self {
            Self::Login(user, password) => {
                let user = fill(user)?.unwrap_or_default();
                let password = fill(password)?.unwrap_or_default();
                let login = STANDARD.encode(format!("{user}:{password}"));
                set_header(call, "Authorization", format!("Basic {login}"));
            }
            Self::Header(name, text) => {
                if let Some(value) = fill(text)? {
                    set_header(call, name, value);
                }
            }
            Self::Query(name, text) => {
                if let Some(value) = fill(text)? {
                    set_query(&mut call.url, name, &value);
                }
            }
            Self::Body(name, text) => {
                if let Some(value) = fill(text)? {
                    set_member(&mut call.body, name, value);
                }
            }
        }
        Ok(())
    }
}

fn set_header(call: &mut Call, name: &str, value: String) {
    let is_other = |(known, _): &(String, String)| !known.eq_ignore_ascii_case(name);
    call.headers.retain(is_other);
    call.headers.push((name.to_owned(), value));
}

fn set_query(url: &mut Url, name: &str, value: &str) {
    let pairs = url.query_pairs().into_owned();
    let others: Vec<(String, String)> = pairs.filter(|(known, _)| known != name).collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(&others)
        .append_pair(name, value);
}

fn set_member(body: &mut Body, name: &str, value: String) {
    match body {
        Body::Form(pairs) | Body::Parts(pairs) => {
            pairs.retain(|(known, _)| known != name);
            pairs.push((name.to_owned(), value));
        }
        Body::Json(Value::Object(members)) => {
            members.insert(name.to_owned(), value.into());
        }
        Body::None => *body = Body::Json(json!({ name: value })),
        Body::Json(_) | Body::Text(_) => {}
    }
}
