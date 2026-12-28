// SPDX-License-Identifier: Apache-2.0
//! Which page of a list comes next, and where a call says so.

use ever_pinler_catalog_api::{Next, Place};
use serde_json::{Map, Value};

use crate::call::Body;
use crate::expression::{Budget, Expression, is_true};
use crate::shape::{OnWrongType, ask, read_expression};
use crate::template::TemplateError;
use crate::value::text_of;

/// Where the call says which page it wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Query(String),
    Body(Vec<String>),
    Form(String),
}

impl Target {
    fn read(place: &str) -> Result<Self, TemplateError> {
        match place.split_once('.') {
            Some(("query", name)) => Ok(Self::Query(name.to_owned())),
            Some(("form", name)) => Ok(Self::Form(name.to_owned())),
            Some(("body", path)) => {
                let names = path.split('.').map(str::to_owned);
                Ok(Self::Body(names.collect()))
            }
            _ => {
                let message = format!("{place} is no place of a call");
                Err(TemplateError::NotValid(message))
            }
        }
    }

    pub(crate) fn put(&self, place: &Place, query: &mut Vec<(String, String)>, body: &mut Body) {
        let value = match place {
            Place::Mark(mark) => mark.clone(),
            Place::Number(number) => Value::from(*number),
            Place::First | Place::Address(_) => return,
        };
        match self {
            Self::Query(name) => set(query, name, &value),
            Self::Form(name) => {
                if let Body::Form(pairs) | Body::Parts(pairs) = body {
                    set(pairs, name, &value);
                }
            }
            Self::Body(path) => {
                if *body == Body::None {
                    *body = Body::Json(Value::Object(Map::new()));
                }
                if let Body::Json(json) = body {
                    set_deep(json, path, value);
                }
            }
        }
    }
}

fn set(pairs: &mut Vec<(String, String)>, name: &str, value: &Value) {
    pairs.retain(|(known, _)| known != name);
    if let Some(text) = text_of(value) {
        pairs.push((name.to_owned(), text));
    }
}

fn set_deep(json: &mut Value, path: &[String], value: Value) {
    let Some((name, rest)) = path.split_first() else {
        *json = value;
        return;
    };
    if !json.is_object() {
        *json = Value::Object(Map::new());
    }
    if let Some(members) = json.as_object_mut() {
        let member = members.entry(name.clone()).or_insert(Value::Null);
        set_deep(member, rest, value);
    }
}

/// How the next page is found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PreparedNext {
    way: Way,
    more: Option<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
enum Way {
    Mark(Expression, Target),
    Page(Target, u64),
    Offset(Target, u64),
    Address(Expression),
}

/// An answer, as far as its next page cares.
pub(crate) struct Page<'a> {
    pub(crate) place: &'a Place,
    pub(crate) data: &'a Value,
    pub(crate) rows: Option<usize>,
}

impl PreparedNext {
    pub(crate) fn read(next: &Next) -> Result<Self, TemplateError> {
        let way = if let (Some(mark), Some(into)) = (&next.cursor, &next.into) {
            Way::Mark(read_expression(mark)?, Target::read(into)?)
        } else if let Some(place) = &next.page {
            Way::Page(Target::read(place)?, next.first.unwrap_or(1).into())
        } else if let Some(place) = &next.offset {
            Way::Offset(Target::read(place)?, next.step.unwrap_or(1).into())
        } else if let Some(address) = &next.url {
            Way::Address(read_expression(address)?)
        } else {
            let message = "has one of cursor, page, offset and url".to_owned();
            return Err(TemplateError::NotValid(message));
        };
        let more = next.more.as_deref().map(read_expression).transpose()?;
        Ok(Self { way, more })
    }

    pub(crate) const fn target(&self) -> Option<&Target> {
        match &self.way {
            Way::Mark(_, target) | Way::Page(target, _) | Way::Offset(target, _) => Some(target),
            Way::Address(_) => None,
        }
    }

    /// The page after this one, or nothing at the end.
    pub(crate) fn after(
        &self,
        page: &Page<'_>,
        budget: &Budget,
    ) -> Result<Option<Place>, TemplateError> {
        if page.rows == Some(0) {
            return Ok(None);
        }
        let found = |expression| ask(expression, page.data, OnWrongType::Skip, budget);
        if let Some(more) = &self.more
            && !found(more)?.as_ref().is_some_and(is_true)
        {
            return Ok(None);
        }
        let number_or = |first: u64| match page.place {
            Place::Number(number) => *number,
            _ => first,
        };
        Ok(match &self.way {
            Way::Mark(mark, _) => found(mark)?.map(Place::Mark),
            Way::Page(_, first) => Some(Place::Number(number_or(*first) + 1)),
            Way::Offset(_, step) => Some(Place::Number(number_or(0) + step)),
            Way::Address(address) => {
                let address = found(address)?;
                address.as_ref().and_then(text_of).map(Place::Address)
            }
        })
    }

    /// What the next page is found with, when the answer has to show one.
    pub(crate) const fn mark(&self) -> Option<&Expression> {
        match &self.way {
            Way::Mark(mark, _) | Way::Address(mark) => Some(mark),
            Way::Page(..) | Way::Offset(..) => None,
        }
    }
}
