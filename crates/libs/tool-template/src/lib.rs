// SPDX-License-Identifier: Apache-2.0
//! Runs a described tool without touching the network: makes its call from what a person gives, and reads the answer of the
//! service into the normal answer of the job. Whoever sends the call is elsewhere.
//!
//! The files come from a catalog or from a workspace, and answers come from services nobody here controls. So everything has
//! a limit: the length of an expression, the steps it may take, the depth and the size of what is filled in.

mod answer;
mod call;
mod check;
mod credentials;
mod expression;
mod moment;
mod page;
mod play;
mod price;
mod reach;
pub mod runner;
mod shape;
mod table;
mod template;
mod tool;
mod value;
mod words;

pub use answer::{Failure, Found, Outcome, Payload, Received};
pub use call::{Body, Call, CallError};
pub use check::{check_catalog, check_provider, check_tool};
pub use credentials::Credentials;
pub use expression::{Budget, Expression, ExpressionError};
pub use play::{Played, play, play_empty};
pub use shape::{Computed, OnWrongType, Shape};
pub use template::{Template, TemplateError};
pub use tool::{PreparedTool, Reading, Work};
