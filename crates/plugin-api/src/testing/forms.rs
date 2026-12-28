// SPDX-License-Identifier: Apache-2.0
//! The two forms a kit runs an implementation in.
//!
//! ```ignore
//! for (form, model) in both_forms::<dyn ModelChat>(Arc::new(fake)) {
//!     conformance::model(&*model, form).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{
    Answer, AnyContract, CallError, Contract, Endpoint, Envelope, PieceSink,
};
use serde_json::Value;

/// How the implementation under test is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// As a module in this program reaches it, with the mark of every operation settled.
    InProcess,
    /// Through the JSON form, every envelope, piece, answer and error written as text and read back, as a transport to
    /// another process does.
    Json,
}

/// The implementation in both forms, in this order.
#[must_use]
pub fn both_forms<C: Contract + ?Sized>(implementation: Arc<C>) -> [(Form, Arc<C>); 2] {
    let held = AnyContract::new::<C>(Arc::clone(&implementation));
    let in_process = held.get::<C>().expect("the contract it was given");
    let endpoint = C::endpoint(implementation);
    let json = C::remote(Arc::new(AsText(endpoint)));
    [(Form::InProcess, in_process), (Form::Json, json)]
}

/// Writes everything that crosses as text, and reads it back. A member a type cannot read back fails here.
struct AsText(Arc<dyn Endpoint>);

fn through_text<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
    let text = serde_json::to_string(value).expect("JSON");
    serde_json::from_str(&text).expect("the same value back")
}

/// Hands pieces on as text.
struct PiecesAsText<'a>(&'a mut dyn PieceSink);

#[async_trait]
impl PieceSink for PiecesAsText<'_> {
    async fn piece(&mut self, piece: Value) -> Answer<()> {
        self.0.piece(through_text(&piece)).await
    }
}

#[async_trait]
impl Endpoint for AsText {
    async fn call(&self, envelope: Envelope, pieces: &mut dyn PieceSink) -> Answer<Value> {
        let envelope: Envelope = through_text(&envelope);
        let answer = self.0.call(envelope, &mut PiecesAsText(pieces)).await;
        let answer: Result<Value, CallError> = answer.map(|value| through_text(&value));
        answer.map_err(|error| through_text(&error))
    }
}
