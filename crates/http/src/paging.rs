// SPDX-License-Identifier: Apache-2.0
//! A part of a long list.

use serde::Deserialize;
use serde_json::Value;
use utoipa::IntoParams;
use utoipa::openapi::Required;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::path::{Parameter, ParameterBuilder, ParameterIn};
use utoipa::openapi::schema::{ObjectBuilder, Type};

use crate::check::AS_SENT;

/// The most entries one answer has.
const MOST: u32 = 200;
/// The most entries that can come before the first one.
const LAST_OFFSET: u32 = 2_147_483_647;

/// The sentence of the old product for a value that is not plain digits.
const INVALID: &str = "Invalid page parameter.";
/// The sentence of the old product for a number outside the range.
const OUTSIDE: &str = "Page parameter outside supported range.";

/// Which part of a list somebody wants. `USUAL` is how many entries they get when they do not say.
///
/// A limit or an offset is plain digits, as in the old product: anything else, a space or a point included, is refused
/// with its sentence, and so is a limit outside 1 to 200 or an offset above 2,147,483,647.
///
/// ```
/// use ever_pinler_http::{Paging, Query};
/// async fn list_runs(Query(paging): Query<Paging>) {
///     let _ = (paging.limit(), paging.offset());
/// }
/// async fn list_reports(Query(paging): Query<Paging<25>>) {}
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Sent")]
pub struct Paging<const USUAL: u32 = 50> {
    limit: Option<u32>,
    offset: Option<u32>,
}

impl<const USUAL: u32> Paging<USUAL> {
    /// How many entries.
    #[must_use]
    pub fn limit(&self) -> u64 {
        self.limit.unwrap_or(USUAL).min(MOST).into()
    }

    /// How many entries come before the first one.
    #[must_use]
    pub fn offset(&self) -> u64 {
        self.offset.unwrap_or_default().into()
    }
}

/// The two values as they came in the address.
#[derive(Deserialize)]
struct Sent {
    #[serde(default)]
    limit: Option<Value>,
    #[serde(default)]
    offset: Option<Value>,
}

impl<const USUAL: u32> TryFrom<Sent> for Paging<USUAL> {
    type Error = &'static str;

    /// The limit is read first, so its mistake is the one named when both are wrong.
    fn try_from(sent: Sent) -> Result<Self, Self::Error> {
        let limit = number(sent.limit.as_ref(), 1, MOST)?;
        let offset = number(sent.offset.as_ref(), 0, LAST_OFFSET)?;
        Ok(Self { limit, offset })
    }
}

/// None when it was not sent.
fn number(sent: Option<&Value>, least: u32, most: u32) -> Result<Option<u32>, &'static str> {
    let Some(sent) = sent else {
        return Ok(None);
    };
    let digits = sent.as_str().filter(|text| is_plain_digits(text));
    let digits = digits.ok_or(INVALID)?;
    let number = digits.parse::<u32>().ok();
    let inside = number.filter(|number| (least..=most).contains(number));
    inside.map(Some).ok_or(OUTSIDE)
}

fn is_plain_digits(text: &str) -> bool {
    let has_digits = !text.is_empty();
    has_digits && text.bytes().all(|byte| byte.is_ascii_digit())
}

impl<const USUAL: u32> IntoParams for Paging<USUAL> {
    fn into_params(place: impl Fn() -> Option<ParameterIn>) -> Vec<Parameter> {
        let whole = || {
            let as_sent = Extensions::from_iter([(AS_SENT, true)]);
            let whole = ObjectBuilder::new().schema_type(Type::Integer);
            whole.extensions(Some(as_sent))
        };
        let limit = whole().minimum(Some(1)).maximum(Some(MOST));
        let limit = limit.default(Some(USUAL.into()));
        let offset = whole().minimum(Some(0)).maximum(Some(LAST_OFFSET));
        let offset = offset.default(Some(0.into()));
        let parameter = |name: &str, says: &str, schema: ObjectBuilder| {
            ParameterBuilder::new()
                .name(name)
                .parameter_in(place().unwrap_or(ParameterIn::Query))
                .description(Some(says))
                .required(Required::False)
                .schema(Some(schema))
                .build()
        };
        vec![
            parameter("limit", "How many entries to return", limit),
            parameter("offset", "How many entries to skip", offset),
        ]
    }
}
