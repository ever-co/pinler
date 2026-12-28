// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `signals`, `signals.watches@1`.
//!
//! A signal is something that happened at a company or in public and is a reason to look. It has a source and a day, and it
//! is never about a person: no type of this crate has a place for one. A watch is one thing that is looked at again and
//! again. The first look at a thing makes no signal, because what was there before is no news.
//!
//! A module that needs a page, a company or a repository watched asks for it here, names its own record, and hears of what
//! was found by [`ChangeFound`]. It builds no reader, no schedule and no memory of its own.
//!
//! A module that counts something each day offers the count with an [`OwnNumberDecl`]. It is compared with its own past
//! beside the numbers of others.
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod event;
mod figure;
mod kind;
mod own_number;
mod price;
mod refusals;
mod signal;
#[cfg(feature = "testing")]
pub mod testing;
mod watch;
mod watches;

// Days as people and other programs write them, such as `2026-03-02`.
time::serde::format_description!(day, Date, "[year]-[month]-[day]");

pub use event::{ChangeFound, ChangeWithdrawn, outside_events};
pub use figure::{AskFigures, DayFigure, LONGEST_FIGURES, ThingFigures, ThingId};
pub use kind::{InTwo, KindHere, Needs, SignalKind};
pub use own_number::{AskCounts, DayCount, LONGEST_COUNT, OwnNumberDecl};
pub use price::WatchPrice;
pub use refusals::{
    check_watch, key_in_use, kind_does_not_fit, not_set_up, nothing_there, over_limit,
    price_changed, too_many_companies, too_many_watches, watch_exists, watch_not_found,
};
pub use signal::{
    AskAtCompanies, AskFound, AtCompany, Change, FoundSignal, Had, MAX_COMPANIES, MAX_FOUND,
    OutWhy, SignalId, SignalState,
};
pub use watch::{
    Every, Line, MAX_SITES, MAX_WORDS, NewWatch, StartWatch, StopWatch, WORD_LENGTH, Watch,
    WatchId, WatchState, Watched, WatchedKind, WhichCompanies,
};
pub use watches::{KEY_LENGTH, Watches};
