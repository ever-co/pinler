// SPDX-License-Identifier: Apache-2.0
//! One key per use, derived from `PINLER_AUTH_SECRET` with HKDF-SHA256, so a key that leaks from one use opens no
//! other. A new secret gives every use a new key, which ends what each of them holds.

use std::fmt;

use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::SessionDigest;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

/// What a derived key serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyUse {
    /// The digests sessions are stored under.
    Sessions,
    /// Links sent by mail.
    Links,
    /// Attempts to sign in.
    Attempts,
    /// The tokens of sign-in providers that are kept.
    ProviderTokens,
    /// The proof asked for a start without an account.
    StartWithoutAccount,
    /// Keys of the network.
    NetworkKeys,
}

impl KeyUse {
    /// Every use, each with a key of its own.
    pub const ALL: [Self; 6] = [
        Self::Sessions,
        Self::Links,
        Self::Attempts,
        Self::ProviderTokens,
        Self::StartWithoutAccount,
        Self::NetworkKeys,
    ];

    /// What the key is derived for. A new version of a use gets a new label.
    const fn label(self) -> &'static str {
        match self {
            Self::Sessions => "pinler-auth:sessions:v1",
            Self::Links => "pinler-auth:links:v1",
            Self::Attempts => "pinler-auth:attempts:v1",
            Self::ProviderTokens => "pinler-auth:provider-tokens:v1",
            Self::StartWithoutAccount => "pinler-auth:start-without-account:v1",
            Self::NetworkKeys => "pinler-auth:network-keys:v1",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Sessions => 0,
            Self::Links => 1,
            Self::Attempts => 2,
            Self::ProviderTokens => 3,
            Self::StartWithoutAccount => 4,
            Self::NetworkKeys => 5,
        }
    }
}

/// The keys derived from the sign-in secret. Printing shows none of them.
#[derive(Clone)]
pub struct DerivedKeys {
    keys: [[u8; 32]; 6],
}

impl fmt::Debug for DerivedKeys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DerivedKeys(hidden)")
    }
}

impl DerivedKeys {
    /// The key of every use. HMAC takes a secret of any length, so there always are keys.
    #[must_use]
    pub fn new(secret: &Secret) -> Option<Self> {
        let mut keys = [[0; 32]; 6];
        for purpose in KeyUse::ALL {
            keys[purpose.index()] = hkdf(secret.reveal().as_bytes(), purpose.label().as_bytes())?;
        }
        Some(Self { keys })
    }

    /// The key of one use.
    #[must_use]
    pub const fn key(&self, purpose: KeyUse) -> &[u8; 32] {
        &self.keys[purpose.index()]
    }

    /// The digest a session is stored under: its value under the key of sessions, so a read of the stored sessions
    /// opens none of them.
    #[must_use]
    pub fn session_digest(&self, value: &str) -> Option<SessionDigest> {
        hmac(self.key(KeyUse::Sessions), &[value.as_bytes()]).map(SessionDigest)
    }
}

/// HKDF-SHA256 without a salt, 32 bytes long.
fn hkdf(secret: &[u8], label: &[u8]) -> Option<[u8; 32]> {
    let pseudo_random = hmac(&[], &[secret])?;
    let first_block: &[u8] = &[1];
    hmac(&pseudo_random, &[label, first_block])
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> Option<[u8; 32]> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
    for part in parts {
        mac.update(part);
    }
    Some(mac.finalize().into_bytes().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex: &str) -> Vec<u8> {
        let pairs = hex.as_bytes().chunks(2);
        let pair = |pair: &[u8]| {
            let text = std::str::from_utf8(pair).expect("hex");
            u8::from_str_radix(text, 16).expect("hex")
        };
        pairs.map(pair).collect()
    }

    #[test]
    fn the_derivation_is_hkdf_sha256() {
        // RFC 5869, test case 3: 22 bytes 0x0b, no salt, no label; the first 32 bytes.
        let derived = hkdf(&[0x0b; 22], &[]).expect("a key");
        let expected = "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d";
        assert_eq!(derived.to_vec(), bytes(expected));
    }

    #[test]
    fn every_use_has_a_key_of_its_own_and_a_new_secret_changes_them_all() {
        let keys =
            DerivedKeys::new(&Secret::new("made-up-sign-in-secret-of-the-tests-00")).expect("keys");
        let other =
            DerivedKeys::new(&Secret::new("another-made-up-sign-in-secret-000000")).expect("keys");
        for (at, purpose) in KeyUse::ALL.into_iter().enumerate() {
            for later in KeyUse::ALL.into_iter().skip(at + 1) {
                assert_ne!(keys.key(purpose), keys.key(later), "{purpose:?} {later:?}");
            }
            assert_ne!(keys.key(purpose), other.key(purpose), "{purpose:?}");
        }
        assert_eq!(format!("{keys:?}"), "DerivedKeys(hidden)");
    }

    #[test]
    fn a_session_digest_is_its_value_under_the_key_of_sessions() {
        // Computed with node's crypto: hkdfSync, then createHmac, for made-up values.
        let keys =
            DerivedKeys::new(&Secret::new("made-up-sign-in-secret-of-the-tests-00")).expect("keys");
        let sessions = "654247148af2b72fe8c89ab4f96fc6415d0e9d9c9ce7911b5da24cc0faabfee0";
        assert_eq!(keys.key(KeyUse::Sessions).to_vec(), bytes(sessions));
        let digest = keys
            .session_digest("made-up-session-value-of-the-tests-0000000")
            .expect("a digest");
        let expected = "aeac5cc67364a4d63fee013fa283a9ff51547d92e5b27b1f246a602b8e1e7641";
        assert_eq!(digest.0.to_vec(), bytes(expected));
    }
}
