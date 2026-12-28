// SPDX-License-Identifier: Apache-2.0
//! Answers the server gives before any handler: nothing is at this address, or too much was sent.

use std::error::Error;
use std::fmt;

use axum::extract::Request;
use ever_pinler_core::problem::Problem;

use crate::answer::ApiError;
use crate::browser::{FromBrowser, unknown_operation};

/// No operation has this path, or none has it with this method.
pub async fn no_operation(request: Request) -> ApiError {
    if request.extensions().get::<FromBrowser>().is_some() {
        return unknown_operation();
    }
    let (method, address) = (request.method(), request.uri().path_and_query());
    let address = address.map_or("/", |address| address.as_str());
    Problem::not_found(format!("Cannot {method} {address}")).into()
}

/// The body is longer than the operation takes.
#[must_use]
pub fn body_too_large() -> ApiError {
    Problem::new(413, "body_too_large", "request entity too large").into()
}

/// The error of a request body that did not arrive in the time a client has for it. The part of the server that reads
/// from the network puts it in the place of the rest of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyTooSlow;

impl fmt::Display for BodyTooSlow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the request body did not arrive in time")
    }
}

impl Error for BodyTooSlow {}

/// Whether a body could not be read because it came too slowly.
#[must_use]
pub fn came_too_slowly(error: &(dyn Error + 'static)) -> bool {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(one) = cause {
        if one.is::<BodyTooSlow>() {
            return true;
        }
        cause = one.source();
    }
    false
}

/// The body did not arrive in time.
pub(crate) fn body_too_slow() -> ApiError {
    let message = "The request body took too long to arrive. Send it again.";
    Problem::new(408, "body_too_slow", message).into()
}

/// The work of an operation did not end in the seconds it has.
#[must_use]
pub fn took_too_long(seconds: u64) -> ApiError {
    let message = format!("This took longer than {seconds} seconds, so it was stopped. Try again.");
    Problem::new(504, "took_too_long", message).into()
}
