// SPDX-License-Identifier: Apache-2.0
//! One event for one site, and what the site answered.

use std::borrow::Cow;
use std::fmt;

use ever_pinler_core::contract::{Answer, CallError};
use schemars::JsonSchema;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;

use crate::failure::{answered, codes};
use crate::secret::Secrets;
use crate::signature::{self, SignError};

/// The longest id or event name.
const LONGEST: usize = 128;

/// Why a text cannot go into a header as it is. It never repeats the text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{what} must be 1 to 128 visible ASCII characters, without spaces")]
pub struct WordError {
    what: &'static str,
}

/// A word that goes into a header as it is.
fn is_word(text: &str) -> bool {
    let is_short = !text.is_empty() && text.len() <= LONGEST;
    is_short && text.bytes().all(|byte| byte.is_ascii_graphic())
}

macro_rules! word {
    ($(#[$doc:meta])* $name:ident, $what:literal) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Reads one: 1 to 128 visible ASCII characters, without spaces.
            pub fn new(text: impl Into<String>) -> Result<Self, WordError> {
                let text = text.into();
                if is_word(&text) {
                    return Ok(Self(text));
                }
                Err(WordError { what: $what })
            }

            /// The text itself.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}({})", stringify!($name), self.0)
            }
        }

        impl TryFrom<String> for $name {
            type Error = WordError;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::new(text)
            }
        }

        impl From<$name> for String {
            fn from(word: $name) -> Self {
                word.0
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "pattern": "^[!-~]{1,128}$" })
            }
        }
    };
}

word!(
    /// The id of a delivery, sent in `pinler-delivery` and `webhook-id`. A repeat of the event carries the same one, so
    /// a site can skip it.
    DeliveryId,
    "the id of a delivery"
);

word!(
    /// The name of an event, sent in `pinler-event`, as `article.published`.
    EventName,
    "the name of an event"
);

/// One event for one site, signed by the caller.
///
/// The caller holds the secret of the webhook and signs with [`Delivery::sign`]; the secret itself never crosses the
/// contract, so a provider cannot leak it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Delivery {
    /// The same on every try of this event for this site.
    pub id: DeliveryId,
    /// What happened.
    pub event: EventName,
    /// Where the site takes it.
    pub url: Url,
    /// The event in JSON, sent as it was signed.
    pub body: String,
    /// Both signatures of the body.
    pub signed: Signed,
}

/// The signatures of a delivery in both forms, made at one time. While a site changes from one secret to the next, each form
/// holds one of each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Signed {
    /// When they were made, in seconds since 1970.
    pub timestamp: i64,
    /// `t=<timestamp>,v1=<hex>`, the signature of the first release. A second one follows as `,v1=<hex>`.
    pub old: String,
    /// `v1,<base64>`, the standard signature. A second one follows after a space.
    pub standard: String,
}

impl Delivery {
    /// Signs an event for a site, with its secret or, while it changes, with [`Secrets::changing`]. Sign again before each
    /// try: a site refuses a signature more than a few minutes old.
    pub fn sign<'a>(
        id: DeliveryId,
        event: EventName,
        url: Url,
        body: String,
        secrets: impl Into<Secrets<'a>>,
        now: OffsetDateTime,
    ) -> Result<Self, SignError> {
        let secrets = secrets.into();
        let timestamp = now.unix_timestamp();
        let signed = Signed {
            timestamp,
            old: signature::old(secrets, timestamp, &body)?,
            standard: signature::standard(secrets, &id, timestamp, &body)?,
        };
        Ok(Self {
            id,
            event,
            url,
            body,
            signed,
        })
    }

    /// Refuses a delivery that cannot be sent, before anything goes out.
    pub fn check(&self) -> Answer<()> {
        let refused = |what: &str| CallError::permanent(codes::BAD_DELIVERY, what.to_owned());
        if serde_json::from_str::<IgnoredAny>(&self.body).is_err() {
            return Err(refused("the body is not JSON"));
        }
        let is_one_line =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| (b' '..=b'~').contains(&byte));
        if !is_one_line(&self.signed.old) || !is_one_line(&self.signed.standard) {
            return Err(refused("a signature cannot go into a header"));
        }
        Ok(())
    }
}

/// The address can be read; the body never is.
impl fmt::Debug for Delivery {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Delivery")
            .field("id", &self.id)
            .field("event", &self.event)
            .field("host", &self.url.host_str())
            .field("timestamp", &self.signed.timestamp)
            .finish_non_exhaustive()
    }
}

/// An address somebody wants to use.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Look {
    /// The address.
    pub url: Url,
}

/// The host can be read; the path can be a key and never is.
impl fmt::Debug for Look {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Look")
            .field("host", &self.url.host_str())
            .finish_non_exhaustive()
    }
}

/// Where the address leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Looked {
    /// Whether it is inside the network of the installation. Only an operator who opened it to webhooks gets such an
    /// answer, everybody else gets [`codes::NOT_PUBLIC`].
    pub inside: bool,
}

/// What the site answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Answered {
    /// Its status. A redirect is an answer as well: nothing follows it.
    pub status: u16,
}

impl Answered {
    /// Whether the site took the event: any 2xx.
    #[must_use]
    pub const fn delivered(self) -> bool {
        matches!(self.status, 200..=299)
    }

    /// The sentence for a person when the site did not take it.
    #[must_use]
    pub fn problem(self) -> Option<String> {
        (!self.delivered()).then(|| answered(self.status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_and_a_name_go_into_a_header_as_they_are() {
        for good in [
            "0195a000-0000-7000-8000-00000000d001",
            "article.published",
            "a",
        ] {
            assert_eq!(DeliveryId::new(good).expect(good).as_str(), good);
            assert_eq!(EventName::new(good).expect(good).to_string(), good);
        }
        let long = "a".repeat(LONGEST + 1);
        for bad in [
            "",
            "article published",
            "article.published\r\n",
            "caf\u{e9}",
            &long,
        ] {
            assert!(DeliveryId::new(bad).is_err(), "{bad:?}");
        }
        let refused = serde_json::from_str::<EventName>("\"two words\"");
        assert!(refused.is_err());
    }

    #[test]
    fn any_2xx_is_delivered_and_anything_else_says_the_status() {
        for status in [200, 202, 204, 299] {
            let answer = Answered { status };
            assert!(answer.delivered());
            assert_eq!(answer.problem(), None);
        }
        for status in [199, 301, 302, 404, 500] {
            let answer = Answered { status };
            assert!(!answer.delivered());
            assert_eq!(
                answer.problem().as_deref(),
                Some(format!("The site answered {status}.").as_str())
            );
        }
    }
}
