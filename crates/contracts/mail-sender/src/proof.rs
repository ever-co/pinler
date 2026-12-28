// SPDX-License-Identifier: Apache-2.0
//! What every plugin checks of a request before it reads it.
//!
//! The order is always the same: how large it is, the proof over the bytes as they came, how old it is, and only then what
//! it says. A request that fails anywhere is [`callback_refused`]: the host answers 401 and nothing changes. The error
//! says which step failed and nothing of the request.
//!
//! The signature itself is the plugin's own, because each service signs in its own way.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::secret::Secret;
use time::{Duration, OffsetDateTime};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::callback::{RawRequest, RawValue};
use crate::failure::callback_refused;

/// How large a request with reports is at most, in bytes.
pub const CALLBACK_BYTES: usize = 1024 * 1024;

/// How large a request is at most when the service takes mail in, in bytes.
pub const CALLBACK_WITH_MAIL_BYTES: usize = 25 * 1024 * 1024;

/// How old a signed request may be when the service documents no other time.
pub const CALLBACK_WINDOW_MINUTES: u32 = 5;

/// How far the clock of a service may be ahead of ours.
const AHEAD: Duration = Duration::minutes(5);

impl RawRequest {
    /// Refuses a request that is too large. A service that takes mail in may send more.
    pub fn fits(&self, takes_mail_in: bool) -> Answer<()> {
        let most = if takes_mail_in {
            CALLBACK_WITH_MAIL_BYTES
        } else {
            CALLBACK_BYTES
        };
        if self.body.0.len() > most {
            return Err(callback_refused("size"));
        }
        Ok(())
    }

    /// The one header of this name, whatever its case. One that is missing or stands there twice is refused, because then
    /// it is not clear which one is proven.
    pub fn header(&self, name: &str) -> Answer<&str> {
        only(&self.headers, |one| one.eq_ignore_ascii_case(name))
            .ok_or_else(|| callback_refused("header"))
    }

    /// The one value of this name in the address, refused in the same way.
    pub fn query_value(&self, name: &str) -> Answer<&str> {
        only(&self.query, |one| one == name).ok_or_else(|| callback_refused("query"))
    }

    /// Refuses a request that does not bring this name and password, as a service without a signature sends them.
    pub fn brings_password(&self, name: &str, password: &Secret) -> Answer<()> {
        let refused = || callback_refused("password");
        let (scheme, packed) = self
            .header("authorization")?
            .split_once(' ')
            .ok_or_else(refused)?;
        let brought = STANDARD.decode(packed.trim()).map_err(|_| refused())?;
        let wanted = format!("{name}:{}", password.reveal());
        let is_basic = scheme.eq_ignore_ascii_case("basic");
        if is_basic && is_same(&brought, wanted.as_bytes()) {
            return Ok(());
        }
        Err(refused())
    }
}

fn only(values: &[RawValue], is_named: impl Fn(&str) -> bool) -> Option<&str> {
    let mut found = values.iter().filter(|one| is_named(&one.name));
    let first = found.next()?;
    let is_alone = found.next().is_none();
    is_alone.then_some(first.value.as_str())
}

/// Refuses a request that was signed too long ago, or in the future.
pub fn is_fresh(signed_at: OffsetDateTime, now: OffsetDateTime, window_minutes: u32) -> Answer<()> {
    let age = now - signed_at;
    if age <= Duration::minutes(i64::from(window_minutes)) && age >= -AHEAD {
        return Ok(());
    }
    Err(callback_refused("time"))
}

/// Whether two texts are the same, in a time that does not tell where they differ.
#[must_use]
pub fn is_same(brought: &[u8], wanted: &[u8]) -> bool {
    let differs = |all: u8, (one, other): (&u8, &u8)| all | (one ^ other);
    let difference = brought.iter().zip(wanted).fold(0, differs);
    brought.len() == wanted.len() && std::hint::black_box(difference) == 0
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::outbound::Bytes;
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-03-02 12:00 UTC);

    fn value(name: &str, value: &str) -> RawValue {
        RawValue {
            name: name.to_owned(),
            value: value.to_owned(),
        }
    }

    fn with_header(headers: Vec<RawValue>) -> RawRequest {
        RawRequest {
            headers,
            query: Vec::new(),
            body: Bytes(Vec::new()),
        }
    }

    fn step(answer: Answer<()>) -> String {
        let error = answer.expect_err("a refusal");
        assert_eq!(error.code, "callback_refused");
        error.log
    }

    #[test]
    fn a_request_is_1_mb_and_25_mb_with_mail() {
        let sized = |bytes| RawRequest {
            headers: Vec::new(),
            query: Vec::new(),
            body: Bytes(vec![0; bytes]),
        };
        assert_eq!(sized(CALLBACK_BYTES).fits(false), Ok(()));
        assert_eq!(step(sized(CALLBACK_BYTES + 1).fits(false)), "size");
        assert_eq!(sized(CALLBACK_BYTES + 1).fits(true), Ok(()));
        assert_eq!(sized(CALLBACK_WITH_MAIL_BYTES).fits(true), Ok(()));
        assert_eq!(step(sized(CALLBACK_WITH_MAIL_BYTES + 1).fits(true)), "size");
    }

    #[test]
    fn a_header_stands_there_once() {
        let one = with_header(vec![value("Svix-Id", "7")]);
        assert_eq!(one.header("svix-id"), Ok("7"));
        assert_eq!(step(one.header("svix-timestamp").map(|_| ())), "header");
        let twice = with_header(vec![value("svix-id", "7"), value("Svix-Id", "8")]);
        assert_eq!(step(twice.header("svix-id").map(|_| ())), "header");
        let mut query = with_header(Vec::new());
        query.query = vec![value("token", "a")];
        assert_eq!(query.query_value("token"), Ok("a"));
        assert_eq!(step(query.query_value("Token").map(|_| ())), "query");
    }

    #[test]
    fn a_request_is_as_old_as_the_service_says() {
        let signed = |seconds| NOW - Duration::seconds(seconds);
        assert_eq!(is_fresh(signed(0), NOW, 5), Ok(()));
        assert_eq!(is_fresh(signed(300), NOW, 5), Ok(()));
        assert_eq!(step(is_fresh(signed(301), NOW, 5)), "time");
        assert_eq!(is_fresh(signed(301), NOW, 60), Ok(()));
        assert_eq!(is_fresh(signed(-300), NOW, 60), Ok(()));
        assert_eq!(step(is_fresh(signed(-301), NOW, 60)), "time");
    }

    #[test]
    fn a_password_is_the_whole_one() {
        let password = Secret::new("made-up:word");
        let sent = |text: &str| {
            let packed = STANDARD.encode(text);
            with_header(vec![value("Authorization", &format!("Basic {packed}"))])
        };
        let good = sent("pinler:made-up:word");
        assert_eq!(good.brings_password("pinler", &password), Ok(()));
        for wrong in [
            "pinler:made-up:wore",
            "pinler:made-up:wor",
            "Pinler:made-up:word",
            "",
        ] {
            assert_eq!(
                step(sent(wrong).brings_password("pinler", &password)),
                "password"
            );
        }
        let plain = with_header(vec![value("authorization", "pinler:made-up:word")]);
        assert_eq!(step(plain.brings_password("pinler", &password)), "password");
        let nothing = with_header(Vec::new());
        assert_eq!(step(nothing.brings_password("pinler", &password)), "header");
    }
}
