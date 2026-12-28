// SPDX-License-Identifier: Apache-2.0
//! What an attempt leads to. Every rule about trying again stands here.

use std::time::Duration;

use crate::table::{KindRule, PutBack};
use crate::{JobEnd, JobError};

/// How long a job waits before it asks again for something that is away.
const AWAY: Duration = Duration::from_mins(1);

/// The shortest and the longest time another side can make a job wait.
const SHORTEST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_hours(24);

/// When a task comes back after something went wrong, unless its regular turn is sooner.
const TASK_AGAIN: Duration = Duration::from_mins(5);

/// How work came to an end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Its handler returned.
    Over(Result<(), JobError>),
    /// Its handler panicked.
    Panicked,
    /// It used up its time.
    PastLimit,
    /// Another server has the row now.
    Lost,
    /// This server stops.
    Cut,
}

/// What happens with the job.
#[derive(Debug)]
pub(crate) enum Next {
    /// It is done.
    Done,
    /// It goes back into the queue.
    Back(PutBack),
    /// It ends without being done.
    End(JobEnd),
    /// Nothing, it is in other hands.
    Nothing,
}

pub(crate) fn after_attempt(
    rule: &KindRule,
    limit: Duration,
    attempt: u32,
    outcome: Outcome,
) -> Next {
    let again = |log: String, wait: Option<Duration>| match rule.retry.wait_after(attempt) {
        None => Next::End(JobEnd::Failed { log }),
        Some(usual) => Next::Back(PutBack {
            wait: wait.map_or(usual, within_reason),
            log: Some(log),
            ..PutBack::default()
        }),
    };
    // Nobody knows whether the money was spent, so it is not spent again.
    let unless_paid = |log: String, end: JobEnd| {
        if rule.spends_money {
            Next::End(end)
        } else {
            again(log, None)
        }
    };
    let failed = |log: String| JobEnd::Failed { log };
    match outcome {
        Outcome::Over(Ok(())) => Next::Done,
        Outcome::Over(Err(JobError::Retry { log, wait })) => again(log, wait),
        Outcome::Over(Err(JobError::Permanent(log))) => Next::End(failed(log)),
        Outcome::Over(Err(JobError::Database(log))) => unless_paid(log.clone(), failed(log)),
        Outcome::Over(Err(JobError::Waiting(waits_for))) => Next::Back(PutBack {
            wait: AWAY,
            gives_back: true,
            waits_for: Some(waits_for),
            ..PutBack::default()
        }),
        Outcome::Over(Err(JobError::NotNow { why, wait })) => Next::Back(PutBack {
            wait: within_reason(wait),
            gives_back: true,
            log: Some(why),
            ..PutBack::default()
        }),
        Outcome::Panicked => {
            let log = "the handler panicked".to_owned();
            unless_paid(log.clone(), failed(log))
        }
        Outcome::PastLimit => unless_paid(past(limit), JobEnd::PastLimit),
        Outcome::Cut if rule.spends_money => Next::End(JobEnd::PastLimit),
        Outcome::Cut => Next::Back(PutBack {
            gives_back: true,
            ..PutBack::default()
        }),
        Outcome::Lost => Next::Nothing,
    }
}

/// What went wrong with the turn of a task, and when it comes back because of it.
pub(crate) fn after_turn(limit: Duration, outcome: Outcome) -> Option<(String, Duration)> {
    match outcome {
        Outcome::Over(Ok(())) | Outcome::Lost => None,
        Outcome::Over(Err(JobError::NotNow { why, wait })) => Some((why, within_reason(wait))),
        Outcome::Over(Err(JobError::Retry { log, wait })) => {
            Some((log, wait.map_or(TASK_AGAIN, within_reason)))
        }
        Outcome::Over(Err(error)) => Some((error.to_string(), TASK_AGAIN)),
        Outcome::Panicked => Some(("the handler panicked".to_owned(), TASK_AGAIN)),
        Outcome::PastLimit => Some((past(limit), TASK_AGAIN)),
        Outcome::Cut => Some(("the server stopped".to_owned(), SHORTEST)),
    }
}

fn past(limit: Duration) -> String {
    format!("it ran past its limit of {} seconds", limit.as_secs())
}

fn within_reason(wait: Duration) -> Duration {
    wait.clamp(SHORTEST, LONGEST)
}
