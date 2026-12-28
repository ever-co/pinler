// SPDX-License-Identifier: Apache-2.0
//! Where a person and their address come from. It is always kept, because it decides who may write to them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::check::{SITE_NEEDED, Wrong, host_name, host_of_link};

const PLACE_LENGTH: usize = 500;

/// How somebody got into the workspace.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// They signed up themselves.
    SignedUp,
    /// A file held them.
    Imported,
    /// Somebody typed them in.
    Typed,
    /// Somebody read them on a page.
    Page,
    /// A tool found them.
    Tool,
    /// They wrote to us.
    WroteToUs,
    /// Another system of the workspace holds them.
    Synced,
}

impl SourceKind {
    /// Whether the person gave us the address themselves. Then the place it was sent from says nothing against it.
    #[must_use]
    pub const fn is_from_the_person(self) -> bool {
        matches!(self, Self::SignedUp | Self::WroteToUs)
    }

    /// Whether somebody read it at a site, which then has to be named.
    #[must_use]
    pub const fn names_a_site(self) -> bool {
        matches!(self, Self::Page | Self::Tool)
    }
}

/// On what ground this person may be written to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Basis {
    /// They said yes.
    Consent,
    /// They bought something.
    Customer,
    /// They asked us something.
    AskedUs,
    /// Their address is there for business.
    BusinessContact,
    /// None is known.
    None,
}

/// Whether the place an address was found at lets people write to it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum AllowsMail {
    /// It does.
    Yes,
    /// Its rules forbid it.
    No,
    /// Nobody read its rules.
    Unknown,
}

/// Where somebody comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Source {
    /// How they got in.
    pub kind: SourceKind,
    /// Where exactly, in words or as a web address: the name of a file, a form, a page.
    pub place: String,
    /// The site it was read at. A page and a tool have to name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// On what ground they may be written to.
    pub basis: Basis,
    /// Whether that place lets people write to its addresses.
    pub allows_mail: AllowsMail,
}

impl Source {
    /// The sites this names: its own, and the one its place is an address of.
    pub fn hosts(&self) -> impl Iterator<Item = String> {
        let named = self.host.as_deref().and_then(host_name);
        named.into_iter().chain(host_of_link(&self.place))
    }

    pub(crate) fn check(&self, wrong: &mut Wrong) -> Self {
        self.check_at("source", wrong)
    }

    /// The same for one that stands elsewhere in the input.
    pub(crate) fn check_at(&self, path: &str, wrong: &mut Wrong) -> Self {
        let place = self.place.trim();
        wrong.length(&format!("{path}.place"), place, PLACE_LENGTH);
        let host = self.host.as_deref().map(host_name);
        if host == Some(None) {
            wrong.add(&format!("{path}.host"), "must be the name of a site");
        }
        if host.is_none() && self.kind.names_a_site() {
            wrong.add(&format!("{path}.host"), SITE_NEEDED);
        }
        Self {
            place: place.to_owned(),
            host: host.flatten(),
            ..self.clone()
        }
    }
}

/// A source as it is kept with a person.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct KnownSource {
    /// Where they come from.
    #[serde(flatten)]
    pub source: Source,
    /// Whether it brought their address. A login at a site brings none.
    pub brought_address: bool,
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn read_at(kind: SourceKind, host: Option<&str>) -> Source {
        Source {
            kind,
            place: " https://Blog.example.com/team ".to_owned(),
            host: host.map(str::to_owned),
            at: datetime!(2026-03-02 09:00 UTC),
            basis: Basis::BusinessContact,
            allows_mail: AllowsMail::Unknown,
        }
    }

    #[test]
    fn a_page_and_a_tool_name_the_site() {
        for kind in [SourceKind::Page, SourceKind::Tool] {
            let mut wrong = Wrong::default();
            read_at(kind, None).check(&mut wrong);
            let problem = wrong.or(()).expect_err("no site");
            assert_eq!(problem.errors[0].path, "source.host");
            assert_eq!(problem.errors[0].message, SITE_NEEDED);
        }
        let mut wrong = Wrong::default();
        let kept = read_at(SourceKind::Page, Some("Example.COM")).check(&mut wrong);
        assert_eq!(wrong.or(()), Ok(()));
        let hosts: Vec<String> = kept.hosts().collect();
        assert_eq!(hosts, ["example.com", "blog.example.com"]);
        let mut wrong = Wrong::default();
        read_at(SourceKind::Typed, None).check(&mut wrong);
        assert_eq!(wrong.or(()), Ok(()));
        let mut wrong = Wrong::default();
        read_at(SourceKind::Typed, Some("a page")).check(&mut wrong);
        assert!(wrong.or(()).is_err());
    }

    #[test]
    fn a_source_is_written_in_the_words_of_the_contract() {
        let known = KnownSource {
            source: read_at(SourceKind::WroteToUs, None),
            brought_address: true,
        };
        let written = serde_json::to_value(&known).expect("JSON");
        let expected = serde_json::json!({
            "kind": "wrote-to-us",
            "place": " https://Blog.example.com/team ",
            "at": "2026-03-02T09:00:00Z",
            "basis": "business-contact",
            "allows_mail": "unknown",
            "brought_address": true,
        });
        assert_eq!(written, expected);
        let back: KnownSource = serde_json::from_value(written).expect("a source");
        assert_eq!(back, known);
    }
}
