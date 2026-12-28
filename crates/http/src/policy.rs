// SPDX-License-Identifier: Apache-2.0
//! What an operation says about itself beside its path and its types.

use ever_pinler_core::access::AccessRule;
use ever_pinler_plugin_api::tool::ToolPolicy;
use serde::{Deserialize, Serialize};

/// The name of the extension of the API document that holds an [`OperationPolicy`].
pub const POLICY_EXTENSION: &str = "x-pinler-policy";
/// The name of the extension that holds the tool note of an operation.
pub const TOOL_EXTENSION: &str = "x-pinler-tool";

/// What happens when the same request key comes a second time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "on_repeat", rename_all = "snake_case")]
pub enum RequestKey {
    /// The operation reads no request key.
    #[default]
    None,
    /// The host keeps the first answer and gives it again. Another body with the same key is refused.
    StoredAnswer {
        /// Whether a request without a key is refused.
        required: bool,
    },
    /// The module keeps the key on its own record and answers with the record as it is now.
    RecordAnswers {
        /// Whether a request without a key is refused.
        required: bool,
    },
}

/// Which requests share a limit. Every kind of caller has limits of its own for each class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateClass {
    /// Reading and changing records.
    #[default]
    Standard,
    /// Work that costs money or much time.
    Costly,
    /// Attempts to sign in, and other requests where guessing must be slow.
    Attempt,
}

/// Which pages of other sites may call an operation from a browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origins {
    /// Only the web app.
    #[default]
    Own,
    /// Any page, without cookies. The answer to the browser's question comes before every other check.
    Any,
}

/// Everything the host checks and limits around a handler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationPolicy {
    /// Who may call it.
    pub access: AccessRule,
    /// What a repeated request key does.
    #[serde(default)]
    pub request_key: RequestKey,
    /// Which limit it counts against.
    #[serde(default)]
    pub rate: RateClass,
    /// The longest body. Absent: the limit of the server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_body_bytes: Option<usize>,
    /// How many seconds its work may take, after which it is stopped and the caller reads that it took too long.
    /// Absent: [`READ_SECONDS`] where it only reads. A change has no limit then, because nobody could say afterwards what
    /// of it was done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_seconds: Option<u32>,
    /// Which pages may call it.
    #[serde(default)]
    pub origins: Origins,
    /// The agent tool it becomes, or why it becomes none. It has an extension of its own in the document.
    #[serde(skip, default = "undeclared")]
    pub tool: ToolPolicy,
}

fn undeclared() -> ToolPolicy {
    ToolPolicy::exempt("not read")
}

/// How many seconds an operation may take that only reads.
pub const READ_SECONDS: u32 = 100;

impl OperationPolicy {
    /// Who may call it, and the agent tool it becomes or the reason why it becomes none.
    #[must_use]
    pub fn new(access: AccessRule, tool: impl Into<ToolPolicy>) -> Self {
        Self {
            access,
            request_key: RequestKey::None,
            rate: RateClass::Standard,
            max_body_bytes: None,
            max_seconds: None,
            origins: Origins::Own,
            tool: tool.into(),
        }
    }

    /// With this rule for a repeated request key.
    #[must_use]
    pub const fn request_key(mut self, rule: RequestKey) -> Self {
        self.request_key = rule;
        self
    }

    /// Counted in this class.
    #[must_use]
    pub const fn rate(mut self, class: RateClass) -> Self {
        self.rate = class;
        self
    }

    /// With a body of at most so many bytes.
    #[must_use]
    pub const fn max_body_bytes(mut self, bytes: usize) -> Self {
        self.max_body_bytes = Some(bytes);
        self
    }

    /// Stopped after so many seconds. Only for work of which nothing is left behind when it stops half way.
    #[must_use]
    pub const fn max_seconds(mut self, seconds: u32) -> Self {
        self.max_seconds = Some(seconds);
        self
    }

    /// Called by these pages.
    #[must_use]
    pub const fn origins(mut self, origins: Origins) -> Self {
        self.origins = origins;
        self
    }
}
