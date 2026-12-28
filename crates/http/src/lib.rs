// SPDX-License-Identifier: Apache-2.0
//! Routes with their policy, problem answers, and pages the server writes itself.
//!
//! An operation is declared once, with `#[utoipa::path]` on its handler and an [`OperationPolicy`] beside its route.
//! Router, API document, access check, limits and agent tool all come from that declaration.

mod answer;
mod body;
mod browser;
mod check;
mod client;
mod headers;
mod missing;
mod nonce;
mod once;
mod operations;
mod origins;
mod paging;
mod parameters;
mod pass;
mod policy;
mod random;
mod rate;
mod request_keys;
mod router;
mod rules;
mod switches;
mod unchanged;

pub use answer::{ApiError, ApiResult, FailureLog, PROBLEM_MEDIA_TYPE};
pub use body::Body;
pub use browser::{AppAddress, FromBrowser, ThroughTool, cookie, unknown_operation, wrong_origin};
pub use client::ClientAddress;
pub use headers::with_headers;
pub use missing::{BodyTooSlow, body_too_large, came_too_slowly, no_operation, took_too_long};
pub use nonce::Nonce;
pub use once::{KeyedRequest, Once, SentKey, read_request_key, unclaimed_request_key};
pub use operations::{Operation, Operations};
pub use origins::OtherOrigins;
pub use paging::Paging;
pub use parameters::{Path, Query};
pub use pass::{OUTSIDE_ITS_LIST, RunFor, RunPass, StepOfRun, outside_its_list, unattended_tools};
pub use policy::{
    OperationPolicy, Origins, POLICY_EXTENSION, READ_SECONDS, RateClass, RequestKey, TOOL_EXTENSION,
};
pub use random::random_text;
pub use rate::{Allowance, ClassLimits, RateLimits};
pub use request_keys::{RequestKeysPlan, forget_request_keys, request_key_migrations};
pub use router::{ModuleRouter, PublicPages, each_operation, every_operation, policy_of};
pub use switches::{
    AllOn, ModuleSwitches, NotReady, SwitchLevel, module_off, module_off_in_project,
};
pub use unchanged::answer_unchanged;
pub use utoipa_axum::routes;
