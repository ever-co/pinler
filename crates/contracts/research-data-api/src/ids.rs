// SPDX-License-Identifier: Apache-2.0
//! The ids of the records of research, as other modules hold them.

use ever_pinler_core::id::IdGenerator;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! research_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
        )]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            /// A new id from the generator.
            #[must_use]
            pub fn new(ids: &dyn IdGenerator) -> Self {
                Self(ids.next())
            }

            /// The plain id, as a column holds it.
            #[must_use]
            pub const fn uuid(self) -> Uuid {
                self.0
            }
        }

        impl From<Uuid> for $name {
            fn from(id: Uuid) -> Self {
                Self(id)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(formatter)
            }
        }
    };
}

research_id!(
    /// A run of research: one operation of one supplier for one project.
    RunId
);
research_id!(
    /// A schedule that starts a run at an interval.
    ScheduleId
);
research_id!(
    /// A saved check of the watchlist.
    WatchId
);
research_id!(
    /// An action made from a recommendation of a run.
    ActionId
);
research_id!(
    /// A brief prepared from a completed run.
    BriefId
);
research_id!(
    /// A stored estimate of what a run costs.
    EstimateId
);
