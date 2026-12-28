// SPDX-License-Identifier: Apache-2.0
//! What the module `attribution` answers, and what other modules declare for it.
//!
//! A goal is something that should happen, such as a trial that starts. A result is one time that it happened. The service
//! `attribution.goals@1` says how many there were and what people followed before. It never says that one thing led to
//! another: [`came_from`](RecordFigures::came_from) means that each step can be shown, and
//! [`came_after`](RecordFigures::came_after) only that it was later.
//!
//! A module whose records bring people says so with a [`WayDecl`], and one that knows what somebody got, followed or
//! answered with a [`TrailDecl`]. Every number is a [`Measure`]: a number with its source, or the reason why there is none.

mod days;
mod event;
mod figures;
mod goal;
mod goals;
mod measure;
mod refusals;
mod told;
mod trail;
mod way;

#[cfg(feature = "testing")]
pub mod testing;

pub use days::{Days, LONGEST_DAYS};
pub use event::{ConversionRecorded, ConversionTakenBack, Via, outside_events};
pub use ever_pinler_inbox_api::GroupId;
pub use ever_pinler_people_api::SnapshotId;
pub use ever_pinler_site_data_api::figures::Money;
pub use figures::{
    About, AskGroups, AskReached, AskRecords, ComeAfter, DayFigure, GroupFigures, GroupsTold,
    MAX_ABOUT, MAX_ASKED, Reached, RecordAnswer, RecordFigures, RecordTold, RecordsTold, Verdict,
};
pub use goal::{
    CountedBy, Goal, GoalId, GoalState, Health, LONGEST_WINDOW, MAX_GOALS, MOST_WANTED, ResultId,
    Rule, WHAT_LENGTH, Worth,
};
pub use goals::Goals;
pub use measure::{
    Because, Before, Figure, MAX_MEASURES, Measure, MeasureTold, NotMeasured, PercentRange,
};
pub use refusals::{goal_not_found, no_project_goal, not_measured, people_not_kept};
pub use told::{AskWays, NotKnown, Reason, Sums, WayRow, WaysTold, WhyUnknown};
pub use trail::{
    Arrival, ArrivalMarks, LONGEST_PATH, MAX_CONTACTS, MAX_STEPS, StepHow, TrailAsked, TrailDecl,
    TrailStep,
};
pub use way::{
    Happening, HappeningKind, MAX_HAPPENINGS, MAX_PLACES, MAX_RECORDS, Owner, Thing, Way, WayAsked,
    WayDecl, WayRead, WayRecord, WayTold,
};
