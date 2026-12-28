// SPDX-License-Identifier: Apache-2.0
//! Under which ids and addresses a project knows somebody. Whoever is asked by one of them is found with all.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::id::ContactId;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use uuid::Uuid;

use super::super::with_address;
use super::{Bench, Desk, INES, TOM, ada, page};
use crate::{AllowsMail, AskKnownBy, Contact, KnownBy, MAX_PEOPLE, Profile, WhoIs, Whom};

const NEW: &str = "ines@boats.example.com";

fn address(text: &str) -> Address {
    Address::parse(text).expect("an address")
}

pub(super) fn by_address(text: &str) -> WhoIs {
    WhoIs::Address(address(text))
}

/// The same with the ids and the addresses in one order, because the contract names only the first address.
fn in_order(mut known: KnownBy) -> KnownBy {
    known.also.sort_unstable();
    known.addresses.sort_unstable();
    known
}

impl<B: Bench> Desk<'_, B> {
    async fn known_by(&self, project: ProjectId, who: &[WhoIs]) -> Vec<KnownBy> {
        let asked = AskKnownBy {
            project,
            who: who.to_vec(),
        };
        let known = self.people.known_by(&self.call, asked.clone()).await;
        let transaction = self.bench.begin(self.acme.id).await;
        let people = &self.people;
        let here = people.known_by_here(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        let known = known.expect("an answer");
        assert_eq!(here, Ok(known.clone()), "both questions say the same");
        known
    }

    /// Ines, who has another address now and took in Tom, and Ada, who has a login only.
    async fn known_people(&self) -> [Contact; 2] {
        let ines = self.person(with_address(self.boats, INES)).await;
        self.person(with_address(self.tools, INES)).await;
        self.give(self.boats, ines.id, NEW).await;
        let tom = self.person(with_address(self.boats, TOM)).await;
        let ines = self.merge(ines.id, tom.id).await.expect("one person");
        let mut wanted = with_address(self.boats, INES);
        wanted.whom = Whom::Elsewhere(ada());
        wanted.profile = Profile::default();
        wanted.source = page("github.com", AllowsMail::No);
        [ines, self.person(wanted).await]
    }
}

/// Every id and every address somebody has or had in a project leads to all of them, and a project hears nothing of what
/// another one knows.
pub async fn knowing_every_name(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let [ines, ada] = desk.known_people().await;
    assert_eq!(ines.also.len(), 2, "Tom, and the id of the new address");
    let expected = in_order(KnownBy {
        contact: Some(ines.id),
        also: ines.also.clone(),
        address: Some(address(NEW)),
        addresses: [INES, NEW, TOM].map(address).to_vec(),
        example: false,
    });
    let by_id = ines.also.iter().copied().chain([ines.id]);
    let mut every: Vec<WhoIs> = by_id.map(WhoIs::Contact).collect();
    every.extend([INES, NEW, TOM, "Tom.Berg@EXAMPLE.com"].map(by_address));
    for (who, known) in every.iter().zip(desk.known_by(desk.boats, &every).await) {
        assert_eq!(known.addresses.first(), known.address.as_ref(), "{who:?}");
        assert_eq!(in_order(known), expected, "{who:?}");
    }

    let by_login = desk.known_by(desk.boats, &[WhoIs::Contact(ada.id)]).await;
    let without_address = KnownBy {
        contact: Some(ada.id),
        ..KnownBy::default()
    };
    assert_eq!(by_login, [without_address]);

    let there = [by_address(INES), by_address(NEW)];
    let there = desk.known_by(desk.tools, &there).await;
    assert_eq!(there[0].contact, Some(ines.id));
    assert_eq!(there[0].addresses, [address(INES)], "what it knows itself");
    assert_eq!(there[1], KnownBy::nobody(&by_address(NEW)));
}

/// Each question has its answer in its place, also when it is about nobody.
pub async fn answering_in_order(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let [ines, ada] = desk.known_people().await;
    let stranger = WhoIs::Contact(ContactId(Uuid::nil()));
    let nobody = by_address("Nobody@Example.com");
    let asked = [
        stranger.clone(),
        WhoIs::Contact(ada.id),
        nobody.clone(),
        WhoIs::Contact(ines.id),
        by_address(INES),
    ];
    let known = desk.known_by(desk.boats, &asked).await;
    let contacts: Vec<Option<ContactId>> = known.iter().map(|one| one.contact).collect();
    let expected = [None, Some(ada.id), None, Some(ines.id), Some(ines.id)];
    assert_eq!(contacts, expected);
    assert_eq!(known[0], KnownBy::default());
    assert_eq!(known[2], KnownBy::nobody(&nobody));
    assert_eq!(known[2].addresses, [address("nobody@example.com")]);

    let crowd = AskKnownBy {
        project: desk.boats,
        who: vec![stranger; MAX_PEOPLE + 1],
    };
    let refused = desk.people.known_by(&desk.call, crowd.clone()).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
    let transaction = bench.begin(desk.acme.id).await;
    let people = &desk.people;
    let refused = people.known_by_here(&desk.call, &transaction, crowd).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
    bench.undo(transaction).await;

    desk.erase(ines.id, None).await;
    let gone = [WhoIs::Contact(ines.id), by_address(NEW)];
    let known = desk.known_by(desk.boats, &gone).await;
    assert_eq!(known, gone.map(|who| KnownBy::nobody(&who)), "erased");
}

/// A transaction knows whom it just made, and nobody does once it is undone.
pub async fn knowing_whom_it_just_made(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let transaction = bench.begin(desk.acme.id).await;
    let people = &desk.people;
    let wanted = with_address(desk.boats, INES);
    let made = people.find_or_create(&desk.call, &transaction, wanted);
    let made = made.await.expect("an answer").expect("a person").contact;
    let asked = AskKnownBy {
        project: desk.boats,
        who: vec![WhoIs::Contact(made.id), by_address(INES)],
    };
    let known: Answer<Vec<KnownBy>> = people
        .known_by_here(&desk.call, &transaction, asked.clone())
        .await;
    let expected = KnownBy {
        contact: Some(made.id),
        address: Some(address(INES)),
        addresses: vec![address(INES)],
        ..KnownBy::default()
    };
    assert_eq!(known, Ok(vec![expected.clone(), expected]));
    bench.undo(transaction).await;
    let nobody = asked.who.iter().map(KnownBy::nobody).collect::<Vec<_>>();
    assert_eq!(desk.known_by(desk.boats, &asked.who).await, nobody);
}
