// SPDX-License-Identifier: Apache-2.0
//! A writing model that gives recorded answers in order, and keeps what it was asked.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing, Pieces};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelError, ModelInfo,
    Piece, SchemaSupport,
};
use serde::Deserialize;

/// An answer as the file keeps it: a reply, or an error with the sentence of the model.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Recorded {
    Reply(ChatReply),
    Refusal { person: String },
}

#[derive(Debug, Deserialize)]
struct File {
    answers: Vec<Recorded>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct RecordedModel {
    answers: Arc<Mutex<VecDeque<Recorded>>>,
    asked: Arc<Mutex<Vec<ChatRequest>>>,
}

impl RecordedModel {
    pub(super) fn from_file(text: &str) -> Self {
        let file: File = serde_json::from_str(text).unwrap_or(File {
            answers: Vec::new(),
        });
        Self {
            answers: Arc::new(Mutex::new(file.answers.into())),
            asked: Arc::default(),
        }
    }

    /// Gives this reply after the recorded ones, for a request a test can only write once it knows the ids in it.
    pub(super) fn reply_next(&self, reply: ChatReply) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(Recorded::Reply(reply));
    }

    pub(super) fn asked(&self) -> Vec<ChatRequest> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl ModelChat for RecordedModel {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        let abilities = Abilities {
            schema: SchemaSupport::Native,
            tools: false,
            streaming: false,
            images: false,
        };
        Ok(Description {
            abilities,
            data: DataPolicy::ThisComputer,
            default_model: Some("recorded".to_owned()),
        })
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        let next = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        match next {
            Some(Recorded::Reply(reply)) => Ok(reply),
            Some(Recorded::Refusal { person }) => {
                Err(ModelError::Refused.error("declined").person(person))
            }
            None => Err(ModelError::Unavailable.error("no answer was recorded for this call")),
        }
    }

    async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        _: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.complete(call, request).await
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        Ok(Vec::new())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}
