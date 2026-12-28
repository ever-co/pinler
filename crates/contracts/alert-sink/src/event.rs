// SPDX-License-Identifier: Apache-2.0
//! One alert as a channel receives it, and the channel as the module of alerts lists it.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::name::AlertKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::failure::{self, codes};

/// The only version of the event.
pub const VERSION: u8 = 1;

/// The id of the inbox, which no channel may take.
const INBOX: &str = "inbox";

/// One alert, with the nine keys a channel has always received, in their order, and a tenth for the kinds that say more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AlertEvent {
    /// Always [`VERSION`].
    pub version: u8,
    /// The id of the alert. A channel that gets it twice keeps one.
    pub id: Uuid,
    /// The project it is about.
    pub project_id: Uuid,
    /// What happened, such as `rank-changed`. A kind added after a channel was written still reaches it.
    pub trigger: AlertKind,
    /// The run that raised it, when a run did.
    pub run_id: Option<Uuid>,
    /// The run it was compared with, for a move of rank.
    pub baseline_run_id: Option<Uuid>,
    /// When it was seen.
    #[serde(with = "ever_pinler_core::moment")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub observed_at: OffsetDateTime,
    /// The position before, for a move of rank.
    pub previous_position: Option<i32>,
    /// The position now, for a move of rank.
    pub current_position: Option<i32>,
    /// What it says beyond its headline, a line each. The key is there only when there is a line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
}

impl AlertEvent {
    /// Whether both positions are there, each 1 or more.
    #[must_use]
    pub fn is_measured(&self) -> bool {
        let is_position = |position: Option<i32>| position.is_some_and(|position| position >= 1);
        is_position(self.previous_position) && is_position(self.current_position)
    }

    fn problem(&self) -> Option<&'static str> {
        let unmeasured = self.previous_position.is_none() && self.current_position.is_none();
        if self.version != VERSION {
            return Some("the version is not 1");
        }
        if !self.is_measured() && !unmeasured {
            return Some("a position is missing or below 1");
        }
        if self.trigger.as_str() == "rank-changed" && !self.is_measured() {
            return Some("a move of rank has no positions");
        }
        None
    }
}

/// An alert for one channel: the event as the bytes it sends, and the same event read. The two always agree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AlertDelivery {
    /// The event as JSON, its keys in the order of [`AlertEvent`].
    pub bytes: String,
    /// The same event, read.
    pub event: AlertEvent,
}

impl AlertDelivery {
    /// The delivery of an event. The bytes carry its time in milliseconds, so the event is read back from them: a clock
    /// counts finer, and the two would disagree.
    ///
    /// # Errors
    ///
    /// When the event cannot be written: a year past 9999.
    pub fn of(event: &AlertEvent) -> Result<Self, serde_json::Error> {
        let bytes = serde_json::to_string(event)?;
        let event = serde_json::from_str(&bytes)?;
        Ok(Self { bytes, event })
    }

    /// Refuses a delivery before anything goes out: bytes that are not the event in its order, or an event no channel
    /// can read. The refusal is permanent and says the sentence a person read before.
    pub fn check(&self) -> Answer<()> {
        let refused = |log: &str| {
            CallError::permanent(codes::MALFORMED, log.to_owned()).person(failure::MALFORMED)
        };
        let read = serde_json::from_str::<AlertEvent>(&self.bytes)
            .map_err(|_| refused("the bytes are not an alert event"))?;
        if read != self.event {
            return Err(refused("the bytes and the event disagree"));
        }
        let written =
            serde_json::to_string(&read).map_err(|_| refused("the event cannot be written"))?;
        if written != self.bytes {
            return Err(refused(
                "the bytes are not written in the order of the event",
            ));
        }
        match self.event.problem() {
            Some(problem) => Err(refused(problem)),
            None => Ok(()),
        }
    }
}

/// That a channel took an alert.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Receipt {
    /// The recipients the other end refused while it took the alert for the others. Each is named so that the operator
    /// finds it and nobody else learns an address, such as `recipient 2 of PINLER_ALERT_EMAIL_TO`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<String>,
}

/// A channel, as rules name it and people pick it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SinkAbout {
    /// Its id: a lower-case word of up to 64 letters, digits and hyphens, never `inbox`.
    pub id: String,
    /// Its name.
    pub name: String,
}

impl SinkAbout {
    /// What is wrong with the id or the name, when something is.
    #[must_use]
    pub fn problem(&self) -> Option<&'static str> {
        let mut characters = self.id.chars();
        let starts_with_letter = characters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase());
        let is_word = |character: char| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        };
        let is_slug = starts_with_letter && self.id.len() <= 64 && characters.all(is_word);
        if !is_slug {
            return Some(
                "the id of a channel is a lower-case word of up to 64 letters, digits and hyphens",
            );
        }
        if self.id == INBOX {
            return Some("the id inbox belongs to the inbox of a project");
        }
        if self.name.trim().is_empty() {
            return Some("a channel has a name");
        }
        None
    }
}

#[cfg(test)]
mod tests;
