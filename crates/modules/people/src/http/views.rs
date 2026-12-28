// SPDX-License-Identifier: Apache-2.0
//! What the operations answer about people.

use std::collections::BTreeMap;

use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::career::{PositionsView, RelationsView};
use crate::people::Whole;
use crate::people::list::Numbers;
use crate::tables::kinds::{AddressState, AllowsMail, Basis, SourceKind};
use crate::tables::{company, person, source, tag};

/// A list of the tables as the API document shows it, with the way there.
macro_rules! shown {
    ($(#[$meta:meta])* $name:ident of $of:ident as $shown:ident { $($(#[$about:meta])* $value:ident,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
        #[serde(rename_all = "kebab-case")]
        #[schema(as = $shown)]
        pub(crate) enum $name {
            $($(#[$about])* $value,)+
        }

        impl From<$of> for $name {
            fn from(value: $of) -> Self {
                match value {
                    $($of::$value => Self::$value,)+
                }
            }
        }
    };
}

shown! {
    /// The best ground any source of a person gives for writing to them.
    BasisView of Basis as PersonBasis {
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
}

shown! {
    /// How somebody got here.
    SourceKindView of SourceKind as PersonSourceKind {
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
        /// Another system holds them.
        Synced,
    }
}

shown! {
    /// Whether the place lets people write to its addresses.
    AllowsMailView of AllowsMail as PersonSourceAllowsMail {
        /// It does.
        Yes,
        /// Its rules forbid it.
        No,
        /// Nobody read its rules.
        Unknown,
    }
}

shown! {
    /// What a look at the mail server of an address found.
    AddressStateView of AddressState as PersonAddressState {
        /// Nobody looked.
        NotChecked,
        /// Its domain takes mail.
        Checked,
        /// Its domain has no mail server.
        NoMailServer,
        /// It is from a service for addresses nobody keeps.
        ThrowAway,
    }
}

/// A login somebody has at another place.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonLogin)]
pub(crate) struct LoginView {
    host: String,
    /// The name they have there.
    name: String,
    link: String,
}

impl LoginView {
    pub(super) fn of(row: &person::Model) -> Option<Self> {
        Some(Self {
            host: row.host.clone()?,
            name: row.login.clone()?,
            link: row.link.clone()?,
        })
    }
}

/// A tag a person or a company has.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = GivenTag)]
pub(crate) struct TagView {
    id: Uuid,
    name: String,
}

impl From<&tag::Model> for TagView {
    fn from(tag: &tag::Model) -> Self {
        Self {
            id: tag.id,
            name: tag.name.clone(),
        }
    }
}

/// A company of the project, by what it is called.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = NamedCompany)]
pub(crate) struct NamedCompanyView {
    id: Uuid,
    #[schema(required = true)]
    name: Option<String>,
    #[schema(required = true)]
    site: Option<String>,
}

impl From<&company::Model> for NamedCompanyView {
    fn from(company: &company::Model) -> Self {
        Self {
            id: company.id,
            name: company.name.clone(),
            site: company.site.clone(),
        }
    }
}

/// A person as this project knows them. Nothing here says whether another project does.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = KnownPerson)]
pub(crate) struct PersonView {
    id: Uuid,
    /// Null when no address is known.
    #[schema(required = true)]
    address: Option<String>,
    address_state: AddressStateView,
    /// First and last name as one.
    #[schema(required = true)]
    name: Option<String>,
    #[schema(required = true)]
    first_name: Option<String>,
    #[schema(required = true)]
    last_name: Option<String>,
    /// Where they work, as somebody wrote it.
    #[schema(required = true)]
    company: Option<String>,
    /// The company of the project that is, once it is known.
    #[schema(required = true)]
    workplace: Option<NamedCompanyView>,
    #[schema(required = true)]
    phone: Option<String>,
    /// As two capital letters.
    #[schema(required = true)]
    country: Option<String>,
    /// The language they read.
    #[schema(required = true)]
    language: Option<String>,
    #[schema(required = true)]
    time_zone: Option<String>,
    /// The fields the project has of its own, as far as this person has a value in them.
    own_fields: BTreeMap<String, String>,
    /// The logins they have elsewhere.
    logins: Vec<LoginView>,
    /// In the order of the alphabet.
    tags: Vec<TagView>,
    basis: BasisView,
    /// How they got here first.
    source_kind: SourceKindView,
    /// When they last wrote, as far as Pinler knows.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    last_heard_at: Option<OffsetDateTime>,
    /// When something was last sent to them.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    last_written_at: Option<OffsetDateTime>,
    /// Since when this project knows them.
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    added_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    changed_at: OffsetDateTime,
    /// Whether they are made up, to show how people look. No number counts them.
    example: bool,
}

impl From<&Whole> for PersonView {
    fn from(whole: &Whole) -> Self {
        let person = &whole.person;
        let rows = std::iter::once(person).chain(&whole.also);
        Self {
            id: person.contact_id,
            address: person.address.clone(),
            address_state: person.address_state.into(),
            name: person.name.clone(),
            first_name: person.first_name.clone(),
            last_name: person.last_name.clone(),
            company: person.company.clone(),
            workplace: whole.workplace.as_ref().map(NamedCompanyView::from),
            phone: person.phone.clone(),
            country: person.country.clone(),
            language: person.language.clone(),
            time_zone: person.time_zone.clone(),
            own_fields: whole.profile().custom,
            logins: rows.filter_map(LoginView::of).collect(),
            tags: whole.tags.iter().map(TagView::from).collect(),
            basis: person.basis.into(),
            source_kind: person.source_kind.into(),
            last_heard_at: person.last_heard_at,
            last_written_at: person.last_written_at,
            added_at: whole.known_since(),
            changed_at: person.updated_at,
            example: person.example,
        }
    }
}

/// Where somebody comes from. A source that was wrong is struck and stays readable.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonSource)]
pub(crate) struct SourceView {
    id: Uuid,
    kind: SourceKindView,
    basis: BasisView,
    /// Where exactly: the name of a file, a form, a page. Null when nobody said.
    #[schema(required = true)]
    place: Option<String>,
    /// The same as an address to open.
    #[schema(required = true)]
    link: Option<String>,
    /// The site it was read at.
    #[schema(required = true)]
    site: Option<String>,
    allows_mail: AllowsMailView,
    /// Whether the address this person has is from there.
    gave_address: bool,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    at: OffsetDateTime,
    /// When the person was told that their address is here.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    told_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    struck_at: Option<OffsetDateTime>,
    /// What was wrong with it.
    #[schema(required = true)]
    struck_why: Option<String>,
}

impl From<source::Model> for SourceView {
    fn from(row: source::Model) -> Self {
        Self {
            id: row.id,
            kind: row.kind.into(),
            basis: row.basis.into(),
            place: Some(row.place).filter(|place| !place.is_empty()),
            link: row.link,
            site: row.host,
            allows_mail: row.allows_mail.into(),
            gave_address: row.gave_address,
            at: row.read_at,
            told_at: row.told_at,
            struck_at: row.struck_at,
            struck_why: row.struck_why,
        }
    }
}

/// Everything this project knows about a person beside their notes.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PersonDetail)]
pub(crate) struct DetailView {
    person: PersonView,
    /// What came along with them from a form or a file.
    #[schema(required = true)]
    note: Option<String>,
    /// The addresses they had before. "Do not write" at one of them counts for the person.
    earlier_addresses: Vec<String>,
    /// The oldest first, and the struck ones at the end.
    sources: Vec<SourceView>,
    positions: PositionsView,
    relations: RelationsView,
    /// The day until which they have to be told where their address is from. Null when they gave it themselves or know it.
    #[schema(format = Date, required = true)]
    tell_by: Option<String>,
}

impl DetailView {
    pub(super) fn of(
        whole: &Whole,
        struck: Vec<source::Model>,
        positions: PositionsView,
        relations: RelationsView,
    ) -> Self {
        let person = &whole.person;
        let first = std::iter::once(person).chain(&whole.also);
        let first = first.filter_map(|row| row.first_address.clone());
        let mut earlier: Vec<String> = Vec::new();
        for address in first {
            if person.address.as_ref() != Some(&address) && !earlier.contains(&address) {
                earlier.push(address);
            }
        }
        let sources = whole.places().into_iter().chain(struck);
        Self {
            person: PersonView::from(whole),
            note: person.note.clone(),
            earlier_addresses: earlier,
            sources: sources.map(SourceView::from).collect(),
            positions,
            relations,
            tell_by: person.told_by.map(|day| day.to_string()),
        }
    }
}

/// How many people a project knows. Made-up people are in neither number.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeopleNumbers)]
pub(crate) struct NumbersView {
    people: u64,
    /// How many of them have an address.
    with_address: u64,
}

impl From<Numbers> for NumbersView {
    fn from(numbers: Numbers) -> Self {
        Self {
            people: numbers.people,
            with_address: numbers.with_address,
        }
    }
}

/// A page of the people of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PeoplePage)]
pub(crate) struct PageView {
    pub(super) people: Vec<PersonView>,
    /// Give this as `after` for the next page. Null on the last one.
    #[schema(required = true)]
    pub(super) next: Option<String>,
    /// How many people the whole list has. Counted with the first page, and null on the others.
    #[schema(required = true)]
    pub(super) numbers: Option<NumbersView>,
}
