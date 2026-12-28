// SPDX-License-Identifier: Apache-2.0
//! What the receiving server found out about the sender.

use crate::Heads;

/// Whether the address of the sender is genuine, in the words of the server that took the mail in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Proof {
    /// The mail comes from where the address says.
    Proven,
    /// It comes from somewhere else.
    Forged,
    /// The server says nothing, or nothing that settles it.
    NotSaid,
}

/// Which server took the mail in. Whoever sends a mail can write results into it, so they count only where it is
/// certain that the server wrote them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TakenInBy<'a> {
    /// A server that puts one of these names in front of its results (RFC 8601). Results with another name or without
    /// one say nothing. Such a server removes results that arrive under its own name.
    Named(&'a [&'a str]),
    /// A server that writes results on top of every mail, without a name. The first ones count.
    AlwaysWrites,
    /// A server of which nothing is known. The first results may be those of the sender, so they never prove one. That
    /// a sender is forged still counts, because nobody writes this about a mail of their own.
    Unknown,
}

impl TakenInBy<'_> {
    pub(crate) fn wrote(self, results: &str) -> bool {
        let Self::Named(names) = self else {
            return true;
        };
        let results = plain(results);
        // A number behind the name is the version of the head.
        let first = results.split(';').next().unwrap_or_default();
        let name = first.split_whitespace().next().unwrap_or_default();
        names.iter().any(|known| known.eq_ignore_ascii_case(name))
    }
}

pub(crate) const RESULTS: &str = "Authentication-Results";

pub(crate) fn of(heads: &Heads, taken_in_by: TakenInBy<'_>) -> Proof {
    match said(heads) {
        Proof::Proven if taken_in_by == TakenInBy::Unknown => Proof::NotSaid,
        proof => proof,
    }
}

fn said(heads: &Heads) -> Proof {
    let Some((_, domain)) = heads.sender() else {
        return Proof::NotSaid;
    };
    let results = plain(heads.get(RESULTS).unwrap_or_default());
    let results: Vec<_> = results.split(';').filter_map(checked).collect();
    let speaks_for = |value: &str| {
        let owner = value.rsplit('@').next().unwrap_or_default();
        let below = domain.strip_suffix(owner);
        !owner.is_empty() && below.is_some_and(|below| below.is_empty() || below.ends_with('.'))
    };
    let property = |found: &Checked, names: &[&str]| {
        let mut values = found
            .properties
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()));
        values.next().map(|(_, value)| value.clone())
    };
    let policy = results.iter().find(|found| {
        found.method == "dmarc"
            && property(found, &["header.from"]).is_none_or(|from| speaks_for(&from))
    });
    match policy.map(|found| found.result.as_str()) {
        Some("pass") => return Proof::Proven,
        Some("fail") => return Proof::Forged,
        _ => {}
    }
    let is_proven = results.iter().any(|found| {
        let names: &[&str] = match found.method.as_str() {
            "dkim" => &["header.d", "header.i"],
            "spf" => &["smtp.mailfrom"],
            _ => return false,
        };
        found.result == "pass" && property(found, names).is_some_and(|value| speaks_for(&value))
    });
    if is_proven {
        Proof::Proven
    } else {
        Proof::NotSaid
    }
}

struct Checked {
    method: String,
    result: String,
    properties: Vec<(String, String)>,
}

/// `dkim=pass header.d=example.com`. The name of the server is none.
fn checked(part: &str) -> Option<Checked> {
    let mut pairs = part.split_whitespace().map(|pair| {
        let (name, value) = pair.split_once('=')?;
        Some((name.to_owned(), value.to_owned()))
    });
    let (method, result) = pairs.next()??;
    // `dmarc/1` names the version of the method.
    let method = method.split('/').next().unwrap_or_default().to_owned();
    let properties = pairs.flatten().collect();
    Some(Checked {
        method,
        result,
        properties,
    })
}

/// The results in small letters, without comments, quotes and the spaces around `=`.
fn plain(value: &str) -> String {
    let (mut depth, mut is_quoted, mut is_escaped) = (0_usize, false, false);
    let mut text = String::new();
    for sign in value.chars() {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match sign {
            '\\' => is_escaped = true,
            '"' if depth == 0 => is_quoted = !is_quoted,
            _ if is_quoted => {}
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth > 0 => {}
            '=' => {
                text.truncate(text.trim_end().len());
                text.push('=');
            }
            sign if sign.is_whitespace() && text.ends_with('=') => {}
            sign => text.push(sign.to_ascii_lowercase()),
        }
    }
    text
}
