// SPDX-License-Identifier: Apache-2.0
//! What the catalog knows about the outside world, as files describe it: the services, the tools each of them offers, the
//! jobs people want done, the recipes that join several jobs, and the places a product can be listed.
//!
//! The files are YAML. This crate gives them types, reads a folder of them or the packed bundle, and finds what is wrong,
//! always with the file and the field. It opens no file itself: whoever calls it hands over paths with their texts.

mod assistant_pack;
mod bundle;
mod catalog;
mod check;
mod cost;
mod day;
mod destination;
mod example;
mod fields;
mod job;
mod named;
mod origin;
mod place;
mod problem;
mod provider;
mod read;
mod recipe;
mod span;
mod tool;

pub use assistant_pack::read_assistant_pack;
pub use bundle::{Bundle, BundleError, LARGEST_BUNDLE, read_bundle};
pub use catalog::{Catalog, Skill};
pub use check::{check, check_provider, check_tool, is_job_id, is_tool_id, is_word_id};
pub use cost::{Amount, Cost, Currency, Money, Rates};
pub use day::Day;
pub use destination::Destination;
pub use example::Example;
pub use fields::{Choice, Field, FieldKind, Fields, TextFormat};
pub use job::{Area, Gives, Job, JobsFile};
pub use named::Named;
pub use origin::{own_origin, own_origin_problems};
pub use place::Place;
pub use problem::Problem;
pub use provider::{
    Access, AccessField, AccessWay, AddressOrigin, ErrorRule, FailureKind, FieldFormat, Grant,
    MailWord, OAuth, OneOrMore, Pace, PeopleSource, Probe, Provider, Resale, Send, Statuses, Terms,
    TokenSend,
};
pub use read::{LARGEST_FILE, read_files, read_provider, read_tool};
pub use recipe::{Recipe, RecipeResult, Rhythm, Schedule, Step};
pub use span::Span;
pub use tool::{
    Answer, AnswerForm, Effect, FollowUp, FollowUpRequest, Method, Next, Per, Price, Request, Runs,
    Tool, Wait,
};

/// The one version of the format this crate reads.
pub const FORMAT: u32 = 1;
