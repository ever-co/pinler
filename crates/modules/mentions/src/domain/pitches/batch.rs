// SPDX-License-Identifier: Apache-2.0
//! One entry of an approval of several pitches: the pitch, and the hash of the version the person read.

use serde_json::Value;
use uuid::Uuid;

use crate::domain::text::id_of;

const NO_PITCH: &str = "Give the id of a pitch.";
const NO_VERSION: &str = "Give the content hash of the version you read.";
const HASH_LENGTH: usize = 64;

/// A pitch to approve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Approval<'a> {
    pub(crate) pitch: Uuid,
    /// The id as the entry writes it, for the answer.
    pub(crate) written: &'a str,
    pub(crate) content_hash: &'a str,
}

/// An entry that names nothing to approve. The others are approved all the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Passed<'a> {
    /// The id as the entry writes it, when it names a pitch.
    pub(crate) written: Option<&'a str>,
    pub(crate) reason: &'static str,
}

/// Reads an entry of any form.
pub(crate) fn batch_approval(entry: &Value) -> Result<Approval<'_>, Passed<'_>> {
    let text = |name: &str| entry.get(name).and_then(Value::as_str);
    let written = text("pitchId");
    let Some((pitch, written)) = written.and_then(id_of).zip(written) else {
        return Err(Passed {
            written: None,
            reason: NO_PITCH,
        });
    };
    let Some(content_hash) = text("contentHash").filter(|hash| is_hash(hash)) else {
        return Err(Passed {
            written: Some(written),
            reason: NO_VERSION,
        });
    };
    Ok(Approval {
        pitch,
        written,
        content_hash,
    })
}

fn is_hash(text: &str) -> bool {
    let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    text.len() == HASH_LENGTH && text.bytes().all(is_digit)
}
