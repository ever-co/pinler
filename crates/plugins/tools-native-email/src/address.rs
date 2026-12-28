// SPDX-License-Identifier: Apache-2.0
//! The form of an address, as a sending server would take it.

const LONGEST_ADDRESS: usize = 254;
const LONGEST_LOCAL: usize = 64;
const LONGEST_NAME: usize = 253;
const LONGEST_LABEL: usize = 63;
/// What a local part may hold besides letters and digits, without quotes.
const LOCAL_SIGNS: &str = "!#$%&'*+-/=?^_`{|}~.";

/// An address split into its two parts, the domain in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Address {
    pub(crate) local: String,
    pub(crate) domain: String,
}

impl Address {
    /// The address in the form it is compared in: the local part as written, the domain in lower case.
    pub(crate) fn text(&self) -> String {
        format!("{}@{}", self.local, self.domain)
    }
}

/// The parts of an address with a valid form. Quoted local parts and addresses at a bare address are refused, as most
/// sending services refuse them.
pub(crate) fn read(given: &str) -> Option<Address> {
    let given = given.trim();
    let (local, domain) = given.rsplit_once('@')?;
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    let local_fits = !local.is_empty()
        && local.len() <= LONGEST_LOCAL
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || LOCAL_SIGNS.contains(one));
    let fits = local_fits && given.len() <= LONGEST_ADDRESS && is_domain(&domain);
    fits.then(|| Address {
        local: local.to_owned(),
        domain,
    })
}

/// A name of two labels or more, each of letters, digits and hyphens, the last one no number.
fn is_domain(name: &str) -> bool {
    let labels: Vec<&str> = name.split('.').collect();
    let fits = |label: &&str| {
        let characters = label
            .chars()
            .all(|one| one.is_ascii_alphanumeric() || one == '-');
        let ends = !label.starts_with('-') && !label.ends_with('-');
        !label.is_empty() && label.len() <= LONGEST_LABEL && characters && ends
    };
    let ending = labels.last().copied().unwrap_or_default();
    let is_number = ending.chars().all(|one| one.is_ascii_digit());
    name.len() <= LONGEST_NAME && labels.len() >= 2 && labels.iter().all(fits) && !is_number
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_as_a_sending_server_takes_it() {
        let jane = read(" Jane.Roe+news@Example.COM ").map(|address| address.text());
        assert_eq!(jane.as_deref(), Some("Jane.Roe+news@example.com"));
        let wrong = [
            "",
            "jane",
            "jane@",
            "@example.com",
            "jane..roe@example.com",
            ".jane@example.com",
            "jane roe@example.com",
            "jane@example",
            "jane@192.168.0.1",
            "jane@-example.com",
            "\"jane\"@example.com",
        ];
        for one in wrong {
            assert_eq!(read(one), None, "{one}");
        }
    }
}
