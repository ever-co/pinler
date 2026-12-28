// SPDX-License-Identifier: Apache-2.0
//! Destinations: the playbook of a place a product can be listed, the prepared change a person approves, and the
//! contract of a way in, [`DestinationMethod`].
//!
//! The engine that reads playbooks and prepares changes is `crates/libs/destinations`. The module `submissions` and the
//! plugins that hand in entries meet over these types, so one piece of code makes every hash.

mod asking;
mod change;
mod method;
mod pages;
mod playbook;
mod talk;
#[cfg(feature = "testing")]
pub mod testing;
mod words;

pub use asking::{Fetched, Heard, Hearing, Pause, Question, Reply, Step, step};
pub use change::{
    AgentEntry, AgentRouteEntry, Base, Duplicate, EntryProblem, FileWrite, FormAddress, FormText,
    IssueText, Prepared, PreparedChange, ProblemCode, PullRequestText, RegistryEntry, Section,
    TargetFile,
};
pub use method::{
    CheckAsked, DestinationMethod, EarlierPull, FileOver, Handoff, HandoffAsked, ReceiptAsked,
    Refused, SendAsked, Serves, Standing, Stands, TargetAsked, TargetRead,
};
pub use pages::{DestinationPages, PageAsked};
pub use playbook::{
    AgentRoute, Automation, Backlink, Cost, DestinationKind, EarnedStep, EligibilityRule,
    EntryTemplate, Expected, FormField, FormPage, GeneratedText, IssueTemplate, Launch, Method,
    Operator, Ordering, Plan, Playbook, Policy, PullRequestTemplate, Registry, Requirement, Review,
    Search, Sections, SignIn, Target, Throughput,
};
pub use talk::{
    Answering, MOST_QUESTIONS, Talk, asked_twice, is_named, is_served, not_named,
    too_many_questions,
};
pub use words::{EntryProfile, ListingPage, PageState, ProductLink, Receipt};
