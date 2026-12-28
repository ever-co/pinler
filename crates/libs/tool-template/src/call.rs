// SPDX-License-Identifier: Apache-2.0
//! Makes the call of a tool. It never leaves the hosts that the file of the service names.

use std::fmt;

use ever_pinler_catalog_api::{Method, Named, Provider, Request, Span};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Map, Value, json};
use url::Url;

use crate::expression::Budget;
use ever_pinler_catalog_api::Place;

use crate::page::Target;
use crate::reach::Reach;
use crate::shape::{OnWrongType, Shape};
use crate::template::{Template, TemplateError, look_up};
use crate::value::text_of;

/// What stands in a path as it is; everything else is written with its code.
const IN_PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// Why a call cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// An address needs a value that nobody gave.
    #[error("a value that the address {0} needs is missing")]
    NoValue(String),
    /// A value would change where an address leads.
    #[error("a value cannot stand in the address {0}")]
    NotInAddress(String),
    /// The address is none.
    #[error("{0} is no address")]
    NotAddress(String),
    /// The call would leave the hosts of the service.
    #[error("the call would go to {0}, which the file of the service does not name")]
    Outside(String),
    /// Only a body of JSON can carry an object or a list of lists.
    #[error("{0} is an object or a list of lists, which only a body of JSON can carry")]
    NotFlat(String),
    /// A value cannot be made.
    #[error(transparent)]
    Template(#[from] TemplateError),
}

/// A call that is ready to be sent.
#[derive(Clone, PartialEq)]
pub struct Call {
    /// How it is made.
    pub method: Method,
    /// Where it goes.
    pub url: Url,
    /// Its headers.
    pub headers: Vec<(String, String)>,
    /// What it carries.
    pub body: Body,
    /// Whether the credentials of the connection may go along.
    pub(crate) takes_credentials: bool,
}

/// What a call carries.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Nothing.
    None,
    /// JSON.
    Json(Value),
    /// The fields of a form.
    Form(Vec<(String, String)>),
    /// The parts of a form with files.
    Parts(Vec<(String, String)>),
    /// Text.
    Text(String),
}

/// Shows no header, query or body, which may hold a key.
impl fmt::Debug for Call {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let host = self.url.host_str().unwrap_or_default();
        let method = self.method.as_str();
        write!(formatter, "{method} {host}{}", self.url.path())
    }
}

impl Call {
    /// The call as an example file shows it. Before the credentials are added, it holds none.
    #[must_use]
    pub fn described(&self) -> Value {
        let mut shown = Map::new();
        shown.insert("method".to_owned(), self.method.as_str().into());
        shown.insert("url".to_owned(), self.url.as_str().into());
        if !self.headers.is_empty() {
            let headers = self.headers.iter();
            let headers = headers.map(|(name, value)| (name.clone(), value.as_str().into()));
            shown.insert("headers".to_owned(), Value::Object(headers.collect()));
        }
        let body = match &self.body {
            Body::None => None,
            Body::Json(value) => Some(("body", value.clone())),
            Body::Form(pairs) => Some(("form", json!(pairs))),
            Body::Parts(pairs) => Some(("parts", json!(pairs))),
            Body::Text(text) => Some(("raw", text.as_str().into())),
        };
        if let Some((name, value)) = body {
            shown.insert(name.to_owned(), value);
        }
        Value::Object(shown)
    }
}

/// The call of a file, ready to be made for any input.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreparedCall {
    method: Method,
    origin: Template,
    path: Template,
    query: Vec<(String, Shape)>,
    headers: Vec<(String, Shape)>,
    body: PreparedBody,
    pub(crate) at_most: Option<Span>,
}

#[derive(Debug, Clone, PartialEq)]
enum PreparedBody {
    None,
    Json(Shape),
    Form(Vec<(String, Shape)>),
    Parts(Vec<(String, Shape)>),
    Text(Template),
}

/// An error with the field of the file it is in.
pub(crate) type FieldError = (String, TemplateError);

/// Reads the values of a file.
fn shapes(values: &Named<Value>, place: &str) -> Result<Vec<(String, Shape)>, FieldError> {
    let shapes = values.iter().map(|(name, value)| {
        let shape = Shape::of_request(value);
        let shape = shape.map_err(|error| (format!("{place}.{name}"), error))?;
        Ok((name.to_owned(), shape))
    });
    shapes.collect()
}

fn template(text: &str, place: &str) -> Result<Template, FieldError> {
    Template::read(text).map_err(|error| (place.to_owned(), error))
}

impl PreparedBody {
    fn read(request: &Request, place: &str) -> Result<Self, FieldError> {
        if let Some(body) = &request.body {
            let shape = Shape::of_request(body);
            let shape = shape.map_err(|error| (format!("{place}.body"), error))?;
            return Ok(Self::Json(shape));
        }
        if let Some(form) = &request.form {
            return shapes(form, &format!("{place}.form")).map(Self::Form);
        }
        if let Some(parts) = &request.parts {
            return shapes(parts, &format!("{place}.parts")).map(Self::Parts);
        }
        if let Some(raw) = &request.raw {
            return template(raw, &format!("{place}.raw")).map(Self::Text);
        }
        Ok(Self::None)
    }
}

impl PreparedCall {
    /// Reads the call of a file. `place` is where the file describes it.
    pub(crate) fn read(
        request: &Request,
        provider: &Provider,
        place: &str,
    ) -> Result<Self, FieldError> {
        let is_replaced = |name: &str| {
            let mut own = request.headers.names();
            own.any(|own| own.eq_ignore_ascii_case(name))
        };
        let common = provider
            .headers
            .iter()
            .filter(|(name, _)| !is_replaced(name));
        let common = common.map(|(name, value)| {
            let value = Shape::Fixed(value.as_str().into());
            (name.to_owned(), value)
        });
        let mut headers: Vec<(String, Shape)> = common.collect();
        headers.extend(shapes(&request.headers, &format!("{place}.headers"))?);
        let origin = request.origin.as_ref().unwrap_or(&provider.origin);
        Ok(Self {
            method: request.method,
            origin: template(origin, &format!("{place}.origin"))?,
            path: template(&request.path, &format!("{place}.path"))?,
            query: shapes(&request.query, &format!("{place}.query"))?,
            headers,
            body: PreparedBody::read(request, place)?,
            at_most: request.at_most,
        })
    }

    /// The names its texts and expressions ask for.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for template in [&self.origin, &self.path] {
            names.extend(template.names().map(str::to_owned));
        }
        let mut shapes: Vec<&Shape> = Vec::new();
        shapes.extend(
            self.query
                .iter()
                .chain(&self.headers)
                .map(|(_, shape)| shape),
        );
        match &self.body {
            PreparedBody::None => {}
            PreparedBody::Json(shape) => shapes.push(shape),
            PreparedBody::Form(pairs) | PreparedBody::Parts(pairs) => {
                shapes.extend(pairs.iter().map(|(_, shape)| shape));
            }
            PreparedBody::Text(template) => names.extend(template.names().map(str::to_owned)),
        }
        for shape in shapes {
            shape.add_names(&mut names);
        }
        names
    }

    /// The call for this scope and this page.
    pub(crate) fn make(
        &self,
        scope: &Value,
        reach: &Reach,
        page: Option<(&Target, &Place)>,
        on_wrong: OnWrongType,
    ) -> Result<Call, CallError> {
        let making = Making {
            scope,
            on_wrong,
            budget: Budget::default(),
        };
        let mut query = making.pairs(&self.query)?;
        let headers = making.pairs(&self.headers)?;
        let mut body = making.body(&self.body)?;
        if let Some((target, place)) = page {
            target.put(place, &mut query, &mut body);
        }
        let mut url = self.address(scope)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(&query);
        }
        reach.check(&url, scope)?;
        Ok(Call {
            method: self.method,
            takes_credentials: reach.takes_credentials(&url, scope),
            url,
            headers,
            body,
        })
    }

    /// The same call to a full address that the service gave.
    pub(crate) fn make_at(
        &self,
        address: &str,
        scope: &Value,
        reach: &Reach,
        on_wrong: OnWrongType,
    ) -> Result<Call, CallError> {
        let first = self.make(scope, reach, None, on_wrong)?;
        let url = Url::parse(address).map_err(|_| CallError::NotAddress(address.to_owned()))?;
        reach.check_led(&url, scope)?;
        Ok(Call {
            takes_credentials: reach.takes_credentials(&url, scope),
            url,
            ..first
        })
    }

    fn address(&self, scope: &Value) -> Result<Url, CallError> {
        if self.path.names().any(|name| climbs(scope, name)) {
            return Err(CallError::NotInAddress(self.path.text().to_owned()));
        }
        let no_value = |template: &Template| CallError::NoValue(template.text().to_owned());
        let origin = self.origin.fill_text(scope, str::to_owned)?;
        let origin = origin.ok_or_else(|| no_value(&self.origin))?;
        let encode = |text: &str| utf8_percent_encode(text, IN_PATH).to_string();
        let path = self.path.fill_text(scope, encode)?;
        let path = path.ok_or_else(|| no_value(&self.path))?;
        let address = format!("{}{path}", origin.trim_end_matches('/'));
        Url::parse(&address).map_err(|_| CallError::NotAddress(address))
    }
}

/// Whether a value is made of dots alone, which would lead out of the path it stands in.
fn climbs(scope: &Value, name: &str) -> bool {
    let text = look_up(scope, name).and_then(text_of);
    text.is_some_and(|text| text.chars().all(|one| one == '.'))
}

struct Making<'a> {
    scope: &'a Value,
    on_wrong: OnWrongType,
    budget: Budget,
}

impl Making<'_> {
    /// Names with texts. A list repeats its name, and what has no value is left out.
    fn pairs(&self, shapes: &[(String, Shape)]) -> Result<Vec<(String, String)>, CallError> {
        let mut pairs = Vec::new();
        for (name, shape) in shapes {
            let values = match self.value(shape)? {
                None => continue,
                Some(Value::Array(values)) => values,
                Some(one) => vec![one],
            };
            for value in values {
                let text = text_of(&value).ok_or_else(|| CallError::NotFlat(name.clone()))?;
                pairs.push((name.clone(), text));
            }
        }
        Ok(pairs)
    }

    fn value(&self, shape: &Shape) -> Result<Option<Value>, TemplateError> {
        shape.make(self.scope, self.on_wrong, &self.budget)
    }

    fn body(&self, body: &PreparedBody) -> Result<Body, CallError> {
        Ok(match body {
            PreparedBody::None => Body::None,
            PreparedBody::Json(shape) => {
                Body::Json(self.value(shape)?.unwrap_or_else(|| json!({})))
            }
            PreparedBody::Form(pairs) => Body::Form(self.pairs(pairs)?),
            PreparedBody::Parts(pairs) => Body::Parts(self.pairs(pairs)?),
            PreparedBody::Text(template) => {
                let filled = template.fill_text(self.scope, str::to_owned)?;
                Body::Text(filled.unwrap_or_default())
            }
        })
    }
}
