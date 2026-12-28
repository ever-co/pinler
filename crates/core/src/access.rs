// SPDX-License-Identifier: Apache-2.0
//! Who may call an operation, as data. The rule is written with the route, exported in the API document, and checked in
//! one place before the handler runs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::name::{LinkKind, PermissionName, ScopeName};
use crate::principal::Role;

/// The scope of an integration key that may approve. An owner gives it to one key at a time, so nobody chooses it when a
/// key is made.
pub const APPROVE: ScopeName = ScopeName::from_static("approve");

/// Whether a request needs a credential.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CredentialNeed {
    /// Without one the answer is 401.
    #[default]
    Required,
    /// The caller may be anonymous. A wrong credential is still 401.
    Optional,
    /// A link of this kind, which opens one record and nothing else.
    PublicLink(LinkKind),
    /// No credential is read.
    None,
}

/// Who in the workspace an operation is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// Everyone who works in it. A viewer still changes nothing.
    #[default]
    Members,
    /// Its owners. A key of the operator counts as one, an integration key never does.
    Owners,
    /// Whoever runs the installation.
    Operators,
}

/// The access rule of one operation. The default is the strict one: a signed-in person or an operator key, no
/// integration key, no change by a viewer, and no session of a browser.
///
/// Routes that share a rule start from one value and change what differs:
///
/// ```
/// use ever_pinler_core::access::AccessRule;
/// let group = AccessRule::signed_in().not_in_demo("The demo starts no runs.");
/// let list = group.clone().demo_too();
/// let start = group.account_to("start a run");
/// assert!(list.demo_unavailable.is_none() && start.demo_unavailable.is_some());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AccessRule {
    /// Whether a credential is needed.
    pub credential: CredentialNeed,
    /// The scope an integration key needs. Absent: no integration key may call it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub integration_access: Option<ScopeName>,
    /// Set when a visitor without an account is refused: the end of the sentence "Sign up to ...".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_required: Option<String>,
    /// A change a viewer may make all the same, because it concerns the person and not the workspace.
    pub open_to_viewers: bool,
    /// Who it is for.
    pub audience: Audience,
    /// A permission the role must hold, declared by a module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission: Option<PermissionName>,
    /// Set when the public demo refuses it: the sentence a person reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub demo_unavailable: Option<String>,
    /// Whether the web app may call it with the session of a browser. Only what a page of the app calls says so.
    pub browser: bool,
    /// Set when it records a yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approves: Option<ApprovalRule>,
    /// Set when it takes a decision that is a person's: the page of the web app where they take it. An assistant is
    /// refused and reads that page. Nobody else is asked for more than the rest of the rule says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<String>,
}

/// What an operation says that records a yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovalRule {
    /// The page of the web app where a person says it.
    pub page: String,
    /// Whether an integration key that holds [`APPROVE`] says it as well.
    #[serde(default)]
    pub keys_too: bool,
}

impl AccessRule {
    /// Anyone signed in.
    #[must_use]
    pub fn signed_in() -> Self {
        Self::default()
    }

    /// Owners of the workspace.
    #[must_use]
    pub fn owners() -> Self {
        Self {
            audience: Audience::Owners,
            ..Self::signed_in()
        }
    }

    /// Whoever runs the installation.
    #[must_use]
    pub fn operators() -> Self {
        Self {
            audience: Audience::Operators,
            ..Self::signed_in()
        }
    }

    /// Anyone, with or without a credential.
    #[must_use]
    pub fn anyone() -> Self {
        Self {
            credential: CredentialNeed::Optional,
            ..Self::signed_in()
        }
    }

    /// Anyone with a link of this kind.
    #[must_use]
    pub fn link(kind: LinkKind) -> Self {
        Self {
            credential: CredentialNeed::PublicLink(kind),
            ..Self::signed_in()
        }
    }

    /// Needs a credential in this way.
    #[must_use]
    pub fn credential(mut self, need: CredentialNeed) -> Self {
        self.credential = need;
        self
    }

    /// Also an integration key that holds `scope`.
    #[must_use]
    pub fn integration(mut self, scope: ScopeName) -> Self {
        self.integration_access = Some(scope);
        self
    }

    /// Not a visitor: "Sign up to `action`."
    #[must_use]
    pub fn account_to(mut self, action: impl Into<String>) -> Self {
        self.account_required = Some(action.into());
        self
    }

    /// Also a visitor, where the rule it started from refuses one.
    #[must_use]
    pub fn visitors_too(mut self) -> Self {
        self.account_required = None;
        self
    }

    /// Also a viewer, though it changes something.
    #[must_use]
    pub const fn viewers_too(mut self) -> Self {
        self.open_to_viewers = true;
        self
    }

    /// Only a role that holds `permission`.
    #[must_use]
    pub fn needs(mut self, permission: PermissionName) -> Self {
        self.permission = Some(permission);
        self
    }

    /// Not in the public demo, which answers with `sentence`.
    #[must_use]
    pub fn not_in_demo(mut self, sentence: impl Into<String>) -> Self {
        self.demo_unavailable = Some(sentence.into());
        self
    }

    /// Also in the public demo, where the rule it started from refuses it.
    #[must_use]
    pub fn demo_too(mut self) -> Self {
        self.demo_unavailable = None;
        self
    }

    /// It records a yes, so only a person calls it: with a session, or at a page of the app somebody opened with the key
    /// of the operator. A program reads where a person does it, before the handler runs.
    ///
    /// `page` is that page. A name in braces stands for the value with this name in the path of the operation.
    ///
    /// ```
    /// use ever_pinler_core::access::AccessRule;
    /// let rule = AccessRule::signed_in().approves("/projects/{id}/content");
    /// assert!(rule.approves.is_some_and(|yes| !yes.keys_too));
    /// ```
    #[must_use]
    pub fn approves(mut self, page: impl Into<String>) -> Self {
        self.approves = Some(ApprovalRule {
            page: page.into(),
            keys_too: false,
        });
        self
    }

    /// After [`Self::approves`]: also an integration key an owner gave the right. Not for a text the public reads, which
    /// stays with a person.
    #[must_use]
    pub fn approving_keys_too(mut self) -> Self {
        if let Some(yes) = &mut self.approves {
            yes.keys_too = true;
        }
        self
    }

    /// It takes a decision that is a person's, such as what a client may read or that a letter went out. An assistant that
    /// works for them never takes it: it reads where the person does, before the handler runs. For everybody else the
    /// rule stays as it is, so a key that may call it still does. [`Self::approves`] refuses assistants as well, and
    /// asks more of all the others.
    ///
    /// `page` is that page, written as for [`Self::approves`].
    ///
    /// ```
    /// use ever_pinler_core::access::AccessRule;
    /// let rule = AccessRule::signed_in().a_person_decides_at("/projects/{id}/submissions");
    /// assert_eq!(rule.page_of_a_person(), Some("/projects/{id}/submissions"));
    /// ```
    #[must_use]
    pub fn a_person_decides_at(mut self, page: impl Into<String>) -> Self {
        self.decided_at = Some(page.into());
        self
    }

    /// The page where a person does what an assistant never does for them. None: an assistant may call it, as far as the
    /// rest of the rule lets it.
    #[must_use]
    pub fn page_of_a_person(&self) -> Option<&str> {
        let approved_at = self.approves.as_ref().map(|yes| yes.page.as_str());
        approved_at.or(self.decided_at.as_deref())
    }

    /// Also for the session of a browser, because a page of the web app calls it.
    #[must_use]
    pub const fn browser_too(mut self) -> Self {
        self.browser = true;
        self
    }

    /// Not for the session of a browser.
    #[must_use]
    pub const fn not_from_browser(mut self) -> Self {
        self.browser = false;
        self
    }
}

/// A scope a module defines for integration keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScopeDecl {
    /// Its name.
    pub name: ScopeName,
    /// What a person reads when they make a key.
    pub title: String,
    /// Scopes a key with this one holds as well, as writing includes reading.
    #[serde(default)]
    pub includes: Vec<ScopeName>,
}

/// A permission a module defines, and the roles that hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermissionDecl {
    /// Its name.
    pub name: PermissionName,
    /// What it allows, in words for a person.
    pub title: String,
    /// The roles that hold it.
    pub roles: Vec<Role>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_rule_is_the_strict_one() {
        let rule = AccessRule::default();
        assert_eq!(rule.credential, CredentialNeed::Required);
        assert!(rule.integration_access.is_none());
        assert_eq!(rule.audience, Audience::Members);
        assert!(!rule.open_to_viewers);
        assert!(!rule.browser);
    }

    #[test]
    fn a_session_of_a_browser_reaches_only_what_says_so() {
        let link = AccessRule::link(LinkKind::from_static("report"));
        for rule in [
            AccessRule::signed_in(),
            AccessRule::owners(),
            AccessRule::operators(),
            AccessRule::anyone(),
            link,
        ] {
            assert!(!rule.browser, "{rule:?}");
            assert!(rule.browser_too().browser);
        }
        assert!(
            !AccessRule::owners()
                .browser_too()
                .not_from_browser()
                .browser
        );
    }

    #[test]
    fn a_rule_survives_the_api_document() {
        let rule = AccessRule::owners()
            .account_to("connect a provider")
            .not_in_demo("The demo cannot store provider keys.");
        let text = serde_json::to_string(&rule).expect("a rule");
        let back: AccessRule = serde_json::from_str(&text).expect("the same rule");
        assert_eq!(back, rule);
    }
}
