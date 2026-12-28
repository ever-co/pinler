// SPDX-License-Identifier: Apache-2.0
//! Values this module keeps and has to read again: the proof key and the nonce of an attempt, the tokens of a provider.
//! Each is sealed with the key the sign-in secret gives for its use, and tied to its row, so a copied value opens
//! nowhere else.

use aes_gcm::aead::{Aead as _, Generate as _, KeyInit as _, Nonce, Payload};
use aes_gcm::{Aes256Gcm, Key};
use ever_pinler_auth::derive::{DerivedKeys, KeyUse};
use uuid::Uuid;

/// The form of a sealed value: this byte, the nonce, then the sealed text.
const VERSION: u8 = 1;
/// The length of a nonce of AES-GCM.
const NONCE_LENGTH: usize = 12;

/// The value, sealed for this use and this row. None when the computer gives no random bytes.
pub(crate) fn seal(keys: &DerivedKeys, purpose: KeyUse, row: Uuid, value: &str) -> Option<Vec<u8>> {
    let cipher = cipher(keys, purpose)?;
    let nonce = Nonce::<Aes256Gcm>::try_generate().ok()?;
    let payload = Payload {
        msg: value.as_bytes(),
        aad: row.as_bytes(),
    };
    let body = cipher.encrypt(&nonce, payload).ok()?;
    let mut sealed = vec![VERSION];
    sealed.extend(nonce);
    sealed.extend(body);
    Some(sealed)
}

/// The value, when it was sealed for this use and this row with the secret of today.
pub(crate) fn open(
    keys: &DerivedKeys,
    purpose: KeyUse,
    row: Uuid,
    sealed: &[u8],
) -> Option<String> {
    let (version, rest) = sealed.split_first()?;
    if *version != VERSION {
        return None;
    }
    let (nonce, body) = rest.split_at_checked(NONCE_LENGTH)?;
    let nonce = Nonce::<Aes256Gcm>::try_from(nonce).ok()?;
    let payload = Payload {
        msg: body,
        aad: row.as_bytes(),
    };
    let cipher = cipher(keys, purpose)?;
    let opened = cipher.decrypt(&nonce, payload).ok()?;
    String::from_utf8(opened).ok()
}

fn cipher(keys: &DerivedKeys, purpose: KeyUse) -> Option<Aes256Gcm> {
    let key = Key::<Aes256Gcm>::try_from(keys.key(purpose).as_slice()).ok()?;
    Some(Aes256Gcm::new(&key))
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::secret::Secret;

    use super::*;

    fn keys(secret: &str) -> DerivedKeys {
        DerivedKeys::new(&Secret::new(secret.to_owned())).expect("keys")
    }

    #[test]
    fn a_value_opens_for_its_use_and_its_row_only() {
        let keys = keys("made-up-sign-in-secret-of-the-tests-00");
        let row = Uuid::from_u128(1);
        let sealed = seal(&keys, KeyUse::Attempts, row, "a proof key").expect("sealed");
        assert!(!sealed.windows(11).any(|part| part == b"a proof key"));
        let opened = open(&keys, KeyUse::Attempts, row, &sealed);
        assert_eq!(opened.as_deref(), Some("a proof key"));
        let other_row = open(&keys, KeyUse::Attempts, Uuid::from_u128(2), &sealed);
        assert_eq!(other_row, None);
        let other_use = open(&keys, KeyUse::ProviderTokens, row, &sealed);
        assert_eq!(other_use, None);
        let other_secret = keys_of_another_secret();
        assert_eq!(open(&other_secret, KeyUse::Attempts, row, &sealed), None);
    }

    #[test]
    fn an_altered_or_short_value_opens_nothing() {
        let keys = keys("made-up-sign-in-secret-of-the-tests-00");
        let row = Uuid::from_u128(1);
        let mut sealed = seal(&keys, KeyUse::Attempts, row, "a nonce").expect("sealed");
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert_eq!(open(&keys, KeyUse::Attempts, row, &sealed), None);
        assert_eq!(open(&keys, KeyUse::Attempts, row, &[VERSION, 1, 2]), None);
        assert_eq!(open(&keys, KeyUse::Attempts, row, &[]), None);
    }

    fn keys_of_another_secret() -> DerivedKeys {
        keys("another-made-up-sign-in-secret-of-tests")
    }
}
