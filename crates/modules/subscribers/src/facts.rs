// SPDX-License-Identifier: Apache-2.0
//! What this module tells `people` about somebody: where they stand in each audience, and since when they are in it. So a
//! rule can ask for it, and nobody has to read the tables of this module.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{
    AllowsMail, Basis, ContactId, FactValue, Facts, FieldChoice, FieldKind, InText, NewFact,
    PersonField, PutFacts, Source, SourceKind,
};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveEnum as _;

use crate::ID;
use crate::tables::kinds::StoredState;
use crate::tables::{audience, membership};
use crate::work::{Halt, Work};

/// Where somebody stands in an audience.
const STATUS: DeclName = DeclName::from_static("subscribers.status");
/// The day they were subscribed for the first time.
const JOINED: DeclName = DeclName::from_static("subscribers.joined");

/// Every state with the words a person reads.
const STATES: [(StoredState, &str); 7] = [
    (StoredState::Pending, "not confirmed yet"),
    (StoredState::Subscribed, "subscribed"),
    (StoredState::Unsubscribed, "unsubscribed"),
    (StoredState::Bounced, "address takes no mail"),
    (StoredState::Complained, "marked a mail as spam"),
    (StoredState::Archived, "archived"),
    (StoredState::Ineligible, "no usable consent"),
];

pub(crate) fn declared() -> [PersonField; 2] {
    let choices = STATES.map(|(state, label)| FieldChoice {
        value: state.to_value(),
        label: label.to_owned(),
    });
    let status = PersonField {
        name: STATUS,
        label: "status".to_owned(),
        phrase: Some("with the status {value} in {about}".to_owned()),
        kind: FieldKind::Choice(choices.to_vec()),
        has_about: true,
        in_text: InText::Never,
    };
    let joined = PersonField {
        name: JOINED,
        label: "joining day".to_owned(),
        phrase: None,
        kind: FieldKind::Day,
        has_about: true,
        in_text: InText::Ask,
    };
    [status, joined]
}

/// Writes where somebody stands now, in the transaction that moved them. Whoever `people` does not know any more has no
/// facts, and nobody stays in an audience because of that.
pub(crate) async fn put(
    work: &Work<'_>,
    contact: ContactId,
    audience: &audience::Model,
    member: &membership::Model,
) -> Result<(), Halt> {
    let source = Source {
        kind: SourceKind::SignedUp,
        place: audience.name.clone(),
        host: None,
        at: member.since,
        basis: Basis::None,
        allows_mail: AllowsMail::Unknown,
    };
    let fact = |name: DeclName, value: FactValue| NewFact {
        name,
        value,
        about: Some(audience.id),
        source: source.clone(),
        observed_at: member.since,
        ends_at: None,
    };
    let status = FactValue::Choice(member.state.to_value());
    let mut facts = vec![fact(STATUS, status)];
    if let Some(first) = member.first_subscribed_at {
        facts.push(fact(JOINED, FactValue::Day(first.date())));
    }
    let facts = PutFacts {
        project: ProjectId(audience.project_id),
        contact,
        facts,
        actor: Actor::Module(ID),
    };
    let people = work.service::<dyn Facts>().await?;
    let _put_or_refused = people.put(work.call, work.txn, facts).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::declaration::Declaration as _;
    use ever_pinler_subscribers_api::MembershipState;
    use sea_orm::Iterable as _;

    use super::*;

    #[test]
    fn every_state_has_its_word_for_a_rule() {
        for state in StoredState::iter() {
            let told = serde_json::to_value(MembershipState::from(state)).expect("JSON");
            assert_eq!(told, state.to_value(), "a rule and an event use one word");
            assert!(STATES.iter().any(|(one, _)| *one == state), "{state:?}");
        }
        for field in declared() {
            assert_eq!(field.problems(), Vec::<String>::new());
        }
    }
}
