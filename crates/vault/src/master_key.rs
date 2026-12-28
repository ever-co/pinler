// SPDX-License-Identifier: Apache-2.0
//! Sealing with one key that the operator holds.

use aes_gcm::aead::{Aead, Generate, KeyInit, Nonce, Payload};
use aes_gcm::{Aes256Gcm, Key};
use base64::Engine;
use base64::alphabet::URL_SAFE;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use ever_pinler_core::env::{ConfigError, DeclaredEnv, EnvVar};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::secret::Secret;

use crate::{Sealed, SealedFor, Vault, VaultError};

const KEY: &str = "PINLER_CREDENTIALS_SECRET";
const KEY_BEFORE: &str = "PINLER_CREDENTIALS_SECRET_BEFORE";

/// The first byte of a sealed value. Another way of sealing gets another number, and this one stays readable.
const VERSION: u8 = 1;

/// How many bytes make every seal different from the next.
const NONCE_LENGTH: usize = 12;

/// The spelling that tools in use today give a key: either alphabet, with or without its padding, and with whatever the
/// two unused bits at the end hold.
const KEY_TEXT: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Seals with AES-256-GCM under a key from the environment. While the operator changes the key, the one before still
/// opens what it sealed.
#[derive(Clone, Default)]
pub struct MasterKeyVault {
    key: Option<Aes256Gcm>,
    key_before: Option<Aes256Gcm>,
}

impl MasterKeyVault {
    /// The variables an operator sets.
    #[must_use]
    pub fn variables() -> Vec<EnvVar> {
        let key = "32 random bytes, as 64 hexadecimal characters or in base64. They seal the accounts people save.";
        let before = "The key before this one, while the saved accounts are sealed again after a change of the key.";
        vec![
            EnvVar::optional(KEY, key).secret(),
            EnvVar::optional(KEY_BEFORE, before).secret(),
        ]
    }

    /// Reads them. Without a key nothing can be sealed, and everything else works.
    pub fn read(env: &DeclaredEnv) -> Result<Self, ConfigError> {
        let vault = Self {
            key: cipher(env, KEY)?,
            key_before: cipher(env, KEY_BEFORE)?,
        };
        if vault.key.is_none() && vault.key_before.is_some() {
            return Err(ConfigError::Missing(KEY.to_owned()));
        }
        Ok(vault)
    }

    /// Whether there is a key to seal with.
    #[must_use]
    pub const fn has_key(&self) -> bool {
        self.key.is_some()
    }
}

impl std::fmt::Debug for MasterKeyVault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "MasterKeyVault(has_key: {})", self.has_key())
    }
}

impl Vault for MasterKeyVault {
    fn seal(&self, sealed_for: &SealedFor, value: &Secret) -> Result<Sealed, VaultError> {
        let key = self.key.as_ref().ok_or(VaultError::NoKey)?;
        let nonce = Nonce::<Aes256Gcm>::try_generate().map_err(|_| VaultError::NotSealed)?;
        let payload = Payload {
            msg: value.reveal().as_bytes(),
            aad: &bound_to(sealed_for),
        };
        let body = key
            .encrypt(&nonce, payload)
            .map_err(|_| VaultError::NotSealed)?;
        let mut sealed = vec![VERSION];
        sealed.extend(nonce);
        sealed.extend(body);
        Ok(Sealed(sealed))
    }

    fn open(&self, sealed_for: &SealedFor, value: &Sealed) -> Result<Secret, VaultError> {
        let key = self.key.as_ref().ok_or(VaultError::NoKey)?;
        let opened = open_with(key, sealed_for, value);
        let opened = opened.or_else(|| open_with(self.key_before.as_ref()?, sealed_for, value));
        opened.ok_or(VaultError::DoesNotOpen)
    }

    fn is_sealed_with_the_key_before(&self, sealed_for: &SealedFor, value: &Sealed) -> bool {
        let opens = |key: &Option<Aes256Gcm>| {
            let key = key.as_ref();
            key.is_some_and(|key| open_with(key, sealed_for, value).is_some())
        };
        !opens(&self.key) && opens(&self.key_before)
    }
}

fn open_with(key: &Aes256Gcm, sealed_for: &SealedFor, value: &Sealed) -> Option<Secret> {
    let (version, rest) = value.0.split_first()?;
    if *version != VERSION {
        return None;
    }
    let (nonce, body) = rest.split_at_checked(NONCE_LENGTH)?;
    let nonce = Nonce::<Aes256Gcm>::try_from(nonce).ok()?;
    let payload = Payload {
        msg: body,
        aad: &bound_to(sealed_for),
    };
    let opened = key.decrypt(&nonce, payload).ok()?;
    String::from_utf8(opened).ok().map(Secret::new)
}

/// What the seal covers beside the value: how it was sealed, the workspace and the use. The first two have a fixed
/// length, so no two pairs of workspace and use give the same bytes.
fn bound_to(sealed_for: &SealedFor) -> Vec<u8> {
    let mut bound = vec![VERSION, u8::from(sealed_for.workspace.is_some())];
    let workspace = sealed_for.workspace.map(WorkspaceId::uuid);
    bound.extend(workspace.unwrap_or_default().into_bytes());
    bound.extend(sealed_for.purpose.as_bytes());
    bound
}

fn cipher(env: &DeclaredEnv, name: &str) -> Result<Option<Aes256Gcm>, ConfigError> {
    let Some(text) = env.secret(name) else {
        return Ok(None);
    };
    let key = key_of(text.reveal().trim()).ok_or_else(|| ConfigError::Malformed {
        name: name.to_owned(),
        reason: "it must encode exactly 32 random bytes".to_owned(),
    })?;
    Ok(Some(Aes256Gcm::new(&key)))
}

fn key_of(text: &str) -> Option<Key<Aes256Gcm>> {
    let bytes = if text.len() == 64 {
        from_hex(text)?
    } else {
        let text = text.replace('+', "-").replace('/', "_");
        KEY_TEXT.decode(text).ok()?
    };
    Key::<Aes256Gcm>::try_from(bytes.as_slice()).ok()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u32>> = text.chars().map(|digit| digit.to_digit(16)).collect();
    let digits = digits?;
    let (pairs, _) = digits.as_chunks::<2>();
    let bytes = pairs.iter().map(|[high, low]| high * 16 + low);
    bytes.map(|byte| u8::try_from(byte).ok()).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use base64::engine::general_purpose;
    use ever_pinler_core::env::Env;

    use super::*;

    const FIRST: [u8; 32] = [7; 32];
    const SECOND: [u8; 32] = [250; 32];
    const FIRST_IN_HEX: &str = "0707070707070707070707070707070707070707070707070707070707070707";
    const SECOND_IN_HEX: &str = "FAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFAFA";
    const ACME: WorkspaceId = WorkspaceId(uuid::Uuid::from_u128(1));
    const BIRCH: WorkspaceId = WorkspaceId(uuid::Uuid::from_u128(2));
    const ACCOUNT: SealedFor = SealedFor::workspace(ACME, "connections.account");

    fn read(pairs: &[(&str, &str)]) -> Result<MasterKeyVault, ConfigError> {
        let values = pairs.iter();
        let values = values.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let values: HashMap<String, String> = values.collect();
        let declared = Env::from_source(values).declared(&MasterKeyVault::variables());
        MasterKeyVault::read(&declared.expect("no variable is required"))
    }

    fn vault(key: &[u8; 32]) -> MasterKeyVault {
        let text = general_purpose::STANDARD.encode(key);
        read(&[(KEY, &text)]).expect("a key")
    }

    fn value() -> Secret {
        Secret::new("made-up-value")
    }

    #[test]
    fn what_was_sealed_opens_again() {
        let vault = vault(&FIRST);
        let sealed = vault.seal(&ACCOUNT, &value()).expect("sealed");
        assert_eq!(vault.open(&ACCOUNT, &sealed), Ok(value()));
        let again = vault.seal(&ACCOUNT, &value()).expect("sealed");
        assert_ne!(
            sealed, again,
            "two seals of one value tell nobody that it is the same"
        );
        let text = String::from_utf8_lossy(&sealed.0).into_owned();
        assert!(!text.contains("made-up"));
    }

    #[test]
    fn a_wrong_workspace_use_or_key_opens_nothing() {
        let first = vault(&FIRST);
        let sealed = first.seal(&ACCOUNT, &value()).expect("sealed");
        let wrong = [
            SealedFor::workspace(BIRCH, ACCOUNT.purpose),
            SealedFor::workspace(ACME, "connections.accoun"),
            SealedFor::workspace(ACME, ""),
            SealedFor::installation(ACCOUNT.purpose),
        ];
        for sealed_for in wrong {
            let opened = first.open(&sealed_for, &sealed);
            assert_eq!(opened, Err(VaultError::DoesNotOpen), "{sealed_for:?}");
        }
        let opened = vault(&SECOND).open(&ACCOUNT, &sealed);
        assert_eq!(opened, Err(VaultError::DoesNotOpen));
    }

    #[test]
    fn a_changed_value_opens_nothing() {
        let vault = vault(&FIRST);
        let sealed = vault.seal(&ACCOUNT, &value()).expect("sealed");
        for place in 0..sealed.0.len() {
            let mut changed = sealed.clone();
            changed.0[place] ^= 1;
            let opened = vault.open(&ACCOUNT, &changed);
            assert_eq!(opened, Err(VaultError::DoesNotOpen), "byte {place}");
        }
        for length in 0..sealed.0.len() {
            let short = Sealed(sealed.0[..length].to_vec());
            assert_eq!(vault.open(&ACCOUNT, &short), Err(VaultError::DoesNotOpen));
        }
    }

    #[test]
    fn a_value_is_sealed_again_for_another_workspace() {
        let vault = vault(&FIRST);
        let sealed = vault.seal(&ACCOUNT, &value()).expect("sealed");
        let there = SealedFor::workspace(BIRCH, ACCOUNT.purpose);
        let moved = vault.reseal(&sealed, &ACCOUNT, &there).expect("sealed");
        assert_eq!(vault.open(&there, &moved), Ok(value()));
        assert_eq!(vault.open(&ACCOUNT, &moved), Err(VaultError::DoesNotOpen));
    }

    #[test]
    fn the_key_can_be_changed() {
        let old = vault(&FIRST).seal(&ACCOUNT, &value()).expect("sealed");
        let both = read(&[(KEY, SECOND_IN_HEX), (KEY_BEFORE, FIRST_IN_HEX)]);
        let both = both.expect("two keys");
        assert_eq!(both.open(&ACCOUNT, &old), Ok(value()));
        assert!(both.is_sealed_with_the_key_before(&ACCOUNT, &old));
        let new = both.reseal(&old, &ACCOUNT, &ACCOUNT).expect("sealed");
        assert!(!both.is_sealed_with_the_key_before(&ACCOUNT, &new));
        assert_eq!(vault(&SECOND).open(&ACCOUNT, &new), Ok(value()));
    }

    #[test]
    fn a_key_is_read_in_every_spelling_in_use() {
        let sealed = vault(&SECOND).seal(&ACCOUNT, &value()).expect("sealed");
        let standard = general_purpose::STANDARD.encode(SECOND);
        let spellings = [
            SECOND_IN_HEX.to_owned(),
            SECOND_IN_HEX.to_lowercase(),
            standard.clone(),
            standard.trim_end_matches('=').to_owned(),
            general_purpose::URL_SAFE.encode(SECOND),
            format!("{standard}\n"),
            // The last character holds two bits that mean nothing.
            standard.replace("o=", "p="),
        ];
        for text in spellings {
            let vault = read(&[(KEY, &text)]).expect("a key");
            assert_eq!(vault.open(&ACCOUNT, &sealed), Ok(value()));
        }
    }

    #[test]
    fn a_wrong_key_stops_the_start_and_is_not_shown() {
        for text in ["made-up", &FIRST_IN_HEX[2..], &"g".repeat(64)] {
            let error = read(&[(KEY, text)]).expect_err("no key").to_string();
            let expected =
                "PINLER_CREDENTIALS_SECRET is malformed: it must encode exactly 32 random bytes";
            assert_eq!(error, expected);
        }
        let only_before = read(&[(KEY_BEFORE, FIRST_IN_HEX)]);
        assert_eq!(
            only_before.expect_err("no key"),
            ConfigError::Missing(KEY.to_owned())
        );
    }

    #[test]
    fn without_a_key_nothing_is_sealed() {
        let vault = read(&[]).expect("no key is fine");
        assert!(!vault.has_key());
        assert_eq!(vault.seal(&ACCOUNT, &value()), Err(VaultError::NoKey));
        let sealed = Sealed(vec![VERSION; 40]);
        assert_eq!(vault.open(&ACCOUNT, &sealed), Err(VaultError::NoKey));
        assert_eq!(format!("{vault:?}"), "MasterKeyVault(has_key: false)");
    }
}
