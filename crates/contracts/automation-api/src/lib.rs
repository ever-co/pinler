// SPDX-License-Identifier: Apache-2.0
//! What other modules say to the module `automation`.
//!
//! An automation knows no module. Each one declares what can start an automation, a [`TriggerDecl`], and what an automation
//! can do, an [`ActionDecl`]. The engine asks for the rest: whom an event is about, what a step does with these settings, and
//! to do it. Every question and every answer has a JSON form, so a program outside can bring the same.
//!
//! A module that wants somebody in an automation, or out of all of them, asks [`AutomationEnrol`]. One that has a record with
//! several mails, such as a campaign, asks [`AutomationSeries`] to run them.
//!
//! With the feature `testing` there is a fake of each, and the suite that the fake and the module both pass.

mod action;
mod described;
mod enrol;
mod event;
mod form;
mod refusals;
mod series;
mod step;
#[cfg(feature = "testing")]
pub mod testing;
mod trigger;
mod words;

pub use action::{ActionAsked, ActionDecl, ActionTold, Effect, Runs};
pub use described::{ActionDescribed, Cost, LeavesPinler, Sends, SetOff, StepSender};
pub use enrol::{
    AutomationEnrol, AutomationId, Enrol, EnrolmentId, Leave, LeaveFrom, LeaveReason, Left, MERGED,
    Stands,
};
pub use event::{
    AutomationPaused, EnrolmentFinished, EnrolmentLeft, EnrolmentStarted, SeriesWaits,
    WorkflowPublished,
};
pub use form::{KindOfRecord, Settings, SettingsForm, can_fit, fits};
pub use refusals::{
    already_started, automation_not_found, check_automation, key_in_use, not_running,
    step_not_found, wrong_time_zone,
};
pub use series::{
    ASKED_DAYS_AHEAD, AutomationSeries, ChangeSeries, ClockTime, HOURS_BETWEEN_MAILS,
    LONGEST_SERIES_DAYS, LONGEST_WAIT_DAYS, LeaveOut, LeftOutFor, LetGo, MAX_SERIES_MAILS,
    MAX_SERIES_PAGE, MailAsItIs, MailLeftOut, MailNow, NoClockTime, NoStepId, PageOfSeries,
    PausedFor, PersonStands, ReadSeries, RowOfPlan, STEP_ID_LENGTH, SaveSeries, Saved,
    SeriesAsItIs, SeriesChanged, SeriesMail, SeriesNow, SeriesPeople, SeriesPerson, SeriesState,
    SeriesWait, StartSeries, Started, StepId, StepStands, WhyLeftOut, missing_in,
};
pub use step::{DropPrepared, KEY_LENGTH, PrepareStep, Prepared, RunStep, StepResult};
pub use trigger::{BringsPerson, Start, TriggerAsked, TriggerDecl, TriggerDescribed, TriggerTold};
pub use words::WORDS_LENGTH;
