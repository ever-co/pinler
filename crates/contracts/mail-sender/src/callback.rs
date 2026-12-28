// SPDX-License-Identifier: Apache-2.0
//! A request of a mail service, as it came, and what stands in it.

use ever_pinler_mailbox_api::IncomingMail;
use ever_pinler_plugin_api::outbound::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::report::{Report, ReportId};

/// A header or a value of the address, as it came. It may hold a password, so its value is never printed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawValue {
    /// Its name.
    pub name: String,
    /// Its value.
    pub value: String,
}

impl std::fmt::Debug for RawValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: hidden", self.name)
    }
}

/// A request that claims to come from the service. The host checked the secret in its address and nothing else.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RawRequest {
    /// Its headers, in their order.
    #[serde(default)]
    pub headers: Vec<RawValue>,
    /// The values of its address, without our secret.
    #[serde(default)]
    pub query: Vec<RawValue>,
    /// Its body, byte for byte: a proof covers the bytes and not what they mean.
    pub body: Bytes,
}

impl std::fmt::Debug for RawRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RawRequest")
            .field("headers", &self.headers)
            .field("query", &self.query)
            .field("body_bytes", &self.body.0.len())
            .finish()
    }
}

/// What stood in a proven request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CallbackRead {
    /// The reports of kinds that are known. Another kind is left out, and so is an open.
    #[serde(default)]
    pub reports: Vec<Report>,
    /// How many entries may have been a bounce or a complaint and could not be used: a part is missing, or the kind is not
    /// known. An open is none of them. The caller counts them where a person looks after the connection. It does not ask
    /// for the request again because of them, because the service would tell the same.
    #[serde(default)]
    pub left_out: u32,
    /// The mails somebody wrote to the project, from a service that takes mail in.
    #[serde(default)]
    pub mails: Vec<IncomingMail>,
    /// A mark of the request that is good for one time, from a service whose proof does not cover what the request says.
    /// The caller keeps it for a week. A request with a mark that is known is answered like the first one, so the service
    /// does not send it for ever, and nothing it says counts, because somebody can have put other reports beside an old
    /// proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts_once: Option<ReportId>,
    /// What the service wants to hear.
    pub reply: CallbackReply,
}

/// The answer to a request of a service, for the time after everything in it is stored.
///
/// A request whose content could not be stored is answered with 503, and so is one that failed with an error worth another
/// try. Never with a 4xx: some services take that as the end, and the bounce is lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CallbackReply {
    /// Its status, 200 to 299.
    #[schemars(range(min = 200, max = 299))]
    pub status: u16,
    /// Its text, mostly empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
}

impl Default for CallbackReply {
    fn default() -> Self {
        Self {
            status: 200,
            body: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_never_printed_with_what_it_holds() {
        let request = RawRequest {
            headers: vec![RawValue {
                name: "authorization".to_owned(),
                value: "Basic c2VjcmV0".to_owned(),
            }],
            query: Vec::new(),
            body: Bytes(b"ada@example.com".to_vec()),
        };
        let printed = format!("{request:?}");
        assert!(printed.contains("authorization"));
        assert!(!printed.contains("c2VjcmV0"), "{printed}");
        assert!(!printed.contains("97"), "{printed}");
        let json = serde_json::to_string(&request).expect("JSON");
        assert!(json.contains("YWRhQGV4YW1wbGUuY29t"), "{json}");
        assert_eq!(
            serde_json::from_str::<RawRequest>(&json).ok(),
            Some(request)
        );
    }
}
