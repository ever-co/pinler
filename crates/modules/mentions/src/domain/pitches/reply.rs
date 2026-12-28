// SPDX-License-Identifier: Apache-2.0
//! Reads the answer of the writing model.

use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::limits::pitch as limits;
use serde::Serialize;
use serde_json::Value;

use crate::domain::text::{cut, is_longer};

const NO_PITCH: &str = "The model answered with something other than a pitch. Try again.";
const EMPTY: &str = "The model returned an empty pitch. Try again.";
const TOO_LONG: &str = "The model returned a pitch past the length limit.";

/// The subject and the text a model wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct WrittenPitch {
    pub(crate) subject: String,
    pub(crate) body: String,
}

/// The pitch of an answer, or the sentence for one that holds none. A subject that is too long is cut.
pub(crate) fn pitch_from_reply(reply: &str) -> Result<WrittenPitch, &'static str> {
    let answer: Value = serde_json::from_str(reply).map_err(|_| NO_PITCH)?;
    let text = |name: &str| {
        let value = answer.get(name).and_then(Value::as_str);
        trim(value.unwrap_or_default())
    };
    let (subject, body) = (text("subject"), text("body"));
    if subject.is_empty() || body.is_empty() {
        return Err(EMPTY);
    }
    if is_longer(body, limits::BODY) {
        return Err(TOO_LONG);
    }
    Ok(WrittenPitch {
        subject: cut(subject, limits::SUBJECT).to_owned(),
        body: body.to_owned(),
    })
}
