// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them.
//!
//! They are about persons, who belong to no workspace, so none has a row policy and no other module reads them. What opens
//! something stands in them as a hash or sealed, always as bytes: no column of text ever holds a token or a code.

pub(crate) mod attempt;
pub(crate) mod connection;
pub(crate) mod demo_state;
pub(crate) mod ended_key_session;
pub(crate) mod link;
pub(crate) mod password;
pub(crate) mod person;
pub(crate) mod rate_window;
pub(crate) mod session;
pub(crate) mod visitor_start;

use ever_pinler_core::name::TableName;
use ever_pinler_db::{NoPolicy, TableDecl};

pub(crate) fn declared() -> Vec<TableDecl> {
    let of_persons = |name: &'static str, reason: &str| {
        TableDecl::listed(TableName::from_static(name), NoPolicy::Persons, reason)
    };
    let demo = TableName::from_static("identity_demo_state");
    let filled = "It says when the three workspaces of a demo were filled.";
    vec![
        of_persons("identity_people", "Who there is.").entity(person::Entity),
        of_persons("identity_passwords", "The password of a person.").entity(password::Entity),
        of_persons(
            "identity_connections",
            "How a person is known at other servers.",
        )
        .entity(connection::Entity),
        of_persons("identity_sessions", "Where a person is signed in.").entity(session::Entity),
        of_persons(
            "identity_ended_key_sessions",
            "Where somebody signed out of a workspace opened with a key.",
        )
        .entity(ended_key_session::Entity),
        of_persons("identity_links", "What was mailed to a person.").entity(link::Entity),
        of_persons("identity_attempts", "Who is on the way to another server.")
            .entity(attempt::Entity),
        of_persons("identity_visitor_starts", "Who started without an account.")
            .entity(visitor_start::Entity),
        of_persons(
            "identity_rate_windows",
            "How often somebody tried to get in.",
        )
        .entity(rate_window::Entity),
        TableDecl::listed(demo, NoPolicy::Installation, filled).entity(demo_state::Entity),
    ]
}

#[cfg(test)]
mod tests;
