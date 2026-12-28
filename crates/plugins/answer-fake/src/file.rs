// SPDX-License-Identifier: Apache-2.0
//! The file an engine answers from: its routes, how long a question takes, and the answers it gives.

use std::collections::BTreeSet;

use ever_pinler_answer_engine_api::{EngineAnswer, Route, Routes, answer_problems, route_problems};
use ever_pinler_core::contract::CallError;
use serde::Deserialize;

/// How long a question takes, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Seconds {
    /// Asked at once.
    pub fast: u32,
    /// Asked through the slow queue.
    pub slow: u32,
}

/// How a recorded question fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fails {
    /// Try again later.
    Retry,
    /// It never works.
    Permanent,
    /// Nothing works with this account until a person acts.
    Halt,
}

impl Fails {
    /// The error, for the log.
    #[must_use]
    pub fn error(self, engine: &str) -> CallError {
        let log = format!("{engine} failed as its file says");
        match self {
            Self::Retry => CallError::retry("recorded_failure", log),
            Self::Permanent => CallError::permanent("recorded_failure", log),
            Self::Halt => CallError::halt("recorded_failure", log),
        }
    }
}

/// One recorded answer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recorded {
    /// The route.
    pub engine: String,
    /// The question it answers, in any case. Without one it answers every other question of the route.
    #[serde(default)]
    pub prompt: Option<String>,
    /// The answer.
    pub answer: EngineAnswer,
    /// It fails in this way instead.
    #[serde(default)]
    pub fails: Option<Fails>,
}

/// A whole file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineFile {
    /// How long a question takes.
    pub seconds: Seconds,
    /// The routes.
    pub routes: Vec<Route>,
    /// The answers.
    pub answers: Vec<Recorded>,
}

impl EngineFile {
    /// The file this text holds.
    ///
    /// # Errors
    ///
    /// When it is no such file, or it contradicts itself.
    pub fn read(text: &str) -> Result<Self, String> {
        let file: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let problems = file.problems();
        if problems.is_empty() {
            return Ok(file);
        }
        Err(problems.join("; "))
    }

    fn problems(&self) -> Vec<String> {
        let routes = Routes {
            routes: self.routes.clone(),
        };
        let mut problems = route_problems(&routes);
        let mut questions = BTreeSet::new();
        for recorded in &self.answers {
            let Some(route) = routes.find(&recorded.engine) else {
                problems.push(format!(
                    "an answer of {}, which is no route",
                    recorded.engine
                ));
                continue;
            };
            let prompt = recorded
                .prompt
                .as_deref()
                .map(|one| one.trim().to_lowercase());
            if !questions.insert((recorded.engine.as_str(), prompt.clone())) {
                problems.push(format!("two answers of {} to {prompt:?}", recorded.engine));
            }
            let found = answer_problems(route, &recorded.answer);
            problems.extend(
                found
                    .into_iter()
                    .map(|one| format!("{}: {one}", recorded.engine)),
            );
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_contradicts_itself_is_refused_by_what_is_wrong() {
        let route = r#"{ "id": "chat", "title": "Chat", "kind": "model", "places": { "reach": "anywhere" },
            "searches": "not_offered", "price": { "fast_micros": 1 } }"#;
        let answer =
            r#"{ "text": "x", "format": "plain", "searches": { "state": "not_offered" } }"#;
        let file = |answers: &str| {
            format!(
                r#"{{ "seconds": {{ "fast": 1, "slow": 2 }}, "routes": [{route}], "answers": [{answers}] }}"#
            )
        };
        let cases = [
            (
                format!(r#"{{ "engine": "other", "answer": {answer} }}"#),
                "an answer of other, which is no route",
            ),
            (
                format!(r#"{{ "engine": "chat", "answer": {answer} }}, {{ "engine": "chat", "answer": {answer} }}"#),
                "two answers of chat to None",
            ),
            (
                r#"{ "engine": "chat", "answer": { "text": "x", "format": "plain", "searches": { "state": "shown" } } }"#.to_owned(),
                "chat: the searches are Shown where the route says NotOffered",
            ),
        ];
        for (answers, expected) in cases {
            assert_eq!(EngineFile::read(&file(&answers)), Err(expected.to_owned()));
        }
        let good = format!(r#"{{ "engine": "chat", "prompt": "A", "answer": {answer} }}"#);
        assert!(EngineFile::read(&file(&good)).is_ok());
    }
}
