// SPDX-License-Identifier: Apache-2.0
//! Days and hours by the clock where a person is.
//!
//! Instants go in and come out as [`time::OffsetDateTime`]. The time zones are compiled in, so every server has the same
//! ones; neither the clock nor the zone of the computer is asked.
//!
//! ```
//! use std::num::NonZeroU16;
//! use ever_pinler_local_time::{Hours, Wait, Zone};
//! use time::macros::{datetime, time};
//!
//! let lisbon = Zone::named("Europe/Lisbon").unwrap();
//! let friday = datetime!(2027-03-26 09:00 UTC);
//! // The clock goes forward on Sunday, so three days are 71 hours.
//! let wait = Wait::Days(NonZeroU16::new(3).unwrap(), None);
//! assert_eq!(wait.end(&lisbon, friday), Some(datetime!(2027-03-29 08:00 UTC)));
//! // On Saturday nothing is sent to somebody at work: it goes on Monday at 8.
//! let wait = Wait::Days(NonZeroU16::MIN, Some(time!(09:00)));
//! let saturday = wait.end(&lisbon, friday).unwrap();
//! assert_eq!(Hours::AT_WORK.next(&lisbon, saturday), Some(datetime!(2027-03-29 07:00 UTC)));
//! ```
//!
//! Twice a year a clock jumps. A time it jumps over is moved by the length of the jump: 02:30 becomes 03:30. Of a time
//! that comes twice the first one counts.

mod hours;
mod wait;
mod zone;

pub use hours::Hours;
pub use wait::Wait;
pub use zone::{Place, Zone, places};
