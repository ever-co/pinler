// SPDX-License-Identifier: Apache-2.0
//! The seam for stored files: uploads and the files the product writes.
//!
//! One provider per installation keeps them: a folder of the server or of the desktop, or an object store. A file is
//! bytes under a [`StorageKey`]; the module that wrote it keeps what it is, who it belongs to and what type it has.
//! Writing a key again replaces the file whole, so a reader sees the old bytes or the new ones, never a part.

pub mod failure;
#[cfg(feature = "testing")]
pub mod testing;

mod key;

pub use key::{KeyError, LONGEST, StorageKey, WRITING};

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use ever_pinler_plugin_api::outbound::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most keys one page of a listing holds.
pub const MOST_PER_PAGE: u16 = 1000;

/// A file to keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Put {
    /// Where.
    pub key: StorageKey,
    /// What.
    pub bytes: Bytes,
}

/// One page of the keys that start with a prefix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Listing {
    /// The start every key has, as `acme/covers/`. Empty: every key.
    #[serde(default)]
    pub prefix: String,
    /// The page starts after this key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<StorageKey>,
    /// At most this many keys, and never more than [`MOST_PER_PAGE`].
    pub limit: u16,
}

/// A page of keys, in the order of their bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Listed {
    /// The keys.
    pub keys: Vec<StorageKey>,
    /// Whether more keys follow the last one.
    pub more: bool,
}

contract! {
    /// Keeps the files of the installation.
    pub trait Storage = "storage" @ 1, Provider {
        /// Keeps a file, in place of the one with its key.
        fn put(Put) -> Nothing as "put", resend Safe;
        /// The bytes of a file, when there is one.
        fn get(StorageKey) -> Option<Bytes> as "get", resend Safe;
        /// Removes a file, and says whether there was one.
        fn delete(StorageKey) -> bool as "delete", resend Safe;
        /// A page of the keys that start with a prefix.
        fn list(Listing) -> Listed as "list", resend Safe;
    }
}

/// The page a provider gives back from every key it holds that starts with the prefix, in any order. A page holds one
/// key at least, so a caller that goes on while there is more always gets to the end.
#[must_use]
pub fn page(listing: &Listing, keys: impl IntoIterator<Item = StorageKey>) -> Listed {
    let limit = usize::from(listing.limit.clamp(1, MOST_PER_PAGE));
    let is_after = |key: &StorageKey| listing.after.as_ref().is_none_or(|after| key > after);
    let mut found: Vec<StorageKey> = keys
        .into_iter()
        .filter(|key| key.as_str().starts_with(&listing.prefix) && is_after(key))
        .collect();
    found.sort();
    let more = found.len() > limit;
    found.truncate(limit);
    Listed { keys: found, more }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(texts: &[&str]) -> Vec<StorageKey> {
        texts
            .iter()
            .map(|text| StorageKey::new(*text).expect("a key"))
            .collect()
    }

    fn listing(prefix: &str, after: Option<&str>, limit: u16) -> Listing {
        Listing {
            prefix: prefix.to_owned(),
            after: after.map(|text| StorageKey::new(text).expect("a key")),
            limit,
        }
    }

    #[test]
    fn a_page_is_sorted_cut_and_says_whether_more_follow() {
        let held = keys(&["acme/c", "acme/a", "globex/a", "acme/b"]);
        let first = page(&listing("acme/", None, 2), held.clone());
        assert_eq!(
            first,
            Listed {
                keys: keys(&["acme/a", "acme/b"]),
                more: true
            }
        );
        let last = page(&listing("acme/", Some("acme/b"), 2), held.clone());
        assert_eq!(
            last,
            Listed {
                keys: keys(&["acme/c"]),
                more: false
            }
        );
        let exact = page(&listing("acme/", None, 3), held);
        assert!(!exact.more);
    }

    #[test]
    fn a_page_holds_one_key_at_least_and_a_thousand_at_most() {
        let held: Vec<StorageKey> = (0..1001)
            .map(|number| StorageKey::new(format!("k/{number:04}")).expect("a key"))
            .collect();
        let none_asked = page(&listing("", None, 0), held.clone());
        assert_eq!((none_asked.keys.len(), none_asked.more), (1, true));
        let too_many = page(&listing("", None, u16::MAX), held);
        assert_eq!((too_many.keys.len(), too_many.more), (1000, true));
    }
}
