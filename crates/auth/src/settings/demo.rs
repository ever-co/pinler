// SPDX-License-Identifier: Apache-2.0
//! The roles of the public demo and the key of each, which the server derives from `PINLER_DEMO_SECRET`.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::secret::Secret;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

/// One role of the public demo and the workspace it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoRole {
    /// Its id, as the demo page and the web server name it.
    pub id: &'static str,
    /// The workspace of its invented data.
    pub workspace: WorkspaceName,
    /// What a person reads.
    pub label: &'static str,
}

/// The three roles, in the order the demo page shows them.
pub static DEMO_ROLES: [DemoRole; 3] = [
    DemoRole {
        id: "marketing-lead",
        workspace: WorkspaceName::from_static("demo-marketing-lead"),
        label: "Marketing lead",
    },
    DemoRole {
        id: "agency-strategist",
        workspace: WorkspaceName::from_static("demo-agency-strategist"),
        label: "Agency strategist",
    },
    DemoRole {
        id: "founder",
        workspace: WorkspaceName::from_static("demo-founder"),
        label: "Founder",
    },
];

/// What marks a demo key, so the web server derives the same key and no role key ever reaches a browser.
const LABEL: &[u8] = b"pinler-demo-role:v1\0";

/// The key of one role: HMAC-SHA256 under the demo secret, in base64url. The same after every restart. HMAC takes a
/// key of any length, so there is always one.
pub(super) fn role_key(secret: &Secret, role: &str) -> Option<Secret> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.reveal().as_bytes()).ok()?;
    mac.update(LABEL);
    mac.update(role.as_bytes());
    let key = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Some(Secret::new(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Computed with the old function `demoAccessKey` for a made-up secret.
    const FOUNDER: &str = "QJRza3SMDslu0nj9r3tgq9lvGpSCnaVUmmK7aHLp00A";

    #[test]
    fn a_role_key_is_the_one_of_the_old_server() {
        let secret = Secret::new("made-up-demo-secret-of-the-golden-files-0");
        let key = role_key(&secret, "founder").expect("a key");
        assert_eq!(key.reveal(), FOUNDER);
    }
}
