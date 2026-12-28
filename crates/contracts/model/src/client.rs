// SPDX-License-Identifier: Apache-2.0
//! What a module calls a model through. It says the sentences of the old list of writing models, in its order: a model
//! nobody offers first, then one the workspace did not connect, and it never calls a model that is not connected.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError, Nothing, Pieces};

use crate::{ChatReply, ChatRequest, Description, ModelChat, ModelError, ModelInfo, Piece};

/// What a person reads when the model chosen is not offered here.
pub const UNKNOWN_MODEL: &str = "Unknown writing model.";

/// What a person reads when the workspace has not connected the model chosen.
pub const NOT_CONNECTED: &str = "Connect this writing model with an API key first.";

/// Why the model chosen cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// Nothing in this installation offers it.
    Unknown,
    /// The workspace, and the operator in its place, gave no key for it.
    NotConnected,
}

/// A model a module may call.
#[derive(Clone)]
pub struct ModelClient(Arc<dyn ModelChat>);

impl std::fmt::Debug for ModelClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ModelClient")
    }
}

impl ModelClient {
    /// The client of the model a module looked up, or the error a person reads.
    pub fn new(found: Result<Arc<dyn ModelChat>, Missing>) -> Answer<Self> {
        match found {
            Ok(model) => Ok(Self(model)),
            Err(Missing::Unknown) => Err(unknown()),
            Err(Missing::NotConnected) => Err(not_connected()),
        }
    }

    /// What the model can do and where the text goes.
    pub async fn describe(&self, call: &Call) -> Answer<Description> {
        self.0.describe(call, Nothing {}).await
    }

    /// One answer.
    pub async fn complete(&self, call: &Call, request: ChatRequest) -> Answer<ChatReply> {
        self.0.complete(call, request).await
    }

    /// The same answer, its text in pieces first where the model can.
    pub async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.0.stream(call, request, pieces).await
    }

    /// The models the service offers.
    pub async fn models(&self, call: &Call) -> Answer<Vec<ModelInfo>> {
        self.0.models(call, Nothing {}).await
    }
}

fn unknown() -> CallError {
    let refused = CallError::permanent("unknown_model", "no plugin offers the model chosen");
    refused.person(UNKNOWN_MODEL)
}

fn not_connected() -> CallError {
    let stopped =
        ModelError::NotConfigured.error("the workspace connected no account for the model chosen");
    stopped.person(NOT_CONNECTED)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    #[test]
    fn a_model_that_is_missing_is_named_as_the_old_list_named_it() {
        let unknown = ModelClient::new(Err(Missing::Unknown)).expect_err("unknown");
        assert_eq!(unknown.kind, Failure::Permanent);
        assert_eq!(unknown.person.as_deref(), Some("Unknown writing model."));
        let missing = ModelClient::new(Err(Missing::NotConnected)).expect_err("not connected");
        assert_eq!(ModelError::of(&missing), Some(ModelError::NotConfigured));
        let sentence = missing.person.as_deref();
        assert_eq!(
            sentence,
            Some("Connect this writing model with an API key first.")
        );
    }
}
