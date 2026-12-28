// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `people`, and never read from its tables.
//!
//! A workspace has one row per address. What a project knows about that person stays with the project: the answer for an
//! address is the same whether another project knows it or not. A person is not a subscriber, and nothing here can make
//! one.
//!
//! On screens this is a person. In code it is a contact, because
//! [`PersonId`](ever_pinler_core::id::PersonId) already names somebody who signs in.
//!
//! An address read at a host of source code is never kept, see [`address_rules`]. With the feature `testing` there is a
//! fake in memory and the suite that the fake and the module both pass.

mod across;
pub mod address_rules;
mod audience;
mod check;
mod companies;
mod company;
mod contact;
mod contacts;
mod erased;
mod event;
mod facts;
mod field;
mod known_by;
mod outreach;
mod own_fields;
mod places;
mod profile;
mod refusals;
mod rule;
mod source;
#[cfg(feature = "testing")]
pub mod testing;
mod timeline;
mod whom;

pub use across::{
    ASKED_BY_LENGTH, ContactsAcross, ERASE_SCOPE, EraseContact, KnownIn, ListAcross, MayErase,
    PersonAcross, SeesAll,
};
pub use audience::{
    Audience, CheckRule, CountGroup, ExplainRule, Explained, ExplainedCondition, Group, GroupCount,
    GroupToRead, KeepSnapshot, LONGEST_KEPT, MAX_GROUP_PAGE, MAX_IN_SNAPSHOT, NarrowSnapshot,
    PageOfGroup, RuleInWords, SNAPSHOT_KEY_LENGTH, SNAPSHOT_STAYS, SegmentId, Snapshot, SnapshotId,
    TakeSnapshot, WhoFits,
};
pub use check::{SITE_NEEDED, SOURCE_NEEDED};
pub use companies::{
    Companies, Company, CompanyId, FindOrCreateCompany, FoundCompany, GivenCompany,
    PutCompanyFacts, ReadCompanies, ReadCompany, SHARED_SITE,
};
pub use company::{CompanyDomain, NoDomain};
pub use contact::{Contact, FoundPerson, MAX_ALSO, ReadContact, ToSend};
pub use contacts::{
    AskContacts, ChangeTags, Contacts, FillRule, FindContact, FindOrCreate, GivenChanges,
    GivenPerson, GivenTags, LookFor, MAX_IDS, MAX_PEOPLE, MAX_TAGS, MergeContacts, OneContact,
    ReadContacts, TAG_LENGTH, TagsChanged, UpdateContact, is_same_tag,
};
pub use erased::{
    About, Erased, GoneCompany, MAX_STILL_NAMED, NotedAbout, StillIntroduced, StillNamed,
    StillNoted, StillTold, ToldBy,
};
pub use event::{
    ContactCreated, ContactErased, ContactMerged, ContactPart, ContactParted, ContactUpdated,
    SegmentEntered, SegmentLeft, TagAdded, TagId,
};
pub use ever_pinler_core::id::ContactId;
pub use facts::{
    FACTS_OF_ONE, Fact, FactId, Facts, FactsOfOne, MAX_FACTS, MAX_NAMES, NewFact, PutFacts,
    ReadFacts,
};
pub use field::{
    FACT_LENGTH, FactValue, FieldChoice, FieldKind, InText, LABEL_LENGTH, MOST_SCORE, NOT_ABOUT,
    PersonField,
};
pub use known_by::{AskKnownBy, KnownBy, WhoIs};
pub use outreach::OutreachProof;
pub use own_fields::{
    AskOwnFields, MAX_OWN_IDS, MAX_OWN_PAGE, MAX_OWN_QUESTIONS, OwnAnswers, OwnField, OwnFields,
    OwnPeople, OwnQuestion, OwnTest,
};
pub use profile::{MAX_CUSTOM, Profile};
pub use refusals::{
    address_erased, address_not_kept, address_taken, check_company, check_company_facts,
    check_details, check_facts, check_rule, company_not_found, field_not_answered,
    field_not_available, field_not_countable, no_source, only_an_owner_sees, person_not_found,
    same_person, segment_not_found, snapshot_not_found, source_forbids, too_many_company_facts,
    too_many_facts, too_many_fields, too_many_ids, too_many_people, too_many_tags,
};
pub use rule::{
    Condition, MAX_CONDITIONS, MAX_LEVELS, MAX_VALUES, MOST_DAYS, PlacedCondition, RULE_KILOBYTES,
    Rule, RuleTest, VALUE_LENGTH,
};
pub use source::{AllowsMail, Basis, KnownSource, Source, SourceKind};
pub use timeline::{LINE_LENGTH, MAX_ENTRY_VALUES, TimelineDecl, TimelineEntry, TimelineValue};
pub use whom::{ADDRESS_LENGTH, Elsewhere, Known, NoAddress, Whom, WrittenAddress};
