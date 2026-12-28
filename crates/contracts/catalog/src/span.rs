// SPDX-License-Identifier: Apache-2.0

use std::borrow::Cow;
use std::time::Duration;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// A length of time, written `500ms`, `5s`, `10m` or `2h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Span(pub Duration);

impl Span {
    /// So many seconds.
    #[must_use]
    pub const fn seconds(count: u64) -> Self {
        Self(Duration::from_secs(count))
    }
}

impl TryFrom<String> for Span {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let refused = || format!("{text} is no length of time, write it as 5s, 10m or 2h");
        let digits = text.find(|one: char| !one.is_ascii_digit());
        let (count, unit) = text.split_at(digits.unwrap_or(text.len()));
        let count: u32 = count.parse().map_err(|_| refused())?;
        let count = u64::from(count);
        let length = match unit {
            "ms" => Duration::from_millis(count),
            "s" => Duration::from_secs(count),
            "m" => Duration::from_secs(count * 60),
            "h" => Duration::from_secs(count * 60 * 60),
            _ => return Err(refused()),
        };
        Ok(Self(length))
    }
}

impl From<Span> for String {
    fn from(Span(length): Span) -> Self {
        let seconds = length.as_secs();
        if length.subsec_millis() > 0 {
            return format!("{}ms", length.as_millis());
        }
        match seconds {
            _ if seconds > 0 && seconds % 3600 == 0 => format!("{}h", seconds / 3600),
            _ if seconds > 0 && seconds % 60 == 0 => format!("{}m", seconds / 60),
            _ => format!("{seconds}s"),
        }
    }
}

impl JsonSchema for Span {
    fn schema_name() -> Cow<'static, str> {
        "Span".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "pattern": "^[0-9]+(ms|s|m|h)$" })
    }
}
