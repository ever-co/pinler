// SPDX-License-Identifier: Apache-2.0
//! How a method asks. A method reaches nothing by itself: it gets the task with what was answered so far, and gives back
//! its result or the next question. The program that runs it answers the question and calls it again, so it decides about
//! every single one. A method is written as plain code all the same: [`Hearing`] replays the answers it has and stops at
//! the first question without one.

use std::slice::Iter;

use ever_pinler_core::contract::{
    Answer, CallError, Contract, ContractRef, read_answer, write_json,
};
use ever_pinler_core::name::OperationName;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One thing a method needs from outside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Question {
    /// One operation of another contract, which the manifest of the plugin names under `uses`.
    Call {
        /// The contract.
        contract: ContractRef,
        /// Its operation.
        operation: OperationName,
        /// The input in its JSON form.
        input: Value,
    },
    /// A public address to read. The manifest of the plugin names its host under `net.http`. The answer is a
    /// [`Fetched`].
    Get {
        /// The address.
        url: String,
    },
}

/// What an address answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Fetched {
    /// The status.
    pub status: u16,
    /// The text.
    pub body: String,
}

/// The answer to a question: the output of the operation in its JSON form, or why there is none.
pub type Reply = Result<Value, CallError>;

/// A question with its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Heard {
    /// What the method asked.
    pub question: Question,
    /// What came back.
    pub answer: Reply,
}

/// What a method gives back for a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "step", content = "value", rename_all = "kebab-case")]
pub enum Step<T> {
    /// It needs this answered first.
    Ask(Question),
    /// It is done.
    Done(T),
}

/// Why the plain code of a method stops before its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pause {
    /// The next question has no answer yet.
    Ask(Question),
    /// Something failed.
    Failed(CallError),
}

impl From<CallError> for Pause {
    fn from(error: CallError) -> Self {
        Self::Failed(error)
    }
}

/// The answers a method has, given out in the order it asks for them.
#[derive(Debug)]
pub struct Hearing<'a> {
    heard: Iter<'a, Heard>,
}

impl<'a> Hearing<'a> {
    /// The answers of one task.
    #[must_use]
    pub fn of(heard: &'a [Heard]) -> Self {
        Self {
            heard: heard.iter(),
        }
    }

    /// The answer of another contract.
    ///
    /// # Errors
    ///
    /// The question when it has no answer yet, or why the call failed.
    pub fn call<C, I, O>(&mut self, operation: &str, input: &I) -> Result<O, Pause>
    where
        C: Contract + ?Sized,
        I: Serialize,
        O: DeserializeOwned,
    {
        let operation = OperationName::parse(operation)
            .map_err(|error| CallError::permanent("bad_operation", error.to_string()))?;
        let question = Question::Call {
            contract: C::CONTRACT,
            operation,
            input: write_json(input)?,
        };
        Ok(read_answer(self.reply(question)?)?)
    }

    /// What a public address answers.
    ///
    /// # Errors
    ///
    /// The question when it has no answer yet, or why the address could not be read.
    pub fn get(&mut self, url: impl Into<String>) -> Result<Fetched, Pause> {
        let question = Question::Get { url: url.into() };
        Ok(read_answer(self.reply(question)?)?)
    }

    fn reply(&mut self, question: Question) -> Result<Value, Pause> {
        let Some(heard) = self.heard.next() else {
            return Err(Pause::Ask(question));
        };
        if heard.question != question {
            let log = "the method asked something else than before for the same task";
            return Err(CallError::permanent("other_question", log).into());
        }
        heard.answer.clone().map_err(Pause::Failed)
    }
}

/// What a method answers when its plain code ended or stopped.
///
/// # Errors
///
/// Why the task failed.
pub fn step<T>(outcome: Result<T, Pause>) -> Answer<Step<T>> {
    match outcome {
        Ok(done) => Ok(Step::Done(done)),
        Err(Pause::Ask(question)) => Ok(Step::Ask(question)),
        Err(Pause::Failed(error)) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn two_pages(heard: &[Heard]) -> Answer<Step<u16>> {
        let mut hearing = Hearing::of(heard);
        let mut read = || -> Result<u16, Pause> {
            let first = hearing.get("https://shelf.test/one")?;
            let second = hearing.get("https://shelf.test/two")?;
            Ok(first.status + second.status)
        };
        step(read())
    }

    fn page(url: &str, status: u16) -> Heard {
        Heard {
            question: Question::Get {
                url: url.to_owned(),
            },
            answer: Ok(json!({ "status": status, "body": "" })),
        }
    }

    #[test]
    fn plain_code_stops_at_the_first_question_without_an_answer() {
        let asked = |url: &str| {
            Ok(Step::Ask(Question::Get {
                url: url.to_owned(),
            }))
        };
        assert_eq!(two_pages(&[]), asked("https://shelf.test/one"));
        let first = page("https://shelf.test/one", 200);
        assert_eq!(
            two_pages(std::slice::from_ref(&first)),
            asked("https://shelf.test/two")
        );
        let second = page("https://shelf.test/two", 4);
        assert_eq!(two_pages(&[first, second]), Ok(Step::Done(204)));
    }

    #[test]
    fn an_answer_that_failed_ends_the_task_with_its_own_reason() {
        let failed = Heard {
            answer: Err(CallError::retry("host_down", "no answer").person("Try again later.")),
            ..page("https://shelf.test/one", 0)
        };
        let error = two_pages(&[failed]).expect_err("a failure");
        assert_eq!(error.code, "host_down");
        assert_eq!(error.person.as_deref(), Some("Try again later."));
    }

    #[test]
    fn an_answer_to_another_question_is_never_used() {
        let other = page("https://shelf.test/another", 200);
        let error = two_pages(&[other]).expect_err("a failure");
        assert_eq!(error.code, "other_question");
    }

    #[test]
    fn a_step_that_is_done_with_nothing_reads_back() {
        let done: Step<Option<String>> = Step::Done(None);
        let written = serde_json::to_value(&done).expect("JSON");
        let read: Step<Option<String>> = serde_json::from_value(written).expect("a step");
        assert_eq!(read, done);
    }
}
