// SPDX-License-Identifier: Apache-2.0
//! What a browser carries on the app host: the session of an account, the sealed key session, and the workspace the
//! person chose. On the app host only cookies count, and this is their one reader.

use std::fmt;
use std::sync::LazyLock;

use aes_gcm::aead::{Aead as _, Generate as _, KeyInit as _, Nonce, Payload};
use aes_gcm::{Aes256Gcm, Key};
use axum::http::HeaderMap;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::cookie;
use ever_pinler_identity_api::SessionDigest;
use hmac::{Hmac, Mac as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use time::{Duration, OffsetDateTime};

use crate::credential::Credential;
use crate::settings::WebSessionKey;

/// The cookies of a session, the one an encrypted connection guards first.
pub const SESSION_COOKIES: [&str; 2] = [
    "__Secure-pinler-id.session_token",
    "pinler-id.session_token",
];
/// The cookie of a key session.
pub const KEY_SESSION_COOKIE: &str = "pinler_session";
/// The cookie of the workspace a person chose.
pub const WORKSPACE_COOKIE: &str = "pinler_workspace";
/// How long a key session lasts.
pub const KEY_SESSION_LIFETIME: Duration = Duration::hours(8);
/// How long a browser keeps the chosen workspace.
pub const WORKSPACE_COOKIE_LIFETIME: Duration = Duration::days(180);

/// The longest cookie of a key session that is opened at all.
const LONGEST_SEALED: usize = 4096;
const VERSION: u8 = 1;
const NONCE_LENGTH: usize = 12;
/// The key of a program without a secret for it. It ends with the program.
static RANDOM: LazyLock<Option<Key<Aes256Gcm>>> =
    LazyLock::new(|| Key::<Aes256Gcm>::try_generate().ok());
/// What the key of the seal is derived for, so the secret gives this use a key of its own.
const LABEL: &[u8] = b"pinler-key-session:v1";

/// What the cookies of a browser hold that lets someone in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserCredential {
    /// The session, or the key of a key session.
    pub credential: Credential,
    /// The workspace the person chose, with a session only. A wish: it is checked like the workspace header.
    pub chosen: Option<WorkspaceName>,
    /// The key session a key comes from. Whoever signed out of it has ended it, which its cookie does not say.
    pub key_session: Option<SessionDigest>,
}

impl BrowserCredential {
    /// Reads the cookies the way the old web app did: a session wins over a key session, and the name an encrypted
    /// connection guards is tried first. A key session that is too long, altered, ended or sealed under another secret
    /// counts as none, never as an error.
    #[must_use]
    pub fn of(headers: &HeaderMap, seal: &KeySessionSeal, now: OffsetDateTime) -> Option<Self> {
        let sent = |name: &str| cookie(headers, name).filter(|value| !value.is_empty());
        if let Some(session) = SESSION_COOKIES.into_iter().find_map(sent) {
            return Some(Self {
                credential: Credential::Session(Secret::new(session)),
                chosen: chosen_workspace(headers),
                key_session: None,
            });
        }
        let session = key_session(headers, seal, now)?;
        Some(Self {
            credential: Credential::Key(session.key),
            chosen: None,
            key_session: Some(session.digest),
        })
    }
}

/// The key session of the browser, also beside the session of an account. Nothing for a cookie the seal does not open.
pub(crate) fn key_session(
    headers: &HeaderMap,
    seal: &KeySessionSeal,
    now: OffsetDateTime,
) -> Option<KeySession> {
    seal.open(cookie(headers, KEY_SESSION_COOKIE)?, now)
}

/// What the cookie of a key session holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeySession {
    /// The key somebody pasted, or the key of a role of the demo.
    pub key: Secret,
    /// Stands for this one session, so its end can be remembered without its cookie.
    pub digest: SessionDigest,
    /// When the cookie opens nothing any more.
    pub ends_at: OffsetDateTime,
}

/// The workspace the browser names as the one the person chose, when it names one. A wish, see
/// [`BrowserCredential::chosen`].
#[must_use]
pub fn chosen_workspace(headers: &HeaderMap) -> Option<WorkspaceName> {
    let value = cookie(headers, WORKSPACE_COOKIE)?;
    let name = value.replace("%3A", ":").replace("%3a", ":");
    WorkspaceName::parse(name).ok()
}

/// The cookie that keeps the workspace a person chose. The `:` in the name of a person's workspace is written `%3A`, as
/// the old web app wrote it.
#[must_use]
pub fn keep_workspace(chosen: &WorkspaceName, is_encrypted: bool) -> String {
    let name = chosen.as_str().replace(':', "%3A");
    let lasts = WORKSPACE_COOKIE_LIFETIME.whole_seconds();
    let secure = if is_encrypted { "; Secure" } else { "" };
    format!("{WORKSPACE_COOKIE}={name}; Path=/; Max-Age={lasts}; HttpOnly; SameSite=Lax{secure}")
}

/// Seals the key of a key session into its cookie, and opens it again.
pub struct KeySessionSeal {
    cipher: Aes256Gcm,
}

impl fmt::Debug for KeySessionSeal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("KeySessionSeal(hidden)")
    }
}

/// What the cookie holds once it is opened.
#[derive(Serialize)]
struct Sealed<'a> {
    key: &'a str,
    end: i64,
}

#[derive(Deserialize)]
struct Opened {
    key: String,
    end: i64,
}

impl KeySessionSeal {
    /// The seal under a key derived from `PINLER_WEB_SESSION_SECRET`, the same after every restart, or under a random
    /// key where none is set. That one is the same everywhere in this program, so whoever opens a cookie knows what
    /// another part sealed. `None` when the computer gives no random bytes.
    #[must_use]
    pub fn new(key: &WebSessionKey) -> Option<Self> {
        let key = match key {
            WebSessionKey::Configured(secret) => derived(secret)?,
            WebSessionKey::Random => (*RANDOM)?,
        };
        Some(Self {
            cipher: Aes256Gcm::new(&key),
        })
    }

    /// The cookie of a key session that starts `now` and lasts [`KEY_SESSION_LIFETIME`]. `None` when the computer gives
    /// no random bytes, or when the cookie would be too long to open again.
    #[must_use]
    pub fn seal(&self, key: &Secret, now: OffsetDateTime) -> Option<String> {
        let end = (now + KEY_SESSION_LIFETIME).unix_timestamp();
        let plain = serde_json::to_vec(&Sealed {
            key: key.reveal(),
            end,
        });
        let plain = plain.ok()?;
        let nonce = Nonce::<Aes256Gcm>::try_generate().ok()?;
        let payload = Payload {
            msg: plain.as_slice(),
            aad: KEY_SESSION_COOKIE.as_bytes(),
        };
        let body = self.cipher.encrypt(&nonce, payload).ok()?;
        let mut sealed = vec![VERSION];
        sealed.extend(nonce);
        sealed.extend(body);
        let cookie = URL_SAFE_NO_PAD.encode(sealed);
        (cookie.len() <= LONGEST_SEALED).then_some(cookie)
    }

    /// The key session in its cookie. Nothing for a cookie that is too long, altered, ended or sealed under another
    /// secret. Whether somebody signed out of it is not known here.
    #[must_use]
    pub fn open(&self, cookie: &str, now: OffsetDateTime) -> Option<KeySession> {
        if cookie.len() > LONGEST_SEALED {
            return None;
        }
        let raw = URL_SAFE_NO_PAD.decode(cookie).ok()?;
        let (version, rest) = raw.split_first()?;
        if *version != VERSION {
            return None;
        }
        let (nonce, body) = rest.split_at_checked(NONCE_LENGTH)?;
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce).ok()?;
        let payload = Payload {
            msg: body,
            aad: KEY_SESSION_COOKIE.as_bytes(),
        };
        let plain = self.cipher.decrypt(&nonce, payload).ok()?;
        let opened: Opened = serde_json::from_slice(&plain).ok()?;
        let ends_at = OffsetDateTime::from_unix_timestamp(opened.end).ok()?;
        // Every seal takes a random nonce, so no two sessions share a digest, also for the same key.
        let digest = SessionDigest(Sha256::digest(&raw).into());
        (opened.end > now.unix_timestamp()).then(|| KeySession {
            key: Secret::new(opened.key),
            digest,
            ends_at,
        })
    }
}

fn derived(secret: &Secret) -> Option<Key<Aes256Gcm>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.reveal().as_bytes()).ok()?;
    mac.update(LABEL);
    let bytes = mac.finalize().into_bytes();
    Key::<Aes256Gcm>::try_from(bytes.as_slice()).ok()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;
    use axum::http::header::COOKIE;

    use super::*;

    const KEY: &str = "made-up-key-of-the-tests-repeated-twice-00000000";
    const START: i64 = 1_800_000_000;

    fn at(seconds: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(START + seconds).expect("a moment")
    }

    fn seal_of(secret: &str) -> KeySessionSeal {
        let key = WebSessionKey::Configured(Secret::new(secret));
        KeySessionSeal::new(&key).expect("a seal")
    }

    fn seal() -> KeySessionSeal {
        seal_of("made-up-web-session-secret-of-the-tests-0")
    }

    fn headers(cookies: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, HeaderValue::from_str(cookies).expect("a header"));
        headers
    }

    #[test]
    fn a_key_session_is_sealed_ends_and_rejects_altered_bytes() {
        let seal = seal();
        let cookie = seal.seal(&Secret::new(KEY), at(0)).expect("a cookie");
        assert!(!cookie.contains(KEY));
        let opened = |cookie: &str, seconds| {
            seal.open(cookie, at(seconds))
                .map(|session| session.key.reveal().to_owned())
        };
        let eight_hours = KEY_SESSION_LIFETIME.whole_seconds();
        assert_eq!(opened(&cookie, 1).as_deref(), Some(KEY));
        assert_eq!(opened(&cookie, eight_hours - 1).as_deref(), Some(KEY));
        assert_eq!(opened(&cookie, eight_hours), None);
        assert_eq!(opened(&cookie, eight_hours + 1), None);

        let mut bytes = URL_SAFE_NO_PAD.decode(&cookie).expect("base64url");
        bytes[30] ^= 1;
        assert_eq!(opened(&URL_SAFE_NO_PAD.encode(bytes), 1), None);
    }

    #[test]
    fn a_cookie_too_long_of_another_version_or_of_another_secret_opens_nothing() {
        let seal = seal();
        let cookie = seal.seal(&Secret::new(KEY), at(0)).expect("a cookie");
        assert!(
            seal_of("another-made-up-web-session-secret-000")
                .open(&cookie, at(1))
                .is_none()
        );
        assert!(seal.open(&"A".repeat(LONGEST_SEALED + 1), at(1)).is_none());
        let mut bytes = URL_SAFE_NO_PAD.decode(&cookie).expect("base64url");
        assert_eq!(bytes[0], VERSION);
        bytes[0] = VERSION + 1;
        assert!(seal.open(&URL_SAFE_NO_PAD.encode(bytes), at(1)).is_none());
        for wrong in ["", "not base64url!", "AQ"] {
            assert!(seal.open(wrong, at(1)).is_none(), "{wrong}");
        }
    }

    #[test]
    fn the_same_secret_opens_a_cookie_after_a_restart_and_a_random_key_does_not() {
        let cookie = seal().seal(&Secret::new(KEY), at(0)).expect("a cookie");
        let restarted = seal();
        assert_eq!(
            restarted
                .open(&cookie, at(1))
                .map(|session| session.key.reveal().to_owned())
                .as_deref(),
            Some(KEY)
        );
        let random = KeySessionSeal::new(&WebSessionKey::Random).expect("a seal");
        assert!(random.open(&cookie, at(1)).is_none());
        let own = random.seal(&Secret::new(KEY), at(0)).expect("a cookie");
        assert!(random.open(&own, at(1)).is_some());
        let another_part = KeySessionSeal::new(&WebSessionKey::Random).expect("a seal");
        assert!(another_part.open(&own, at(1)).is_some());
    }

    #[test]
    fn two_sessions_of_one_key_have_two_digests_and_one_keeps_its_own() {
        let seal = seal();
        let open = |cookie: &str, seconds| seal.open(cookie, at(seconds)).expect("it holds");
        let [first, second] = [0, 0].map(|start| {
            let cookie = seal.seal(&Secret::new(KEY), at(start));
            cookie.expect("a cookie")
        });
        let opened = open(&first, 1);
        assert_eq!(opened, open(&first, 2), "the same at every request");
        assert_eq!(opened.ends_at, at(KEY_SESSION_LIFETIME.whole_seconds()));
        assert_ne!(opened.digest, open(&second, 1).digest);
    }

    #[test]
    fn a_session_wins_over_a_key_session_and_the_guarded_name_comes_first() {
        let seal = seal();
        let sealed = seal.seal(&Secret::new(KEY), at(0)).expect("a cookie");
        let read = |cookies: String| {
            let found = BrowserCredential::of(&headers(&cookies), &seal, at(1));
            found.map(|found| {
                (
                    found.credential.kind(),
                    found.credential.reveal().to_owned(),
                )
            })
        };
        let both = format!(
            "pinler-id.session_token=plain; __Secure-pinler-id.session_token=guarded; pinler_session={sealed}"
        );
        assert_eq!(read(both), Some(("session", "guarded".to_owned())));
        let empty_guarded = format!(
            "__Secure-pinler-id.session_token=; pinler-id.session_token=plain; pinler_session={sealed}"
        );
        assert_eq!(read(empty_guarded), Some(("session", "plain".to_owned())));
        assert_eq!(
            read(format!("pinler_session={sealed}")),
            Some(("key", KEY.to_owned()))
        );
        assert_eq!(read(format!("pinler_session={sealed}x")), None);
        assert_eq!(read("other=1".to_owned()), None);
        assert!(BrowserCredential::of(&HeaderMap::new(), &seal, at(1)).is_none());
    }

    #[test]
    fn the_chosen_workspace_comes_with_a_session_when_it_is_a_workspace_name() {
        let seal = seal();
        let chosen = |workspace: &str| {
            let cookies =
                format!("pinler-id.session_token=a-session; pinler_workspace={workspace}");
            let found = BrowserCredential::of(&headers(&cookies), &seal, at(1)).expect("a session");
            found.chosen.map(|name| name.as_str().to_owned())
        };
        let person = "user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10";
        assert_eq!(chosen(person).as_deref(), Some(person));
        assert_eq!(
            chosen("user%3A0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10").as_deref(),
            Some(person)
        );
        assert_eq!(chosen("acme-agency").as_deref(), Some("acme-agency"));
        let too_long = "a".repeat(81);
        for wrong in [
            "",
            "user:short",
            "Acme",
            "acme%20agency",
            "acme,other",
            too_long.as_str(),
            "user:../x",
        ] {
            assert_eq!(chosen(wrong), None, "{wrong}");
        }
        let sealed = seal.seal(&Secret::new(KEY), at(0)).expect("a cookie");
        let cookies = format!("pinler_session={sealed}; pinler_workspace=acme-agency");
        let key = BrowserCredential::of(&headers(&cookies), &seal, at(1)).expect("a key");
        assert_eq!(key.chosen, None);
    }

    #[test]
    fn the_cookie_of_a_choice_is_read_back_as_the_same_workspace() {
        let person = "user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10";
        for name in [person, "acme-agency"] {
            let chosen = WorkspaceName::parse(name).expect("a name");
            let kept = keep_workspace(&chosen, true);
            let (pair, how) = kept.split_once("; ").expect("a cookie");
            assert_eq!(chosen_workspace(&headers(pair)), Some(chosen));
            assert_eq!(
                how,
                "Path=/; Max-Age=15552000; HttpOnly; SameSite=Lax; Secure"
            );
        }
        let plain = keep_workspace(&WorkspaceName::from_static("acme-agency"), false);
        assert!(plain.ends_with("; SameSite=Lax"), "{plain}");
    }

    #[test]
    fn printing_shows_the_kind_and_never_a_value() {
        let seal = seal();
        let sealed = seal.seal(&Secret::new(KEY), at(0)).expect("a cookie");
        let found =
            BrowserCredential::of(&headers(&format!("pinler_session={sealed}")), &seal, at(1));
        let printed = format!("{found:?} {seal:?}");
        assert!(printed.contains("Credential(key)"), "{printed}");
        assert!(!printed.contains(KEY), "{printed}");
        assert!(!printed.contains("made-up-web-session-secret"), "{printed}");
    }
}
