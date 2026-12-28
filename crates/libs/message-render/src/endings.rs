// SPDX-License-Identifier: Apache-2.0
//! The endings of web addresses, out of `data/top-level-domains.yaml`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;

const FILE: &str = include_str!("../data/top-level-domains.yaml");

/// What is asked of the file. Its schema stands beside it, and a guard compares them.
#[derive(Debug, Deserialize)]
struct Endings {
    names: BTreeSet<String>,
    reserved: Reserved,
    other_alphabets: BTreeMap<String, String>,
    legal_forms: BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
struct Reserved {
    names: BTreeSet<String>,
}

static ENDINGS: LazyLock<Option<Endings>> = LazyLock::new(|| serde_saphyr::from_str(FILE).ok());

/// Whether a site can end like this. It is asked in small letters. Without the file everything counts as an ending, so
/// that a name is rather left out than sent.
pub(crate) fn is_an_ending(name: &str) -> bool {
    ENDINGS.as_ref().is_none_or(|known| {
        known.names.contains(name)
            || known.reserved.names.contains(name)
            || known.other_alphabets.contains_key(name)
            || known.other_alphabets.values().any(|one| one == name)
    })
}

/// Whether this is a legal form that is written like an address, such as "co.kg".
pub(crate) fn is_a_legal_form(name: &str) -> bool {
    let known = ENDINGS.as_ref();
    known.is_some_and(|known| known.legal_forms.contains(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_read_and_knows_both_spellings_of_another_alphabet() {
        let known = ENDINGS.as_ref().expect("the file");
        assert!(known.names.len() > 1200);
        for ending in ["com", "no", "example", "xn--p1ai", "рф", "公司"] {
            assert!(is_an_ending(ending), "{ending}");
        }
        for other in ["smith", "gallen", "js", "", "COM"] {
            assert!(!is_an_ending(other), "{other}");
        }
        assert!(is_a_legal_form("co.kg") && !is_a_legal_form("boats.co.kg"));
    }
}
