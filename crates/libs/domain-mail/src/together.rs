// SPDX-License-Identifier: Apache-2.0
//! Whether the domain a mail was checked for is the one of the address it comes from.

/// How closely two domains have to match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Match {
    /// Both belong to the same owner, such as `mail.example.com` and `example.com`.
    Relaxed,
    /// They are the same.
    Strict,
}

/// Whether the domain of a key or of the address for returned mail belongs to the domain of the sender.
///
/// One of them can lie above the other. Two that lie side by side belong together under the domain whose DMARC record
/// speaks for both, which is `owner`.
pub fn belong_together(checked: &str, sender: &str, how: Match, owner: Option<&str>) -> bool {
    let (checked, sender) = (bare(checked), bare(sender));
    if checked.is_empty() || sender.is_empty() {
        return false;
    }
    if how == Match::Strict {
        return checked == sender;
    }
    let share_owner = owner.map(bare).is_some_and(|owner| {
        owner.contains('.') && lies_in(&checked, &owner) && lies_in(&sender, &owner)
    });
    share_owner || lies_in(&checked, &sender) || lies_in(&sender, &checked)
}

fn bare(domain: &str) -> String {
    domain.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn lies_in(domain: &str, above: &str) -> bool {
    let below = domain.strip_suffix(above);
    above.contains('.') && below.is_some_and(|below| below.is_empty() || below.ends_with('.'))
}
