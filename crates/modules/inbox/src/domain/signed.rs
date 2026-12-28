// SPDX-License-Identifier: Apache-2.0
//! An address with a sign of ours in it. An answer goes there, so it finds the mail it answers even when it names none:
//! `hello+r4k…@example.com`.
//!
//! The sign is an `r` and then, as base32 in small letters, the number of a key, the id of the mail and the first bytes of
//! a hash that only the workspace can make. Nobody else can make one up, and a changed letter makes it worthless.

use data_encoding::BASE32_NOPAD;
use ever_pinler_inbox_api::SentMessageId;
use ever_pinler_mail_api::Address;
use sea_orm::prelude::Uuid;

use crate::keys::Key;

/// What a sign begins with, so that a word after a plus is hardly ever taken for one.
const BEGINS: char = 'r';

/// How many bytes of the hash stand in it.
const MARK: usize = 10;

/// The number of the key, the id and the mark.
const BYTES: usize = 2 + 16 + MARK;

/// How long a sign is, in characters.
const LENGTH: usize = 46;

/// The longest name before the `@` that every mail server takes.
const NAME: usize = 64;

/// The sign an address carried. Nobody has checked it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sign {
    /// The number of the key it says it was made with.
    pub(crate) key: u16,
    /// The mail it says it belongs to.
    pub(crate) sent: SentMessageId,
    mark: [u8; MARK],
}

fn signed_bytes(key: u16, sent: SentMessageId) -> [u8; BYTES - MARK] {
    let mut bytes = [0; BYTES - MARK];
    let (number, id) = bytes.split_at_mut(2);
    number.copy_from_slice(&key.to_be_bytes());
    id.copy_from_slice(sent.uuid().as_bytes());
    bytes
}

/// The address of a sender with the sign of this mail in it. Nothing when it would be too long for some server: then the
/// answers go to the plain address.
pub(crate) fn sign(address: &Address, key: &Key, sent: SentMessageId) -> Option<Address> {
    let signed = signed_bytes(key.number, sent);
    let mark: [u8; MARK] = key.sign(&signed);
    let sign = BASE32_NOPAD.encode(&[&signed[..], &mark[..]].concat());
    let (name, domain) = address.as_str().rsplit_once('@')?;
    let name = format!("{name}+{BEGINS}{}", sign.to_ascii_lowercase());
    if name.len() > NAME {
        return None;
    }
    Address::parse(&format!("{name}@{domain}")).ok()
}

/// The sign in an address, if there is one.
pub(crate) fn read(address: &Address) -> Option<Sign> {
    let (name, _) = address.as_str().rsplit_once('@')?;
    let sign = name.rsplit('+').next()?;
    if sign.len() != LENGTH || !sign.is_ascii() {
        return None;
    }
    let (first, rest) = sign.split_at(1);
    if !first.eq_ignore_ascii_case(BEGINS.encode_utf8(&mut [0; 4])) {
        return None;
    }
    let bytes = BASE32_NOPAD
        .decode(rest.to_ascii_uppercase().as_bytes())
        .ok()?;
    let (number, rest) = bytes.split_first_chunk::<2>()?;
    let (id, mark) = rest.split_first_chunk::<16>()?;
    Some(Sign {
        key: u16::from_be_bytes(*number),
        sent: SentMessageId(Uuid::from_bytes(*id)),
        mark: mark.try_into().ok()?,
    })
}

impl Sign {
    /// Whether this key made it.
    pub(crate) fn is_by(&self, key: &Key) -> bool {
        key.number == self.key && key.signed(&signed_bytes(self.key, self.sent), &self.mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SENT: SentMessageId = SentMessageId(Uuid::from_u128(0x5E4_0001));

    fn address(text: &str) -> Address {
        Address::parse(text).expect("an address")
    }

    fn key(number: u16) -> Key {
        Key::made_up(number, b"made up for a test")
    }

    #[test]
    fn an_answer_to_a_signed_address_names_its_mail() {
        let signed = sign(&address("hello@example.com"), &key(700), SENT);
        let signed = signed.expect("an address");
        let (name, domain) = signed.as_str().split_once('@').expect("both");
        assert_eq!((name.len(), domain), (5 + 1 + LENGTH, "example.com"));
        assert_eq!(name, name.to_ascii_lowercase());
        let found = read(&signed).expect("a sign");
        assert_eq!((found.key, found.sent), (700, SENT));
        assert!(found.is_by(&key(700)));

        let loud = address(&signed.as_str().to_ascii_uppercase());
        assert!(read(&loud).is_some_and(|sign| sign.is_by(&key(700))));
        let own_domain = address(&signed.as_str().replace("hello+", ""));
        assert_eq!(read(&own_domain), Some(found), "without a name before it");
    }

    #[test]
    fn a_changed_letter_and_another_key_are_noticed() {
        let signed = sign(&address("hello@example.com"), &key(700), SENT);
        let signed = signed.expect("an address").as_str().to_owned();
        let start = "hello+r".len();
        let end = signed.find('@').expect("a domain");
        for place in start..end {
            let mut changed = signed.clone().into_bytes();
            changed[place] = if changed[place] == b'a' { b'b' } else { b'a' };
            let changed = String::from_utf8(changed).expect("letters");
            let found = read(&address(&changed));
            let counts = found.is_some_and(|sign| sign.is_by(&key(700)));
            assert!(!counts, "the letter at {place}");
        }
        let found = read(&address(&signed)).expect("a sign");
        assert!(!found.is_by(&Key::made_up(700, b"another workspace")));
        assert!(!found.is_by(&key(701)), "the number is signed too");
    }

    #[test]
    fn a_name_that_leaves_no_room_stays_plain() {
        let longest = address("seventeen-letters@example.com");
        let signed = sign(&longest, &key(1), SENT).expect("it just fits");
        assert_eq!(signed.as_str().find('@'), Some(NAME));
        let longer = address("eighteen-lettersss@example.com");
        assert_eq!(sign(&longer, &key(1), SENT), None);
        let with_a_word = address("hello+news@example.com");
        let signed = sign(&with_a_word, &key(1), SENT).expect("an address");
        assert!(read(&signed).is_some_and(|sign| sign.is_by(&key(1))));
        for plain in [
            "hello@example.com",
            "hello+news@example.com",
            "r@example.com",
        ] {
            assert_eq!(read(&address(plain)), None, "{plain}");
        }
    }
}
