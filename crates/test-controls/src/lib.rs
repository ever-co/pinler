// SPDX-License-Identifier: Apache-2.0
//! Lets a test set the time of a running server and run what is due then, so no test waits for the time to pass.
//!
//! The server has these addresses only when it is built with its feature `test-controls`, only at its private address,
//! and only for whoever sends the secret it was started with as a bearer token. A release is built without the feature.
//!
//! | Address | Body | What it does |
//! |---|---|---|
//! | `POST /set-clock` | `{ "now": "2027-01-04T09:00:00Z", "runs": false }` | shows this time, and stands there unless it runs; without a time, the one of the system |
//! | `POST /advance` | `{ "seconds": 3600 }` | moves the clock forward |
//! | `POST /run-due` | none | runs what is due, and answers when all of it has ended |
//!
//! Beside them, at the address of the API and behind its guard, the probe of the guard answers at `/v1/test/probe/<name>`
//! with the caller it let through, for one operation of each combination of access marks.
//!
//! A server with the role `worker` also takes work by itself. What it has taken is not waited for, so a test that relies on
//! the answer of `/run-due` starts the server without that role.

mod clock;
mod due;
mod probe;
mod routes;

pub use clock::{ControlledClock, OutOfRange, Shown};
pub use due::DueWork;
pub use probe::{PROBE, probe, probe_addresses};
pub use routes::TestControls;
