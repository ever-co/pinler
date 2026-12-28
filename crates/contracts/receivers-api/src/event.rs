// SPDX-License-Identifier: Apache-2.0
//! What the module `receivers` tells the others.

use ever_pinler_core::name::{EventType, RecordKind};
use ever_pinler_events_api::{Audience, Event};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::outside::OutsideEventDecl;
use crate::send::ReceiverId;

/// Why a receiver was switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StoppedBecause {
    /// It took nothing for days, or none of the last twenty.
    NotTaken,
    /// It answered that this address is gone.
    Gone,
}

/// Pinler switched off a receiver. One that a person paused or removed tells nobody. A receiver can be of several projects,
/// so this event is of the whole workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverStopped {
    /// The receiver.
    pub receiver_id: ReceiverId,
    /// Why.
    pub why: StoppedBecause,
}

impl Event for ReceiverStopped {
    const TYPE: EventType = EventType::from_static("receivers.receiver.stopped.v1");
    const DESCRIPTION: &'static str = "A receiver of events was switched off.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp, Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.receiver_id.uuid())
    }
}

/// How the event of this module reads outside.
#[must_use]
pub fn outside_events() -> Vec<OutsideEventDecl> {
    let stopped = ReceiverStopped {
        receiver_id: ReceiverId(Uuid::from_u128(0x0193_a000_0000_7000_8000_0000_0000_0023)),
        why: StoppedBecause::NotTaken,
    };
    let says = "A receiver was switched off, because it did not take events for days.";
    let stopped = OutsideEventDecl::of(&stopped, RecordKind::from_static("receiver"), says);
    vec![
        stopped
            .read_at("/v1/event-receivers/{record}")
            .of_workspace(),
    ]
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};

    use super::*;
    use crate::outside_problems;
    use crate::testing::differences_from_table;

    #[test]
    fn the_event_leaves_with_a_number_and_a_reason() {
        let declared = EventDecl::of::<ReceiverStopped>();
        assert_eq!(personal_data(&declared), [] as [String; 0]);
        assert_eq!(
            outside_problems(&[declared], &outside_events()),
            [] as [String; 0]
        );
        assert_eq!(differences_from_table(&outside_events()), [] as [String; 0]);
    }
}
