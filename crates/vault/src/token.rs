// SPDX-License-Identifier: Apache-2.0
//! Random text that opens something for whoever holds it: a link, or a key for another program.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::secret::Secret;
use sha2::{Digest as _, Sha256};

use crate::VaultError;

/// New random text: this many bytes in base64url. It is shown once and never stored, only its [`fingerprint`] is.
pub fn new_token<const BYTES: usize>() -> Result<Secret, VaultError> {
    let mut bytes = [0; BYTES];
    getrandom::fill(&mut bytes).map_err(|_| VaultError::NoRandomness)?;
    Ok(Secret::new(URL_SAFE_NO_PAD.encode(bytes)))
}

/// What is stored in place of a random text: its SHA-256. It is for text nobody can guess. A password is not such a text.
#[must_use]
pub fn fingerprint(token: &str) -> [u8; 32] {
    Sha256::digest(token).into()
}

/// A fingerprint as the old product stored it, 64 characters of hex, as the bytes [`fingerprint`] gives. Nothing for any
/// other text.
#[must_use]
pub fn old_fingerprint(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|one| one.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (byte, pair) in bytes.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_token_is_long_enough_and_never_the_same() {
        let tokens: Vec<Secret> = (0..100)
            .map(|_| new_token::<32>().expect("random bytes"))
            .collect();
        for token in &tokens {
            let text = token.reveal();
            assert_eq!(text.len(), 43);
            let fits = |one: u8| one.is_ascii_alphanumeric() || b"-_".contains(&one);
            assert!(text.bytes().all(fits), "{text}");
        }
        let different: BTreeSet<&str> = tokens.iter().map(Secret::reveal).collect();
        assert_eq!(different.len(), tokens.len());
    }

    /// Keys and links made before have to open what they opened, so this value never changes.
    #[test]
    fn a_fingerprint_is_the_hash_of_the_text() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let found = fingerprint("abc").map(|byte| format!("{byte:02x}"));
        assert_eq!(found.concat(), expected);
    }

    #[test]
    fn an_old_fingerprint_is_read_back_into_its_bytes() {
        let stored = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(old_fingerprint(stored), Some(fingerprint("abc")));
        let upper = stored.to_ascii_uppercase();
        assert_eq!(old_fingerprint(&upper), Some(fingerprint("abc")));
        let one_short = &stored[1..];
        let not_hex = stored.replace('b', "g");
        let wide = format!("{}é", &stored[2..]);
        for broken in [one_short, &not_hex, &wide, ""] {
            assert_eq!(old_fingerprint(broken), None, "{broken}");
        }
    }
}
