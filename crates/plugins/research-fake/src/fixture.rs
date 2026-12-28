// SPDX-License-Identifier: Apache-2.0
//! A file that describes a fake provider: its manifest in the old shape, its plans, and its answers.
//!
//! ```json
//! {
//!   "id": "metered-sample",
//!   "name": "Local measurement fixture",
//!   "operations": { "measure": { "metered": true, "metering": "per-call", "description": "...", "fields": [] } },
//!   "plans": { "measure": { "calls": "samples", "from": 1, "to": 5, "refusal": "Enter one to five samples." } },
//!   "answers": [{ "operation": "measure", "when": { "term": "salons" }, "result": { "observations": [], "recommendations": [] } }]
//! }
//! ```
//!
//! The first answer of the operation whose `when` the input holds, and whose blanks can be filled, answers. A blank is
//! `{input:name}`, the value of a field or null, `{input:name|default}`, the default text where the field is missing or
//! null, or `{video-id:name}`, the id of the video whose address the field holds, which cannot be filled without one.
//! A text that is one `{input:...}` blank alone takes the value as it is.

use std::fmt;

use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_research_provider_api::old_shape::{credential_from_old, offer_from_old};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::{Map, Value};

/// The operations of a file, in the order the file has them.
#[derive(Debug, Default)]
struct InOrder(Vec<(String, Value)>);

struct InOrderVisitor;

impl<'de> Visitor<'de> for InOrderVisitor {
    type Value = InOrder;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("operations by their capability keys")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<InOrder, A::Error> {
        let mut entries = Vec::new();
        while let Some((key, value)) = map.next_entry::<String, Value>()? {
            entries.push((key, value));
        }
        Ok(InOrder(entries))
    }
}

impl<'de> Deserialize<'de> for InOrder {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(InOrderVisitor)
    }
}

/// How a plan counts the calls of an offer counted per call: the value of one field, inside a range.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallsFrom {
    /// The field whose whole number is the count.
    pub calls: String,
    /// The smallest count.
    pub from: u64,
    /// The largest count.
    pub to: u64,
    /// What a person reads when the field holds no count in range.
    pub refusal: String,
}

/// An error a fake run gives, for the log only.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunError {
    /// `retry`, `permanent` or `halt`.
    pub kind: String,
    /// Its code.
    pub code: String,
    /// What the log keeps.
    pub log: String,
}

/// One answer of a file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    /// The capability key it answers.
    pub operation: String,
    /// What the input must hold, member for member.
    #[serde(default)]
    pub when: Map<String, Value>,
    /// The result, with its blanks.
    #[serde(default)]
    pub result: Option<Value>,
    /// The error, in place of a result.
    #[serde(default)]
    pub error: Option<RunError>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, rename = "about")]
    _about: Option<String>,
    id: String,
    name: String,
    #[serde(default, rename = "credentialFields")]
    credential_fields: Vec<Value>,
    #[serde(default, rename = "enoughWith")]
    enough_with: Vec<Vec<String>>,
    operations: InOrder,
    #[serde(default)]
    plans: Map<String, Value>,
    #[serde(default)]
    answers: Vec<Reply>,
}

/// A fake provider as its file describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixture {
    /// The id its connections and saved runs name.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its offers, in order.
    pub offers: Vec<Offer>,
    /// Its credential fields, and which of them are enough.
    pub credentials: CredentialsSchema,
    /// How the offers counted per call count.
    pub plans: Vec<(String, CallsFrom)>,
    /// Its answers, in order.
    pub answers: Vec<Reply>,
}

fn problem(error: impl fmt::Display) -> String {
    error.to_string()
}

fn checked(fixture: Fixture) -> Result<Fixture, String> {
    let offered = |key: &str| fixture.offers.iter().any(|offer| offer.key == key);
    for answer in &fixture.answers {
        let operation = &answer.operation;
        if !offered(operation) {
            return Err(format!(
                "an answer names the operation {operation}, which is not offered"
            ));
        }
        if answer.result.is_some() == answer.error.is_some() {
            return Err(format!(
                "an answer of {operation} has a result or an error, and only one"
            ));
        }
        let kind = answer.error.as_ref().map(|error| error.kind.as_str());
        let unknown = kind.filter(|kind| !["retry", "permanent", "halt"].contains(kind));
        if let Some(kind) = unknown {
            return Err(format!(
                "an error of {operation} has the unknown kind {kind}"
            ));
        }
    }
    let counted = fixture
        .offers
        .iter()
        .filter(|offer| offer.metering == Metering::PerCall);
    for offer in counted {
        let planned = fixture.plans.iter().any(|(key, _)| *key == offer.key);
        if !planned {
            return Err(format!("{} is counted per call and has no plan", offer.key));
        }
    }
    Ok(fixture)
}

impl Fixture {
    /// The fake a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of a fake provider, or contradicts itself.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let file: File = serde_json::from_str(text).map_err(problem)?;
        let offers: Result<Vec<Offer>, String> = file
            .operations
            .0
            .iter()
            .map(|(key, operation)| offer_from_old(key, operation))
            .collect();
        let fields: Result<Vec<CredentialField>, String> = file
            .credential_fields
            .iter()
            .map(credential_from_old)
            .collect();
        let mut credentials = CredentialsSchema::new(fields?);
        credentials.any_of = file.enough_with;
        let mut plans = Vec::new();
        for (key, plan) in file.plans {
            let plan: CallsFrom = serde_json::from_value(plan)
                .map_err(|error| format!("the plan of {key}: {error}"))?;
            plans.push((key, plan));
        }
        checked(Self {
            id: file.id,
            name: file.name,
            offers: offers?,
            credentials,
            plans,
            answers: file.answers,
        })
    }
}
