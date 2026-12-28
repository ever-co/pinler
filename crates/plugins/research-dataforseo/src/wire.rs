// SPDX-License-Identifier: Apache-2.0
//! The calls to the supplier in the form of its public documentation (read on 2026-12-23), and what its answers mean.
//!
//! One request holds one task. The supplier answers nearly every request with the status 200 and says in the body, once
//! for the request and once for its task, whether it worked.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_stable_json::number_text;
use ever_pinler_supplier_evidence::values::number;
use ever_pinler_supplier_evidence::{limits, read_object, refused};
use serde_json::{Map, Value};
use url::Url;

use crate::{HOST, LOGIN_FIELD, PASSWORD_FIELD};

/// The supplier did what it was asked.
const DONE: u64 = 20_000;
/// It looked and has no rows.
pub(crate) const NO_ROWS: u64 = 40_102;
/// It found some of the pages it was asked for and charges for those.
pub(crate) const SOME_PAGES: u64 = 40_106;

/// What a failure calls the supplier.
const SUPPLIER: &str = "Data supplier";
const NOT_ONE_TASK: &str = "The data supplier returned an invalid task envelope.";

pub(crate) type Row = Map<String, Value>;

/// The members of a question.
pub(crate) fn members<const N: usize>(members: [(&str, Value); N]) -> Row {
    let members = members.into_iter();
    members
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// The account a question is asked with. Its value is never shown.
pub(crate) struct Account(String);

impl Account {
    /// The account of the handle, or that it is not complete.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let login = filled(host, LOGIN_FIELD)?;
        let password = filled(host, PASSWORD_FIELD)?;
        let pair = STANDARD.encode(format!("{login}:{password}"));
        Ok(Self(format!("Basic {pair}")))
    }
}

fn filled<'a>(host: &'a HostHandle, field: &str) -> Answer<&'a str> {
    let value = host.secret(field).map_or("", |secret| secret.reveal());
    if value.is_empty() {
        let log = format!("the account has no {field}");
        return Err(CallError::halt("not_configured", log));
    }
    Ok(value)
}

/// One question.
#[derive(Debug)]
pub(crate) struct Question {
    /// Where it goes.
    pub(crate) path: String,
    /// What it says.
    pub(crate) body: Row,
    /// How long the answer may take.
    pub(crate) timeout_ms: u64,
    /// The end of a task that is an answer too, beside [`DONE`].
    pub(crate) also: Option<u64>,
}

/// What came back.
pub(crate) struct Reply {
    /// The task of the question.
    pub(crate) task: Row,
    /// The whole answer as it was sent.
    pub(crate) body: Vec<u8>,
}

impl Question {
    /// Sends it once and reads the task of its answer.
    pub(crate) async fn ask(&self, host: &HostHandle) -> Answer<Reply> {
        let request = self.request(&Account::of(host)?)?;
        let answer = host.http()?.send(request).await?;
        if !answer.is_success() {
            return Err(refused(SUPPLIER, &answer));
        }
        let body = answer.body.0;
        let task = only_task(read_object(SUPPLIER, &body)?, self.also)?;
        Ok(Reply { task, body })
    }

    fn request(&self, account: &Account) -> Answer<HttpRequest> {
        let address = Url::parse(&format!("https://{HOST}/v3/{}", self.path));
        let address =
            address.map_err(|error| CallError::permanent("invalid_address", error.to_string()))?;
        let one_task = Value::from(vec![Value::from(self.body.clone())]);
        let request = HttpRequest::new(Method::Post, address)
            .header("authorization", &account.0)
            .json(&one_task)
            .options(limits(self.timeout_ms));
        Ok(request)
    }
}

/// The one task of an answer.
fn only_task(mut reply: Row, also: Option<u64>) -> Answer<Row> {
    let whole = reply.get("status_code").cloned();
    let mut tasks = match reply.get_mut("tasks").map(Value::take) {
        Some(Value::Array(tasks)) => tasks,
        _ => Vec::new(),
    };
    let task = tasks.pop().filter(|_| tasks.is_empty());
    let Some(Value::Object(task)) = task else {
        return Err(CallError::permanent("unreadable_answer", NOT_ONE_TASK));
    };
    if !is(whole.as_ref(), DONE) {
        return Err(not_done(whole.as_ref()));
    }
    let status = task.get("status_code");
    if is(status, DONE) || also.is_some_and(|also| is(status, also)) {
        return Ok(task);
    }
    Err(not_done(status))
}

fn is(status: Option<&Value>, code: u64) -> bool {
    code_of(status) == Some(code)
}

pub(crate) fn code_of(status: Option<&Value>) -> Option<u64> {
    number(status)?.as_u64()
}

/// A task that did not end well. The supplier's own words can repeat the question, so only its number is kept.
///
/// Only a task that costs nothing may be sent again. The supplier says so of 40107, in its list of errors, and of 40101,
/// whose cost it refunds in full, on its help page "What does the 40101 error mean?" (both read on 2026-12-24). A limit,
/// 40202, 40205 or 40209, is read as a task that was turned away before it began, as the status 429 is; the list says
/// nothing about its price. It says nothing either about the other failures on the side of the supplier, also where it
/// advises to set the task again, so these are not sent twice.
fn not_done(status: Option<&Value>) -> CallError {
    let said = match status {
        None => "undefined".to_owned(),
        Some(Value::Number(status)) => status.as_f64().map_or_default(number_text),
        Some(Value::String(status)) => status.clone(),
        Some(other) => other.to_string(),
    };
    let log = format!("Data supplier did not complete this task (status {said}).");
    match code_of(status) {
        // The login, the money, a limit the owner of the account set, or an address he did not let in.
        Some(40_100 | 40_104 | 40_200 | 40_201 | 40_203 | 40_204 | 40_207 | 40_208 | 40_210) => {
            CallError::halt("account_refused", log)
        }
        Some(40_101 | 40_107 | 40_202 | 40_205 | 40_209) => CallError::retry("supplier_busy", log),
        Some(40_103 | 50_000..=50_099 | 50_300..=50_499) => CallError::outcome_unknown(log),
        _ => CallError::permanent("not_done", log),
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use serde_json::json;

    use super::*;

    fn read(reply: Value, also: Option<u64>) -> Answer<Row> {
        let reply = serde_json::from_value(reply).expect("an object");
        only_task(reply, also)
    }

    fn with_task(status: &Value) -> Value {
        json!({ "status_code": 20000, "tasks": [{ "id": "task-1", "status_code": status }] })
    }

    #[test]
    fn an_answer_has_exactly_one_task() {
        assert!(read(with_task(&json!(20000)), None).is_ok());
        assert!(read(with_task(&json!(20000.0)), None).is_ok());
        let task = json!({ "status_code": 20000 });
        for tasks in [
            Value::Null,
            json!([]),
            json!([task, task]),
            json!([task, "note"]),
            json!([1]),
            json!({ "0": task }),
        ] {
            let refused = read(
                json!({ "status_code": 20000, "tasks": tasks }),
                Some(NO_ROWS),
            );
            assert_eq!(refused.expect_err("no task").log, NOT_ONE_TASK, "{tasks}");
        }
    }

    #[test]
    fn another_end_of_a_task_is_an_answer_only_where_it_is_expected() {
        for end in [NO_ROWS, SOME_PAGES] {
            assert!(read(with_task(&json!(end)), Some(end)).is_ok());
            assert!(read(with_task(&json!(end)), None).is_err());
        }
        let refused = read(with_task(&json!(NO_ROWS)), Some(SOME_PAGES)).expect_err("no rows");
        assert_eq!(
            refused.log,
            "Data supplier did not complete this task (status 40102)."
        );
        let whole = json!({ "status_code": 40102, "tasks": [{ "status_code": 20000 }] });
        let whole = read(whole, Some(NO_ROWS));
        assert!(whole.is_err(), "the request itself failed");
    }

    #[test]
    fn a_failure_says_whether_a_person_has_to_act_and_whether_another_try_can_help() {
        let kind = |status: Value| {
            read(with_task(&status), Some(NO_ROWS))
                .expect_err("a failure")
                .kind
        };
        for halted in [40100, 40104, 40200, 40201, 40203, 40207, 40210] {
            assert_eq!(kind(json!(halted)), Failure::Halt, "{halted}");
        }
        for later in [40101, 40107, 40202, 40205, 40209] {
            assert_eq!(kind(json!(later)), Failure::Retry, "{later}");
        }
        for unknown in [40103, 50000, 50001, 50301, 50303, 50401] {
            let error = read(with_task(&json!(unknown)), None).expect_err("a failure");
            assert_eq!(error.code, "outcome_unknown", "{unknown}");
            assert_eq!(error.kind, Failure::Permanent, "{unknown}");
        }
        for never in [
            json!(40501),
            json!(50100),
            json!("20000"),
            Value::Null,
            json!(20000.5),
        ] {
            assert_eq!(kind(never.clone()), Failure::Permanent, "{never}");
        }
    }

    #[test]
    fn the_status_is_named_as_the_old_sentence_named_it() {
        let said = |reply: Value| read(reply, None).expect_err("a failure").log;
        assert_eq!(
            said(json!({ "tasks": [{ "status_code": 20000 }] })),
            "Data supplier did not complete this task (status undefined)."
        );
        assert_eq!(
            said(with_task(&json!(40501.0))),
            "Data supplier did not complete this task (status 40501)."
        );
        assert_eq!(
            said(with_task(&Value::Null)),
            "Data supplier did not complete this task (status null)."
        );
    }
}
