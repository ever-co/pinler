// SPDX-License-Identifier: Apache-2.0
//! Compares a function with what the old one answered to the same input. For tests only: add it to
//! `[dev-dependencies]`.
//!
//! The case files stand in `tests/golden/<folder>/<name>.json` and are written by the generator of their folder. A test
//! names the file without its ending and takes the arguments of the old function as a tuple. The file becomes part of the
//! test, so a test runs again when its cases change:
//!
//! ```
//! use ever_pinler_golden_cases::{GoldenError, cases, check};
//!
//! fn main() -> Result<(), GoldenError> {
//!     check(cases!("keyword-score/suggestion-score"), |(candidate,): (serde_json::Value,)| {
//!         let volume = candidate["volume"].as_f64().unwrap_or(10.0);
//!         let difficulty = candidate["difficulty"].as_f64().unwrap_or(50.0);
//!         let weight = if candidate["kind"] == "keyword-gap" { 1.5 } else { 1.0 };
//!         volume / (difficulty + 10.0) * weight
//!     })
//! }
//! ```

#[cfg(feature = "destinations")]
mod destinations;
mod long;

use std::convert::Infallible;
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(feature = "destinations")]
pub use destinations::legacy_destinations;
pub use long::{CaseText, json_digest, with_digests};

const SHOWN: usize = 10;

/// Why a function does not stand for the old one.
#[derive(thiserror::Error)]
pub enum GoldenError {
    /// The case file or one of its inputs has another form than the test expects.
    #[error("{0} has another form than the test expects: {1}")]
    Form(String, serde_json::Error),
    /// The case file proves nothing.
    #[error("{0} holds no case")]
    Empty(String),
    /// Some answers are not those of the old function.
    #[error("{file}: {count} of {of} answers differ{}", shown(.first))]
    Different {
        /// The case file.
        file: String,
        /// How many answers differ.
        count: usize,
        /// How many cases there are.
        of: usize,
        /// The first ones that differ, in words.
        first: Vec<String>,
    },
}

/// A failed test prints its error this way, so the sentence is all it shows.
impl fmt::Debug for GoldenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

fn shown(first: &[String]) -> String {
    let lines = std::iter::once("").chain(first.iter().map(String::as_str));
    lines.collect::<Vec<&str>>().join("\n  ")
}

#[derive(Deserialize)]
struct CaseFile {
    cases: Vec<Case>,
}

/// The old function either returned `output` or failed with `error`.
#[derive(Deserialize)]
struct Case {
    input: Value,
    output: Option<Value>,
    error: Option<String>,
}

/// The calls an old test made, in place of cases.
#[derive(Deserialize)]
struct CallFile {
    calls: Vec<Call>,
}

#[derive(Deserialize)]
struct Call {
    call: String,
    #[serde(flatten)]
    case: Case,
}

/// A case file with its name, as [`cases!`] makes it.
#[derive(Clone, Copy)]
pub struct Cases<'a> {
    /// The folder and name under `tests/golden`, without the ending.
    pub file: &'a str,
    /// What the file holds.
    pub text: &'a str,
}

/// Reads `tests/golden/<name>.json` into the test, for a crate in `crates/libs`, `crates/modules` or `crates/plugins`.
/// A crate in another place makes its [`Cases`] with `include_str!`.
#[macro_export]
macro_rules! cases {
    ($file:literal) => {
        $crate::Cases {
            file: $file,
            text: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../tests/golden/",
                $file,
                ".json"
            )),
        }
    };
}

/// Checks a function that always answers.
pub fn check<I, O>(cases: Cases<'_>, run: impl Fn(I) -> O) -> Result<(), GoldenError>
where
    I: DeserializeOwned,
    O: Serialize,
{
    check_refusals(cases, |input| Ok::<O, Infallible>(run(input)))
}

/// Checks a function that can refuse its input. A refusal must read like the message of the old error.
pub fn check_refusals<I, O, E>(
    Cases { file, text }: Cases<'_>,
    run: impl Fn(I) -> Result<O, E>,
) -> Result<(), GoldenError>
where
    I: DeserializeOwned,
    O: Serialize,
    E: fmt::Display,
{
    let CaseFile { cases } =
        serde_json::from_str(text).map_err(|error| GoldenError::Form(file.to_owned(), error))?;
    compare(file, &cases, run)
}

/// Checks a function against every call the old tests made of the one it replaces. The file lists `calls`, each with
/// the name of the old function.
pub fn check_calls<I, O, E>(
    Cases { file, text }: Cases<'_>,
    function: &str,
    run: impl Fn(I) -> Result<O, E>,
) -> Result<(), GoldenError>
where
    I: DeserializeOwned,
    O: Serialize,
    E: fmt::Display,
{
    let CallFile { calls } =
        serde_json::from_str(text).map_err(|error| GoldenError::Form(file.to_owned(), error))?;
    let of_function = calls.into_iter().filter(|call| call.call == function);
    let cases: Vec<Case> = of_function.map(|call| call.case).collect();
    compare(&format!("{file}, {function}"), &cases, run)
}

fn compare<I, O, E>(
    file: &str,
    cases: &[Case],
    run: impl Fn(I) -> Result<O, E>,
) -> Result<(), GoldenError>
where
    I: DeserializeOwned,
    O: Serialize,
    E: fmt::Display,
{
    let form = |error| GoldenError::Form(file.to_owned(), error);
    if cases.is_empty() {
        return Err(GoldenError::Empty(file.to_owned()));
    }
    let mut first = Vec::new();
    let mut count = 0;
    for case in cases {
        let input = serde_json::from_value(case.input.clone()).map_err(form)?;
        let new = match run(input) {
            Ok(output) => Ok(serde_json::to_value(output).map_err(form)?),
            Err(error) => Err(error.to_string()),
        };
        if is_old_answer(case, &new) {
            continue;
        }
        count += 1;
        if first.len() < SHOWN {
            first.push(difference(case, &new));
        }
    }
    if count == 0 {
        return Ok(());
    }
    Err(GoldenError::Different {
        file: file.to_owned(),
        count,
        of: cases.len(),
        first,
    })
}

fn is_old_answer(case: &Case, new: &Result<Value, String>) -> bool {
    match (new, &case.error) {
        (Ok(new), None) => same(new, case.output.as_ref().unwrap_or(&Value::Null)),
        (Err(new), Some(old)) => new == old,
        _ => false,
    }
}

fn difference(case: &Case, new: &Result<Value, String>) -> String {
    let old = match &case.error {
        Some(error) => format!("the error {error:?}"),
        None => case.output.as_ref().unwrap_or(&Value::Null).to_string(),
    };
    let new = match new {
        Ok(output) => output.to_string(),
        Err(error) => format!("the error {error:?}"),
    };
    format!("{}\n    old: {old}\n    new: {new}", case.input)
}

/// Numbers are equal by their value: the old language has one kind of number and writes 1.0 as 1.
fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left.as_f64() == right.as_f64(),
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| same(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(name, value)| right.get(name).is_some_and(|old| same(value, old)))
        }
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: Cases<'_> = Cases {
        file: "folder/name",
        text: r#"{"from":["a.ts"],"cases":[
        {"input":["a",2],"output":{"text":"aa","length":2}},
        {"input":["b",1],"output":{"text":"b","length":1}},
        {"input":["",1],"error":"Enter a text."}
    ]}"#,
    };

    #[derive(Serialize)]
    struct Repeated {
        text: String,
        length: f64,
    }

    fn repeat(text: &str, times: usize) -> Result<Repeated, &'static str> {
        if text.is_empty() {
            return Err("Enter a text.");
        }
        Ok(Repeated {
            text: text.repeat(times),
            length: f64::from(u32::try_from(times).unwrap()),
        })
    }

    #[test]
    fn accepts_the_old_answers_and_the_old_refusal() {
        check_refusals(CASES, |(text, times): (String, usize)| repeat(&text, times)).unwrap();
    }

    #[test]
    fn names_every_answer_that_differs() {
        let error = check_refusals(CASES, |(text, _): (String, usize)| repeat(&text, 1));
        let message = format!("{:?}", error.unwrap_err());
        assert!(
            message.starts_with("folder/name: 1 of 3 answers differ\n  [\"a\",2]"),
            "{message}"
        );
        assert!(
            message.contains("old: {\"length\":2,\"text\":\"aa\"}"),
            "{message}"
        );
    }

    #[test]
    fn a_file_of_calls_is_read_by_function() {
        const CALLS: Cases<'_> = Cases {
            file: "folder/calls",
            text: r#"{"calls":[
            {"test":"one","step":1,"call":"repeat","input":["a",2],"output":{"text":"aa","length":2}},
            {"test":"one","step":2,"call":"other","input":[],"output":1}
        ]}"#,
        };
        let run = |(text, times): (String, usize)| repeat(&text, times);
        check_calls(CALLS, "repeat", run).unwrap();
        let none = check_calls(CALLS, "absent", run).unwrap_err().to_string();
        assert_eq!(none, "folder/calls, absent holds no case");
    }

    #[test]
    fn a_refusal_with_other_words_differs() {
        let run = |(text, times): (String, usize)| repeat(&text, times).map_err(|_| "No text.");
        let message = check_refusals(CASES, run).unwrap_err().to_string();
        assert!(
            message.contains("old: the error \"Enter a text.\""),
            "{message}"
        );
    }

    #[test]
    fn an_answer_where_the_old_function_failed_differs() {
        let error = check_refusals(CASES, |(text, times): (String, usize)| {
            Ok::<_, Infallible>(repeat(&text, times).ok())
        });
        assert!(error.unwrap_err().to_string().contains("1 of 3"));
    }

    #[test]
    fn a_file_without_cases_proves_nothing() {
        let error = check(
            Cases {
                text: r#"{"cases":[]}"#,
                ..CASES
            },
            |(): ()| 1,
        );
        assert!(matches!(error, Err(GoldenError::Empty(_))));
    }
}
