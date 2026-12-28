// SPDX-License-Identifier: Apache-2.0
//! The engine in the words of the seam `tool.runner@1`: a request becomes a prepared tool, a reading becomes an answer or
//! an error with one of the codes of the seam. Every runner uses these, so they all answer alike.

use ever_pinler_catalog_api::FailureKind;
use ever_pinler_core::contract::CallError;
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, BUSY, Found, INPUT_REFUSED, KEY_REFUSED, OUT_OF_CREDIT, Outcome as Given,
    PROVIDER_FAILED, Priced, REFUSED, RunAnswer, RunRequest, TOO_MANY_REQUESTS,
};
use serde_json::Value;

use crate::answer::{Failure, Outcome};
use crate::credentials::Credentials;
use crate::tool::{PreparedTool, Reading};

/// The tool of a request, ready to run, with the scope its texts are filled from.
pub fn prepare(request: &RunRequest) -> Result<(PreparedTool, Value), CallError> {
    let own_job = request.tool.own_job();
    let job = request.job.as_ref().or(own_job.as_ref());
    let prepared = PreparedTool::read(&request.provider, &request.tool, job)
        .map(|tool| tool.at_rates(request.rates.clone()));
    let tool = prepared.map_err(|errors| {
        let errors = errors
            .iter()
            .map(|(field, error)| format!("{field}: {error}"));
        let log = format!(
            "{}: {}",
            request.tool.id,
            errors.collect::<Vec<_>>().join("; ")
        );
        CallError::permanent(REFUSED, log)
    })?;
    let scope = tool.scope(&request.input, &request.open);
    Ok((tool, scope))
}

/// What one call can cost at most.
#[must_use]
pub fn priced(tool: &PreparedTool, scope: &Value) -> Priced {
    Priced {
        most: tool.most(scope),
        waits: tool.waits(),
        longest_seconds: tool.longest_run().as_secs(),
    }
}

/// A call that is not made, because the files or the input do not give one this runner may send.
#[must_use]
pub fn refused(error: &crate::CallError) -> CallError {
    CallError::permanent(REFUSED, error.to_string())
}

/// The answer of the seam for what the engine read. A tool whose file gives no shape for its answer gives what it read
/// only when `whole` allows it: on the workspace's own key, or from a tool server the workspace runs itself. Anywhere
/// else the whole answer of a service is not shown.
pub fn answered(
    reading: Reading,
    raw: Option<Value>,
    calls: u32,
    credentials: &Credentials,
    whole: bool,
) -> Result<RunAnswer, CallError> {
    let outcome = match reading.outcome {
        Outcome::Found(found) => Given::Found(Found {
            job: found.job.or_else(|| whole.then_some(found.data)),
            rows: found
                .rows
                .map(|rows| u64::try_from(rows).unwrap_or(u64::MAX)),
            total: found.total,
            next: found.next,
            raw,
        }),
        Outcome::Nothing => Given::Nothing,
        Outcome::Failed(failure) => return Err(failed(&failure, credentials)),
        Outcome::Broken(log) => {
            let log = credentials.hidden_in(&log);
            return Err(CallError::permanent(BROKEN_ANSWER, log));
        }
    };
    Ok(RunAnswer {
        outcome,
        cost: reading.cost,
        calls,
    })
}

/// Long work that goes on.
#[must_use]
pub fn working(tool: &PreparedTool, work: String, calls: u32) -> RunAnswer {
    RunAnswer {
        outcome: Given::Working {
            work,
            pause_seconds: tool.pause().as_secs().max(1),
        },
        cost: ever_pinler_catalog_api::Cost::free(),
        calls,
    }
}

/// Whether an answer with this status leaves open what the service did. An answer that refuses the call, and one that
/// asks to come back later, says that nothing was done.
const fn leaves_the_outcome_open(status: u16) -> bool {
    match status {
        408 => true,
        503 | 529 => false,
        _ => !matches!(status, 200..=299 | 400..=499),
    }
}

/// The error of the seam for a failure the service reported. Its own sentence goes to the log, without any credential.
#[must_use]
pub fn failed(failure: &Failure, credentials: &Credentials) -> CallError {
    let said = failure
        .message
        .as_deref()
        .map(|said| credentials.hidden_in(said));
    let log = match &said {
        Some(said) => format!("the service answered {}: {said}", failure.status),
        None => format!("the service answered {}", failure.status),
    };
    if leaves_the_outcome_open(failure.status) {
        return CallError::outcome_unknown(log);
    }
    let mut error = match failure.kind {
        FailureKind::KeyRefused => CallError::halt(KEY_REFUSED, log),
        FailureKind::OutOfCredit => CallError::halt(OUT_OF_CREDIT, log),
        FailureKind::TooManyRequests => CallError::permanent(TOO_MANY_REQUESTS, log),
        FailureKind::Busy => CallError::permanent(BUSY, log),
        FailureKind::InputRefused => CallError::permanent(INPUT_REFUSED, log),
        FailureKind::Failed => CallError::permanent(PROVIDER_FAILED, log),
    };
    error.wait_seconds = failure.wait;
    error
}

#[cfg(test)]
mod tests {
    use ever_pinler_catalog_api::Cost;
    use serde_json::json;

    use super::*;
    use crate::answer::Found as Read;

    fn result_of(whole: bool) -> Option<Value> {
        let read = Read {
            job: None,
            data: json!({ "name": "Example", "plan": "private" }),
            rows: None,
            total: None,
            next: None,
        };
        let reading = Reading {
            outcome: Outcome::Found(read),
            cost: Cost::free(),
        };
        let answered = answered(reading, None, 1, &Credentials::default(), whole);
        match answered.map(|answer| answer.outcome) {
            Ok(Given::Found(found)) => found.job,
            _ => None,
        }
    }

    #[test]
    fn the_whole_answer_of_a_tool_without_a_shape_is_given_only_where_it_may_be() {
        assert_eq!(result_of(false), None, "not on a shared key");
        assert_eq!(
            result_of(true),
            Some(json!({ "name": "Example", "plan": "private" })),
            "on the workspace's own key or tool server"
        );
    }
}
