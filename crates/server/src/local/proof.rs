// SPDX-License-Identifier: Apache-2.0
//! Two programs that both read the key of an installation show it to each other without saying it.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::secret::Secret;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

/// What one side says: what it is about, the server it is meant for, and a text the asking side made up, so no answer
/// fits a second question.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Said<'a> {
    pub about: &'static str,
    pub server: &'a str,
    pub question: &'a str,
    /// What lets somebody in. Empty in the question.
    pub launch: &'a str,
}

impl Said<'_> {
    /// Shows that whoever says this has the key.
    pub(crate) fn proof(&self, key: &Secret) -> Option<String> {
        let proof = self.sealed(key)?.finalize().into_bytes();
        Some(URL_SAFE_NO_PAD.encode(proof))
    }

    /// Whether whoever said this has the key.
    pub(crate) fn proven(&self, key: &Secret, proof: &str) -> bool {
        let proof = URL_SAFE_NO_PAD.decode(proof);
        let sealed = self.sealed(key);
        let both = proof.ok().zip(sealed);
        both.is_some_and(|(proof, sealed)| sealed.verify_slice(&proof).is_ok())
    }

    fn sealed(&self, key: &Secret) -> Option<Hmac<Sha256>> {
        let mut sealed = Hmac::<Sha256>::new_from_slice(key.reveal().as_bytes()).ok()?;
        for part in [self.about, self.server, self.question, self.launch] {
            sealed.update(&part.len().to_be_bytes());
            sealed.update(part.as_bytes());
        }
        Some(sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: Said<'static> = Said {
        about: "ask",
        server: "one",
        question: "why",
        launch: "",
    };

    #[test]
    fn a_proof_fits_one_key_and_one_saying() {
        let key = Secret::new("a made-up key");
        let proof = SAID.proof(&key).expect("a proof");
        assert!(SAID.proven(&key, &proof));
        assert!(!SAID.proven(&Secret::new("another key"), &proof));
        for other in [
            Said {
                about: "give",
                ..SAID
            },
            Said {
                server: "two",
                ..SAID
            },
            Said {
                server: "onew",
                question: "hy",
                ..SAID
            },
            Said {
                launch: "x",
                ..SAID
            },
        ] {
            assert!(!other.proven(&key, &proof), "{other:?}");
        }
        assert!(!SAID.proven(&key, "no proof!"));
    }
}
