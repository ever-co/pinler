// SPDX-License-Identifier: Apache-2.0
//! The model, and the answers a test set for it.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing, Pieces};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelError, ModelInfo,
    Piece, SchemaSupport,
};
use serde::Deserialize;

use crate::gate::Gates;

/// An error a test makes the model give.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptedError {
    /// Its code, one of those of [`ModelError`].
    pub code: String,
    /// What the log keeps.
    #[serde(default)]
    pub log: Option<String>,
    /// The sentence for a person.
    #[serde(default)]
    pub person: Option<String>,
    /// The wait it names, in seconds.
    #[serde(default)]
    pub wait: Option<u64>,
}

/// One answer a test set: a reply or an error, the pieces of a stream, and the gate that holds it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scripted {
    /// The reply.
    #[serde(default)]
    pub reply: Option<ChatReply>,
    /// The error, in place of a reply.
    #[serde(default)]
    pub error: Option<ScriptedError>,
    /// The pieces a stream sends first. Without them, the words of the reply.
    #[serde(default)]
    pub pieces: Option<Vec<String>>,
    /// The gate that holds the answer, after the pieces, until a test opens it.
    #[serde(default)]
    pub gate: Option<String>,
}

impl Scripted {
    /// A reply.
    #[must_use]
    pub const fn reply(reply: ChatReply) -> Self {
        Self {
            reply: Some(reply),
            error: None,
            pieces: None,
            gate: None,
        }
    }

    /// An error of this kind, with a sentence for a person.
    #[must_use]
    pub fn error(kind: ModelError, person: impl Into<String>) -> Self {
        let error = ScriptedError {
            code: kind.code().to_owned(),
            log: None,
            person: Some(person.into()),
            wait: None,
        };
        Self {
            reply: None,
            error: Some(error),
            pieces: None,
            gate: None,
        }
    }

    /// The same answer, with a wait.
    #[must_use]
    pub fn wait(mut self, seconds: u64) -> Self {
        if let Some(error) = self.error.as_mut() {
            error.wait = Some(seconds);
        }
        self
    }

    /// The same answer, held at a gate.
    #[must_use]
    pub fn held_at(mut self, gate: impl Into<String>) -> Self {
        self.gate = Some(gate.into());
        self
    }

    /// The same answer, its stream in these pieces.
    #[must_use]
    pub fn in_pieces(mut self, pieces: &[&str]) -> Self {
        self.pieces = Some(pieces.iter().map(|piece| (*piece).to_owned()).collect());
        self
    }

    fn problem(&self) -> Option<String> {
        let both = self.reply.is_some() == self.error.is_some();
        if both {
            return Some("an answer has a reply or an error, and only one".to_owned());
        }
        let code = self.error.as_ref().map(|error| error.code.as_str());
        let unknown = code.filter(|code| kind_of(code).is_none());
        unknown.map(|code| format!("{code} is no error of a model"))
    }
}

fn kind_of(code: &str) -> Option<ModelError> {
    ModelError::ALL.into_iter().find(|kind| kind.code() == code)
}

/// What a call asked, with the key of the connection it came through.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    /// The request.
    pub request: ChatRequest,
    /// The key of the connection, as the old fixture kept it.
    pub key: Option<String>,
}

/// A file of answers: a description, models, and the answers in order.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default, rename = "about")]
    _about: Option<String>,
    #[serde(default)]
    description: Option<Description>,
    #[serde(default)]
    models: Vec<ModelInfo>,
    #[serde(default)]
    answers: Vec<Scripted>,
}

#[derive(Debug, Default)]
struct Script {
    answers: VecDeque<Scripted>,
    models: Vec<ModelInfo>,
    asked: Vec<Asked>,
}

#[derive(Debug)]
struct Shared {
    description: Mutex<Description>,
    script: Mutex<Script>,
    gates: Gates,
}

/// A model that answers what a test set. A copy shares the answers, the gates and what was asked.
#[derive(Debug, Clone)]
pub struct FakeModel {
    shared: Arc<Shared>,
    key: Option<String>,
}

impl Default for FakeModel {
    /// One on this computer that follows a schema, calls tools and streams, and reads no picture.
    fn default() -> Self {
        let abilities = Abilities {
            schema: SchemaSupport::Native,
            tools: true,
            streaming: true,
            images: false,
        };
        let description = Description {
            abilities,
            data: DataPolicy::ThisComputer,
            default_model: Some("test-model".to_owned()),
        };
        let shared = Shared {
            description: Mutex::new(description),
            script: Mutex::new(Script::default()),
            gates: Gates::default(),
        };
        Self {
            shared: Arc::new(shared),
            key: None,
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeModel {
    /// One that answers from a file of answers.
    ///
    /// # Errors
    ///
    /// When the file is no file of answers, or one of its answers is set wrong.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let file: File = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let fake = Self::default();
        if let Some(description) = file.description {
            fake.describe_as(description);
        }
        fake.offer(file.models);
        for answer in file.answers {
            fake.then(answer)?;
        }
        Ok(fake)
    }

    /// The same model, reached through a connection with this key.
    #[must_use]
    pub fn connected_with(&self, key: Option<String>) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            key,
        }
    }

    /// Says this about itself from now on.
    pub fn describe_as(&self, description: Description) {
        *locked(&self.shared.description) = description;
    }

    /// Offers these models.
    pub fn offer(&self, models: Vec<ModelInfo>) {
        locked(&self.shared.script).models = models;
    }

    /// Answers this from now on, in place of every answer set before.
    ///
    /// # Errors
    ///
    /// When the answer has both a reply and an error, or neither, or an error no model gives.
    pub fn answer(&self, answer: Scripted) -> Result<(), String> {
        answer.problem().map_or(Ok(()), Err)?;
        let mut script = locked(&self.shared.script);
        script.answers.clear();
        script.answers.push_back(answer);
        Ok(())
    }

    /// Answers this after the answers set before.
    ///
    /// # Errors
    ///
    /// When the answer has both a reply and an error, or neither, or an error no model gives.
    pub fn then(&self, answer: Scripted) -> Result<(), String> {
        answer.problem().map_or(Ok(()), Err)?;
        locked(&self.shared.script).answers.push_back(answer);
        Ok(())
    }

    /// Opens a gate, for every call it holds and every one after.
    pub fn open(&self, gate: &str) {
        self.shared.gates.open(gate);
    }

    /// Whether a call waits at this gate.
    #[must_use]
    pub fn holds(&self, gate: &str) -> bool {
        self.shared.gates.holds(gate)
    }

    /// Every request that reached the model, in order.
    #[must_use]
    pub fn asked(&self) -> Vec<Asked> {
        locked(&self.shared.script).asked.clone()
    }

    fn abilities(&self) -> Abilities {
        locked(&self.shared.description).abilities
    }

    /// Takes the next answer for a request, or refuses what this model cannot do.
    fn next(&self, request: &ChatRequest) -> Answer<Scripted> {
        let abilities = self.abilities();
        if !abilities.tools && !request.tools.is_empty() {
            return Err(ModelError::Refused.error("this model calls no tools"));
        }
        if !abilities.images && request.has_images() {
            return Err(ModelError::Refused.error("this model reads no pictures"));
        }
        let mut script = locked(&self.shared.script);
        let asked = Asked {
            request: request.clone(),
            key: self.key.clone(),
        };
        script.asked.push(asked);
        let more_after = script.answers.len() > 1;
        let next = if more_after {
            script.answers.pop_front()
        } else {
            script.answers.front().cloned()
        };
        next.ok_or_else(|| ModelError::Unavailable.error("no test set an answer for this call"))
    }

    async fn finish(&self, answer: Scripted) -> Answer<ChatReply> {
        if let Some(gate) = answer.gate.as_deref() {
            self.shared.gates.pass(gate).await;
        }
        if let Some(error) = answer.error {
            return Err(error_of(error));
        }
        Ok(answer.reply.unwrap_or_else(|| ChatReply::text("")))
    }
}

fn error_of(scripted: ScriptedError) -> CallError {
    let kind = kind_of(&scripted.code).unwrap_or(ModelError::Unavailable);
    let log = scripted
        .log
        .unwrap_or_else(|| format!("the test made the model fail with {}", scripted.code));
    let mut error = kind.error(log);
    error.person = scripted.person;
    error.wait_seconds = scripted.wait;
    error
}

fn pieces_of(answer: &Scripted) -> Vec<String> {
    if let Some(pieces) = &answer.pieces {
        return pieces.clone();
    }
    let text = answer
        .reply
        .as_ref()
        .map_or_default(|reply| reply.text.as_str());
    text.split_inclusive(' ').map(str::to_owned).collect()
}

#[async_trait]
impl ModelChat for FakeModel {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        Ok(locked(&self.shared.description).clone())
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        let answer = self.next(&request)?;
        self.finish(answer).await
    }

    async fn stream(
        &self,
        _: &Call,
        request: ChatRequest,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        let answer = self.next(&request)?;
        if self.abilities().streaming {
            for text in pieces_of(&answer) {
                pieces.piece(Piece { text }).await?;
            }
        }
        self.finish(answer).await
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        Ok(locked(&self.shared.script).models.clone())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}
