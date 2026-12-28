// SPDX-License-Identifier: Apache-2.0
//! Somebody wants to join an audience. Every way in goes through here: a form of Pinler, and the server of a site.

use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::language::Language;
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::{
    AllowsMail, Basis, Contact, Contacts, FillRule, FindOrCreate, Profile, Source, SourceKind,
    Whom, WrittenAddress,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{AudienceId, MembershipId, SignupOutcome, SignupReceived};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::persons::{self, Person};
use crate::record::{self, Said, Traces, words};
use crate::status::{SignUp, Word, signed_up};
use crate::tables::kinds::{ConsentKind, Method, OptIn, StoredOutcome, StoredState};
use crate::tables::{audience, membership};
use crate::work::{Halt, Work, kept};
use crate::{facts, members};

/// The longest name `people` keeps. A longer text is no name.
const NAME_LENGTH: usize = 200;
const PLACE_LENGTH: usize = 500;

/// How somebody agreed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Yes {
    pub(crate) method: Method,
    /// The text they saw.
    pub(crate) text: Option<Uuid>,
    /// Whether the tick beside it was there when the page came.
    pub(crate) set_at_start: Option<bool>,
}

impl Yes {
    /// Whether they did something themselves beside a text that says what they agree to.
    fn is_plain(self) -> bool {
        self.text.is_some() && self.set_at_start != Some(true)
    }
}

/// What somebody wants, and what is known about them.
#[derive(Clone)]
pub(crate) struct Wanted<'a> {
    pub(crate) address: WrittenAddress,
    pub(crate) first_name: Option<String>,
    pub(crate) last_name: Option<String>,
    pub(crate) language: Language,
    pub(crate) yes: Yes,
    /// The record they said it at, such as a form, and its version.
    pub(crate) record: Option<(&'a RecordRef, u32)>,
    pub(crate) traces: Traces,
    pub(crate) at: OffsetDateTime,
    pub(crate) actor: &'a Actor,
}

/// Takes a sign-up and answers what came of it. Nothing when what stands there as their address is none, or is one nobody
/// keeps.
pub(crate) async fn sign_up(
    work: &Work<'_>,
    audience: &audience::Model,
    wanted: Wanted<'_>,
) -> Result<Option<StoredOutcome>, Halt> {
    let at = kept(wanted.at).min(work.now());
    let wanted = Wanted { at, ..wanted };
    let project = ProjectId(audience.project_id);
    let Some(contact) = person(work, audience, &wanted).await? else {
        return Ok(None);
    };
    let listed = persons::word(work, project, audience.id, contact.id).await?;
    let (step, member) = enter(work, audience, &wanted, &contact, listed).await?;
    let said = Said {
        kind: ConsentKind::Signup,
        contact: contact.id,
        member: member.as_ref(),
        method: wanted.yes.method,
        at,
        actor: wanted.actor,
    };
    let mut row = record::row(work, audience, &said)?;
    row.outcome = Set(Some(step.outcome));
    row.text_id = Set(wanted.yes.text);
    row.set_at_start = Set(wanted.yes.set_at_start);
    if let Some((form, version)) = wanted.record {
        row.record_kind = Set(Some(format!("{}:{}", form.module, form.kind)));
        row.record_id = Set(Some(form.id));
        row.record_version = Set(i32::try_from(version).ok());
    }
    let traces = Traces {
        submitted: differing(&wanted, &contact.profile),
        ..wanted.traces.clone()
    };
    record::note(work, row, contact.id, &traces).await?;
    if let Some(member) = member.as_ref().filter(|_| step.moves_to.is_some()) {
        facts::put(work, contact.id, audience, member).await?;
    }
    let received = SignupReceived {
        contact_id: contact.id,
        project_id: project,
        audience_id: AudienceId(audience.id),
        membership_id: member.map(|member| MembershipId(member.id)),
        outcome: SignupOutcome::from(step.outcome),
    };
    work.emit(&received).await?;
    Ok(Some(step.outcome))
}

/// The person with this address in the project of the audience, made when it does not know them. Nothing they wrote about
/// themselves takes the place of what is known, and nothing they wrote keeps them out.
async fn person(
    work: &Work<'_>,
    audience: &audience::Model,
    wanted: &Wanted<'_>,
) -> Result<Option<Contact>, Halt> {
    let name = |text: &Option<String>| {
        let text = text.as_deref()?.trim();
        let is_name = (1..=NAME_LENGTH).contains(&text.chars().count());
        is_name.then(|| text.to_owned())
    };
    let whole = Profile {
        first_name: name(&wanted.first_name),
        last_name: name(&wanted.last_name),
        locale: Some(wanted.language.as_str().to_owned()),
        ..Profile::default()
    };
    let people = work.service::<dyn Contacts>().await?;
    for profile in [whole, Profile::default()] {
        let asked = FindOrCreate {
            project: ProjectId(audience.project_id),
            whom: Whom::Address(wanted.address.clone()),
            profile,
            source: source(audience, wanted),
            fill: FillRule::EmptyOnly,
            actor: wanted.actor.clone(),
        };
        let found = people.find_or_create(work.call, work.txn, asked).await?;
        if let Ok(found) = found {
            return Ok(Some(found.contact));
        }
    }
    Ok(None)
}

/// Where they come from. Anybody can type an address, so it is no ground to write to them before they confirm.
fn source(audience: &audience::Model, wanted: &Wanted<'_>) -> Source {
    let page = wanted.traces.visit.page.as_deref();
    let page = page.and_then(|page| page.split(['?', '#']).next());
    let page = page.filter(|page| !page.contains('@'));
    let place = page.and_then(|page| words(page, PLACE_LENGTH));
    Source {
        kind: SourceKind::SignedUp,
        place: place.unwrap_or_else(|| audience.name.clone()),
        host: None,
        at: wanted.at,
        basis: Basis::None,
        allows_mail: AllowsMail::Unknown,
    }
}

/// What they wrote about themselves and the project knows otherwise. Nobody rewrites a person through a form, and nothing
/// they wrote is lost.
fn differing(wanted: &Wanted<'_>, known: &Profile) -> BTreeMap<String, String> {
    let written = [
        ("first_name", &wanted.first_name, &known.first_name),
        ("last_name", &wanted.last_name, &known.last_name),
    ];
    let differs = written.into_iter().filter_map(|(name, text, known)| {
        let text = words(text.as_deref()?, NAME_LENGTH)?;
        (known.as_ref() != Some(&text)).then(|| (name.to_owned(), text))
    });
    differs.collect()
}

/// Puts them where the sign-up leads, and answers their membership when they have one.
async fn enter(
    work: &Work<'_>,
    audience: &audience::Model,
    wanted: &Wanted<'_>,
    contact: &Contact,
    listed: Word,
) -> Result<(SignUp, Option<membership::Model>), Halt> {
    let at_once = audience.opt_in == OptIn::Single && wanted.yes.is_plain();
    let person = Person::from(contact);
    // Somebody else may add the same person between the question and the row. Then the second round finds them.
    for _ in 0..2 {
        let rows = members::hold(work, audience.id, &person).await?;
        let here = members::counting(rows.iter());
        let step = here.map_or_else(
            || signed_up(None, listed, at_once),
            |row| step_from(row, listed, at_once, wanted.at),
        );
        if let Some(row) = here {
            let row = filled(row, contact, wanted, step);
            return Ok((step, Some(members::write(work, row).await?)));
        }
        let Some(state) = step.moves_to else {
            return Ok((step, None));
        };
        let row = joins(work, audience, wanted, contact, state);
        if members::add(work, row.clone()).await? {
            return Ok((step, Some(row)));
        }
    }
    Err(Halt::overtaken())
}

/// A sign-up from before they left can arrive after it. Then the newer word counts.
fn step_from(row: &membership::Model, listed: Word, at_once: bool, at: OffsetDateTime) -> SignUp {
    if row.state == StoredState::Unsubscribed && at < row.since {
        return SignUp::stays(StoredOutcome::PreviouslyUnsubscribed);
    }
    signed_up(Some(row.state), listed, at_once)
}

/// Their membership after another sign-up. Whoever comes back chooses their language anew. Everything else is only filled
/// where it is empty.
fn filled(
    row: &membership::Model,
    contact: &Contact,
    wanted: &Wanted<'_>,
    step: SignUp,
) -> membership::Model {
    let mut row = row.clone();
    (row.list_address, row.list_name) = as_listed(contact);
    if step.moves_to.is_some() || row.language.is_none() {
        row.language = Some(wanted.language.as_str().to_owned());
    }
    if let Some(state) = step.moves_to {
        members::moves(&mut row, state, wanted.at);
    }
    row
}

/// The membership of somebody who was not there yet.
fn joins(
    work: &Work<'_>,
    audience: &audience::Model,
    wanted: &Wanted<'_>,
    contact: &Contact,
    state: StoredState,
) -> membership::Model {
    let (list_address, list_name) = as_listed(contact);
    let first = (state == StoredState::Subscribed).then_some(wanted.at);
    let page = wanted.traces.visit.page.as_deref();
    membership::Model {
        workspace_id: work.workspace(),
        id: work.cx.ids().next(),
        project_id: audience.project_id,
        audience_id: audience.id,
        contact_id: contact.id.uuid(),
        list_address,
        list_name,
        test: contact.example,
        state,
        state_before: None,
        since: wanted.at,
        language: Some(wanted.language.as_str().to_owned()),
        tags: Vec::new(),
        intent: None,
        edition: None,
        source_site: page.and_then(record::site_of),
        source_form: wanted.record.map(|(form, _)| form.to_string()),
        first_subscribed_at: first,
        confirmed_at: None,
        unsubscribed_at: None,
        unsubscribe_reason: None,
        welcome_at: None,
        external_ref: None,
        created_at: work.now(),
        changed_at: work.now(),
    }
}

/// The address and the name of somebody as a list shows them.
fn as_listed(contact: &Contact) -> (Option<String>, Option<String>) {
    let address = contact.address.as_ref();
    let address = address.map(|address| address.as_str().to_owned());
    (address, contact.profile.name())
}

/// How another part of Pinler names a sign-up: 1 to 200 characters.
pub(crate) fn check_name(name: &str, most: usize) -> Result<(), CallError> {
    if (1..=most).contains(&name.chars().count()) {
        return Ok(());
    }
    let log = format!("a sign-up needs a key of 1 to {most} characters");
    Err(CallError::permanent("bad_key", log))
}
