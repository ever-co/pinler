// SPDX-License-Identifier: Apache-2.0
//! What the operations about keys take and answer.

use ever_pinler_core::secret::Secret;
use ever_pinler_workspaces_api::KeyScope;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::keys::NewKey;
use crate::refusals::key_rules;
use crate::tables::key::{self, ScopeWord};

/// The members a body of a new key may have.
pub(crate) const KEY_MEMBERS: [&str; 3] = ["name", "scope", "expiresInDays"];
/// The same for a revocation.
pub(crate) const REVOCATION_MEMBERS: [&str; 1] = ["id"];
/// The same for the right to approve.
pub(crate) const APPROVAL_MEMBERS: [&str; 2] = ["id", "mayApprove"];
/// How many days a key works when nobody says.
const DAYS: u16 = 90;
/// The longest name, counted as the old code counted it: in units of 16 bits, so a sign beyond them counts twice.
const LONGEST_NAME: usize = 80;

/// A key to make.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = AccountIntegrationKeyInput)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct KeyInput {
    #[schema(min_length = 1, max_length = 80, extensions(("x-trim" = json!(true)), ("x-message" = json!(crate::refusals::KEY_RULES))))]
    name: String,
    #[schema(extensions(("x-message" = json!(crate::refusals::KEY_RULES))))]
    scope: KeyScopeView,
    /// How many days it works.
    #[schema(nullable = false, minimum = 1, maximum = 365, default = 90, extensions(("x-message" = json!(crate::refusals::KEY_RULES))))]
    expires_in_days: Option<u16>,
}

/// Whether a body gives `null` for the days, which the rules of the API document read as left out. The old surface
/// took only a number there.
pub(crate) fn days_are_null(body: &Value) -> bool {
    body.get("expiresInDays").is_some_and(Value::is_null)
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = IntegrationKeyScope)]
#[serde(rename_all = "lowercase")]
pub(crate) enum KeyScopeView {
    /// Reads projects and stored evidence.
    Read,
    /// Reads, starts research and prepares briefs.
    Research,
}

impl KeyInput {
    /// The key to make. A name with a null character, or longer than the old code allowed, is refused like every other
    /// broken rule.
    pub(crate) fn wanted(self) -> Result<NewKey, ever_pinler_core::problem::Problem> {
        let too_long = self.name.encode_utf16().count() > LONGEST_NAME;
        if too_long || self.name.contains('\0') {
            return Err(key_rules());
        }
        Ok(NewKey {
            name: self.name,
            scope: self.scope.into(),
            days: self.expires_in_days.unwrap_or(DAYS),
        })
    }
}

impl From<KeyScopeView> for KeyScope {
    fn from(scope: KeyScopeView) -> Self {
        match scope {
            KeyScopeView::Read => Self::Read,
            KeyScopeView::Research => Self::Research,
        }
    }
}

impl From<ScopeWord> for KeyScopeView {
    fn from(word: ScopeWord) -> Self {
        match KeyScope::from(word) {
            KeyScope::Read => Self::Read,
            KeyScope::Research => Self::Research,
        }
    }
}

/// A key without its text.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = AccountIntegrationKey)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeyView {
    id: Uuid,
    name: String,
    scope: KeyScopeView,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    expires_at: OffsetDateTime,
    #[schema(required = true)]
    #[serde(with = "ever_pinler_core::moment::option")]
    revoked_at: Option<OffsetDateTime>,
    /// It approves in the name of its owner. Left out for a key that only prepares what a person approves.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    may_approve: bool,
}

impl From<key::Model> for KeyView {
    fn from(key: key::Model) -> Self {
        Self {
            id: key.id,
            name: key.name,
            scope: key.scope.into(),
            created_at: key.created_at,
            expires_at: key.ends_at,
            revoked_at: key.revoked_at,
            may_approve: key.approval_by.is_some(),
        }
    }
}

/// A key with its text.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = IssuedIntegrationKey)]
pub(crate) struct IssuedKeyView {
    /// The credential. It is shown this one time.
    key: String,
    record: KeyView,
}

impl IssuedKeyView {
    pub(crate) fn new(key: key::Model, text: &Secret) -> Self {
        Self {
            key: text.reveal().to_owned(),
            record: key.into(),
        }
    }
}

/// Whether the id of a key to revoke is written as the old code took it: a uuid in its usual form, in small or capital
/// letters, of version 4 as the old keys have, or of version 7 as the new ones have. The old code took version 4 only.
pub(crate) fn is_old_key_id(body: &Value) -> bool {
    let Some(text) = body.get("id").and_then(Value::as_str) else {
        return false;
    };
    let bytes = text.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    let in_place = |(at, one): (usize, &u8)| {
        if DASHES.contains(&at) {
            return *one == b'-';
        }
        one.is_ascii_hexdigit()
    };
    let shaped = bytes.iter().enumerate().all(in_place);
    let known_version = bytes.get(14).is_some_and(|one| b"47".contains(one));
    let usual_variant = bytes.get(19).is_some_and(|one| b"89abAB".contains(one));
    shaped && known_version && usual_variant
}

/// Where the dashes of a uuid stand.
const DASHES: [usize; 4] = [8, 13, 18, 23];

/// The key to revoke.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = IntegrationKeyRevocation)]
#[serde(deny_unknown_fields)]
pub(crate) struct RevocationInput {
    #[schema(extensions(("x-message" = json!(crate::refusals::KEY_ID))))]
    pub(crate) id: Uuid,
}

/// Whether a key may approve.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = IntegrationKeyApproval)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ApprovalInput {
    #[schema(extensions(("x-message" = json!(crate::refusals::KEY_ID))))]
    pub(crate) id: Uuid,
    /// True gives it the right, false takes it back.
    #[schema(extensions(("x-message" = json!(crate::refusals::APPROVAL_RULES))))]
    pub(crate) may_approve: bool,
}
