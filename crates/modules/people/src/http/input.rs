// SPDX-License-Identifier: Apache-2.0
//! What a request says about somebody, and how it becomes what the contract asks for.

use std::collections::BTreeMap;

use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_people_api::{
    AllowsMail, Basis, Elsewhere, Profile, SOURCE_NEEDED, Source, SourceKind, Whom, WrittenAddress,
    check_details,
};
use serde::{Deserialize, Deserializer};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::or_nothing::OrNothing;

const WHOM_NEEDED: &str = "Give an address, or a login with its link.";
const ONE_OF_THEM: &str = "Give an address or a login, not both.";
const PLACE_NEEDED: &str =
    "Say where you know this person from, or give the page you read the address on.";

/// The members of the contract by the names they have in a request.
const NAMES: [(&str, &str); 14] = [
    ("profile.first_name", "firstName"),
    ("profile.last_name", "lastName"),
    ("profile.company", "company"),
    ("profile.phone", "phone"),
    ("profile.country", "country"),
    ("profile.locale", "language"),
    ("profile.time_zone", "timeZone"),
    ("profile.note", "note"),
    ("profile.custom", "ownFields"),
    ("whom.host", "login.host"),
    ("whom.login", "login.name"),
    ("whom.link", "login.link"),
    ("whom.address", "address"),
    ("add", "tags"),
];

/// The same refusal with the members named as whoever sent the request knows them.
pub(super) fn in_words_of_the_request(mut problem: Problem) -> Problem {
    for error in &mut problem.errors {
        if let Some((_, name)) = NAMES.iter().find(|(path, _)| *path == error.path) {
            (*name).clone_into(&mut error.path);
        } else if let Some(key) = error.path.strip_prefix("profile.custom.") {
            error.path = format!("ownFields.{key}");
        }
    }
    problem
}

fn wrong(path: &str, message: &str) -> Problem {
    let path = path.to_owned();
    let message = message.to_owned();
    check_details(vec![FieldProblem { path, message }])
}

/// A login somebody has at another place.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonLoginInput)]
pub(crate) struct LoginInput {
    /// The host, such as `github.com`.
    host: String,
    /// The name they have there.
    name: String,
    /// The https address of their page there.
    link: String,
}

/// How somebody is known. Consent is none of these: it comes from the person, with a sign-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = PersonKnownAs)]
pub(crate) enum KnownAs {
    /// Is a customer.
    Customer,
    /// Asked us something.
    AskedUs,
    /// Known from work. It asks for the place.
    BusinessContact,
    /// None of these. The person can be kept, and nothing can be sent to them.
    None,
}

/// How somebody is known, and where from.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonSourceInput)]
pub(crate) struct SourceInput {
    basis: KnownAs,
    /// Where exactly, in words or as the address of a page.
    #[schema(required = false, max_length = 500)]
    place: Option<String>,
}

impl SourceInput {
    /// The source as it is kept. An address somebody read on a page is from that page: its rules count, and the person has
    /// to be told.
    pub(super) fn source(self, now: OffsetDateTime) -> Result<Source, Problem> {
        let place = self.place.as_deref().unwrap_or_default().trim().to_owned();
        let basis = match self.basis {
            KnownAs::Customer => Basis::Customer,
            KnownAs::AskedUs => Basis::AskedUs,
            KnownAs::BusinessContact => Basis::BusinessContact,
            KnownAs::None => Basis::None,
        };
        let mut source = Source {
            kind: SourceKind::Typed,
            place,
            host: None,
            at: now,
            basis,
            allows_mail: AllowsMail::Unknown,
        };
        if self.basis == KnownAs::BusinessContact {
            if source.place.is_empty() {
                return Err(wrong("source.place", PLACE_NEEDED));
            }
            let page = source.hosts().next();
            if page.is_some() {
                source.kind = SourceKind::Page;
                source.host = page;
            }
        }
        Ok(source)
    }
}

/// A person to add.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = NewPerson)]
pub(crate) struct NewPerson {
    /// Their mail address. Without one the person needs a login.
    #[schema(required = false, max_length = 254)]
    address: Option<String>,
    /// A login they have elsewhere, for somebody whose address nobody knows.
    #[schema(required = false)]
    login: Option<LoginInput>,
    #[schema(required = false, max_length = 200)]
    first_name: Option<String>,
    #[schema(required = false, max_length = 200)]
    last_name: Option<String>,
    /// Where they work.
    #[schema(required = false, max_length = 200)]
    company: Option<String>,
    #[schema(required = false, max_length = 40)]
    phone: Option<String>,
    /// The country they live in, as two capital letters, such as DE.
    #[schema(required = false)]
    country: Option<String>,
    /// The language they read, such as de or pt-BR.
    #[schema(required = false)]
    language: Option<String>,
    /// The time zone they live in, such as Europe/Berlin.
    #[schema(required = false)]
    time_zone: Option<String>,
    /// What to remember about them.
    #[schema(required = false, max_length = 5000)]
    note: Option<String>,
    /// The fields the project has of its own, by their key.
    #[schema(required = false)]
    own_fields: Option<BTreeMap<String, String>>,
    /// How this person is known. Nobody is added without it.
    #[schema(required = false)]
    source: Option<SourceInput>,
}

/// Somebody to add, in the words of the contract.
#[derive(Debug)]
pub(super) struct Wanted {
    pub(super) whom: Whom,
    pub(super) profile: Profile,
    pub(super) source: Source,
}

impl NewPerson {
    pub(super) fn wanted(self, now: OffsetDateTime) -> Result<Wanted, Problem> {
        let address = self.address.filter(|text| !text.trim().is_empty());
        let whom = match (address, self.login) {
            (Some(address), None) => Whom::Address(WrittenAddress(address)),
            (None, Some(login)) => Whom::Elsewhere(Elsewhere {
                host: login.host,
                login: login.name,
                link: login.link,
            }),
            (Some(_), Some(_)) => return Err(wrong("login", ONE_OF_THEM)),
            (None, None) => return Err(wrong("address", WHOM_NEEDED)),
        };
        let source = self.source.ok_or_else(|| wrong("source", SOURCE_NEEDED))?;
        Ok(Wanted {
            whom,
            profile: Profile {
                first_name: self.first_name,
                last_name: self.last_name,
                company: self.company,
                phone: self.phone,
                country: self.country,
                locale: self.language,
                time_zone: self.time_zone,
                note: self.note,
                custom: self.own_fields.unwrap_or_default(),
            },
            source: source.source(now)?,
        })
    }
}

/// A member that may be left out, given, or given as null. The contract clears a detail with an empty text.
pub(super) fn cleared_by_null<'de, D: Deserializer<'de>>(
    read: D,
) -> Result<Option<String>, D::Error> {
    Ok(Some(Option::deserialize(read)?.unwrap_or_default()))
}

/// A member that may be left out, given, or given as null, whatever it holds.
pub(super) fn given_or_null<'de, D, T>(read: D) -> Result<Option<OrNothing<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let given: Option<T> = Option::deserialize(read)?;
    Ok(Some(given.into()))
}

/// What changes about a person. A member that is left out stays as it is, and null clears it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PersonChanges)]
pub(crate) struct Changes {
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false, max_length = 200)]
    first_name: Option<String>,
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false, max_length = 200)]
    last_name: Option<String>,
    /// Where they work.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false, max_length = 200)]
    company: Option<String>,
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false, max_length = 40)]
    phone: Option<String>,
    /// The country they live in, as two capital letters, such as DE.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false)]
    country: Option<String>,
    /// The language they read, such as de or pt-BR.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false)]
    language: Option<String>,
    /// The time zone they live in, such as Europe/Berlin.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false)]
    time_zone: Option<String>,
    /// What to remember about them.
    #[serde(default, deserialize_with = "cleared_by_null")]
    #[schema(required = false, max_length = 5000)]
    note: Option<String>,
    /// The fields the project has of its own, by their key. Null clears one.
    #[schema(required = false)]
    own_fields: Option<BTreeMap<String, Option<String>>>,
    /// A new address. It needs a source, and the person keeps the old one as an earlier address.
    #[schema(required = false, max_length = 254)]
    address: Option<String>,
    /// Where this is from.
    #[schema(required = false)]
    source: Option<SourceInput>,
}

/// The same in the words of the contract.
#[derive(Debug)]
pub(super) struct Changed {
    pub(super) changes: Profile,
    pub(super) address: Option<WrittenAddress>,
    pub(super) source: Option<Source>,
}

impl Changes {
    pub(super) fn changed(self, now: OffsetDateTime) -> Result<Changed, Problem> {
        let own_fields = self.own_fields.unwrap_or_default().into_iter();
        let own_fields = own_fields.map(|(key, value)| (key, value.unwrap_or_default()));
        let source = self.source.map(|source| source.source(now));
        Ok(Changed {
            changes: Profile {
                first_name: self.first_name,
                last_name: self.last_name,
                company: self.company,
                phone: self.phone,
                country: self.country,
                locale: self.language,
                time_zone: self.time_zone,
                note: self.note,
                custom: own_fields.collect(),
            },
            address: self.address.map(WrittenAddress),
            source: source.transpose()?,
        })
    }
}
