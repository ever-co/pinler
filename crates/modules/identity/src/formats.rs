// SPDX-License-Identifier: Apache-2.0
//! The forms in which this module keeps what opens something: a password as a slow hash, the value of a session or of
//! a link as a digest under a key of its own, so that a copy of the tables opens nothing.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use ever_pinler_auth::derive::{DerivedKeys, KeyUse};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization as _;

/// Bytes of a new token.
const TOKEN_BYTES: usize = 32;
/// Bytes of the salt of a password.
const SALT_BYTES: usize = 16;
/// Bytes of the hash of a password.
const HASH_BYTES: usize = 64;
/// The cost of a hash: 2 to the power of this, times [`BLOCK_SIZE`] blocks of 128 bytes, is about 32 MB.
const LOG_COST: u8 = 14;
const BLOCK_SIZE: u32 = 16;
const PARALLEL: u32 = 1;
/// The fewest and the most characters of a password, counted as a browser counts them.
pub(crate) const SHORTEST_PASSWORD: usize = 12;
pub(crate) const LONGEST_PASSWORD: usize = 128;

/// A new value for a session, a link or an attempt: 32 random bytes in base64url.
pub(crate) fn new_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0; TOKEN_BYTES];
    getrandom::fill(&mut bytes)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The digest a link is stored under.
pub(crate) fn link_digest(keys: &DerivedKeys, token: &str) -> Vec<u8> {
    keyed(keys, KeyUse::Links, &[token.as_bytes()])
}

/// The digest of a value under the key of one use. HMAC takes a key of any length, so there always is one.
pub(crate) fn keyed(keys: &DerivedKeys, purpose: KeyUse, parts: &[&[u8]]) -> Vec<u8> {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(keys.key(purpose)) else {
        return Vec::new();
    };
    for part in parts {
        mac.update(part);
        mac.update(&[0]);
    }
    mac.finalize().into_bytes().to_vec()
}

/// Whether a signature is the one [`keyed`] makes of these parts, compared in constant time.
pub(crate) fn signature_fits(
    keys: &DerivedKeys,
    purpose: KeyUse,
    parts: &[&[u8]],
    signature: &[u8],
) -> bool {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(keys.key(purpose)) else {
        return false;
    };
    for part in parts {
        mac.update(part);
        mac.update(&[0]);
    }
    mac.verify_slice(signature).is_ok()
}

/// How long a password is, in the units a browser counts.
pub(crate) fn password_length(password: &str) -> usize {
    password.encode_utf16().count()
}

/// Why a password cannot be kept.
#[derive(Debug, thiserror::Error)]
pub(crate) enum HashError {
    #[error("no random bytes: {0}")]
    Random(#[from] getrandom::Error),
    #[error("the parameters of the hash: {0}")]
    Parameters(String),
}

/// The hash of a password, as a PHC text, so that its cost can be raised later. The same password typed on another
/// system, in composed or decomposed letters, gives a hash that fits.
pub(crate) fn hash_password(password: &str) -> Result<String, HashError> {
    let mut salt = [0; SALT_BYTES];
    getrandom::fill(&mut salt)?;
    let hash = derive(password, &salt, LOG_COST, BLOCK_SIZE, PARALLEL)?;
    Ok(format!(
        "$scrypt$ln={LOG_COST},r={BLOCK_SIZE},p={PARALLEL}${}${}",
        STANDARD_NO_PAD.encode(salt),
        STANDARD_NO_PAD.encode(hash)
    ))
}

/// Whether the password fits the stored hash. A hash of another form fits nothing.
pub(crate) fn password_fits(password: &str, stored: &str) -> bool {
    let Some(parts) = Stored::read(stored) else {
        return false;
    };
    let derived = derive(
        password,
        &parts.salt,
        parts.log_cost,
        parts.block_size,
        parts.parallel,
    );
    let Ok(derived) = derived else {
        return false;
    };
    let differing = derived
        .iter()
        .zip(&parts.hash)
        .fold(0, |all, (one, other)| all | (one ^ other));
    derived.len() == parts.hash.len() && differing == 0
}

/// The hash of the old server in the form of this one, without loss. The old server wrote the salt as hex text and
/// hashed with its bytes, at the cost of a new hash, and wrote the hash in hex. None for a text of another form.
pub(crate) fn from_old_form(old: &str) -> Option<String> {
    let (salt, hash) = old.split_once(':')?;
    let is_hex = !salt.is_empty() && salt.bytes().all(|byte| byte.is_ascii_hexdigit());
    let hash = from_hex(hash)?;
    if !is_hex || hash.len() != HASH_BYTES {
        return None;
    }
    Some(format!(
        "$scrypt$ln={LOG_COST},r={BLOCK_SIZE},p={PARALLEL}${}${}",
        STANDARD_NO_PAD.encode(salt.as_bytes()),
        STANDARD_NO_PAD.encode(hash)
    ))
}

fn derive(
    password: &str,
    salt: &[u8],
    log_cost: u8,
    block_size: u32,
    parallel: u32,
) -> Result<Vec<u8>, HashError> {
    let normal: String = password.nfkc().collect();
    let params = scrypt::Params::new(log_cost, block_size, parallel)
        .map_err(|error| HashError::Parameters(error.to_string()))?;
    let mut hash = vec![0; HASH_BYTES];
    scrypt::scrypt(normal.as_bytes(), salt, &params, &mut hash)
        .map_err(|error| HashError::Parameters(error.to_string()))?;
    Ok(hash)
}

/// The parts of a stored hash.
struct Stored {
    log_cost: u8,
    block_size: u32,
    parallel: u32,
    salt: Vec<u8>,
    hash: Vec<u8>,
}

impl Stored {
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix("$scrypt$")?.split('$');
        let costs = parts.next()?;
        let salt = STANDARD_NO_PAD.decode(parts.next()?).ok()?;
        let hash = STANDARD_NO_PAD.decode(parts.next()?).ok()?;
        let mut stored = Self {
            log_cost: 0,
            block_size: 0,
            parallel: 0,
            salt,
            hash,
        };
        for cost in costs.split(',') {
            let (name, value) = cost.split_once('=')?;
            match name {
                "ln" => stored.log_cost = value.parse().ok()?,
                "r" => stored.block_size = value.parse().ok()?,
                "p" => stored.parallel = value.parse().ok()?,
                _ => return None,
            }
        }
        Some(stored)
    }
}

pub(crate) fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    let pairs = text.as_bytes().chunks(2);
    let bytes = pairs.map(|pair| {
        let pair = std::str::from_utf8(pair).ok()?;
        u8::from_str_radix(pair, 16).ok()
    });
    bytes.collect()
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::secret::Secret;

    use super::*;

    fn keys(secret: &str) -> DerivedKeys {
        DerivedKeys::new(&Secret::new(secret.to_owned())).expect("keys")
    }

    #[test]
    fn a_password_fits_its_hash_and_no_other() {
        let hash = hash_password("correct horse battery").expect("a hash");
        assert!(hash.starts_with("$scrypt$ln=14,r=16,p=1$"), "{hash}");
        assert!(password_fits("correct horse battery", &hash));
        assert!(!password_fits("correct horse battery!", &hash));
        assert!(!password_fits(
            "correct horse battery",
            "correct horse battery"
        ));
        let again = hash_password("correct horse battery").expect("a hash");
        assert_ne!(hash, again, "every hash has its own salt");
    }

    /// A password in composed and decomposed letters is the same password.
    #[test]
    fn a_password_typed_on_another_system_still_fits() {
        let composed = "caf\u{e9} au lait 2026";
        let decomposed = "cafe\u{301} au lait 2026";
        let hash = hash_password(composed).expect("a hash");
        assert!(password_fits(decomposed, &hash));
    }

    /// Hashes of the old server, made by its library with a salt of hex text, fit in the form of this server, also
    /// in other letters of the same password.
    #[test]
    fn a_hash_of_the_old_server_is_written_again_without_loss() {
        let salt = "00112233445566778899aabbccddeeff";
        let old = format!(
            "{salt}:d58a4b0a24050d1424e86b9c8f5d184ccfca470b1782e8fd7138c8ceefddee438620bacf238e6a20094774166ec37e3b4ee7b57f5594c3f03edb120affd4e8a9"
        );
        let new = from_old_form(&old).expect("the old form");
        assert!(new.starts_with("$scrypt$ln=14,r=16,p=1$MDAxMTIy"), "{new}");
        assert!(password_fits("an old password", &new));
        assert!(!password_fits("an old password!", &new));
        assert!(
            !password_fits("an old password", &old),
            "the old form itself is never kept"
        );
        let ligature = format!(
            "{salt}:e05430e1b1a995477116db37fc4956a78db68faf901a90fc98b054410c08514683bd7aa7cdf77fec1066f4f162682b0c44f201be922379d0c0f2e85ba0048de4"
        );
        let ligature = from_old_form(&ligature).expect("the old form");
        assert!(password_fits("\u{fb01}ve old letters", &ligature));
        assert!(password_fits("five old letters", &ligature));
        let short_hash = format!("{salt}:d58a4b0a");
        let broken = [
            ":00",
            "xyz:00",
            "00:",
            "00:0",
            "00:zz",
            "no colon",
            short_hash.as_str(),
        ];
        for broken in broken {
            assert_eq!(from_old_form(broken), None, "{broken}");
        }
    }

    /// The second test vector of the scrypt paper: the hash is scrypt, whatever its cost.
    #[test]
    fn the_hash_is_scrypt() {
        let hash = derive("password", b"NaCl", 10, 8, 16).expect("a hash");
        let start = "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b373162";
        let hex: Vec<String> = hash
            .iter()
            .take(32)
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let hex = hex.concat();
        assert_eq!(hex, start);
    }

    #[test]
    fn a_length_is_counted_as_a_browser_counts_it() {
        assert_eq!(password_length("abc"), 3);
        assert_eq!(
            password_length("\u{1f600}"),
            2,
            "a picture outside the first plane is two units"
        );
    }

    #[test]
    fn no_value_of_one_use_opens_another() {
        let keys = keys("made-up-sign-in-secret-of-the-tests-00");
        let token = new_token().expect("a token");
        assert_eq!(token.len(), 43);
        let as_link = link_digest(&keys, &token);
        let as_session = keys.session_digest(&token).expect("a digest");
        assert_ne!(as_link, as_session.0.to_vec());
        let other = DerivedKeys::new(&Secret::new(
            "another-made-up-secret-of-the-tests".to_owned(),
        ));
        assert_ne!(
            as_link,
            link_digest(&other.expect("keys"), &token),
            "a new secret ends every link"
        );
    }
}
