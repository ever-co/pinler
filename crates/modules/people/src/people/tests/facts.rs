// SPDX-License-Identifier: Apache-2.0
//! The details of somebody are facts, and the row of the person holds a copy. Both are always the same, whoever writes.

use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{FactValue, FillRule, NewFact, PutFacts};
use sea_orm::sea_query::Query;

use super::*;
use crate::people::fields::{fact_name, text_of};
use crate::tables::fact;
use crate::tables::kinds::FactState;
use crate::tables::tests::a_fact as a_row;

/// Numbers that look like chance and are the same in every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let most = u64::try_from(most).expect("a small number");
        usize::try_from(self.0 % most).expect("a small number")
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    /// A detail that is left out, cleared or written.
    fn detail(&mut self, values: &[&str]) -> Option<String> {
        match self.below(3) {
            0 => None,
            _ => Some(self.one(values).to_owned()),
        }
    }

    fn profile(&mut self) -> Profile {
        let mut profile = Profile {
            first_name: self.detail(&["", "Ada", "Ines", "Mia"]),
            last_name: self.detail(&["", "Berg", "Marti"]),
            company: self.detail(&["", "Boats", "Tools"]),
            phone: self.detail(&["", "123", "456"]),
            country: self.detail(&["", "DE", "PT"]),
            locale: self.detail(&["", "de", "pt-BR"]),
            time_zone: self.detail(&["", "UTC", "Europe/Berlin"]),
            note: self.detail(&["", "Asked for a plan"]),
            ..Profile::default()
        };
        for key in ["plan", "contract_end"] {
            if let Some(value) = self.detail(&["", "Team", "Solo"]) {
                profile.custom.insert(key.to_owned(), value);
            }
        }
        profile
    }
}

const ADDRESSES: [&str; 4] = [
    "ada@example.com",
    "ines@example.com",
    "mia@example.com",
    "tom@example.com",
];

impl ModuleBench {
    async fn write(&self, update: UpdateContact) -> Result<Contact, Problem> {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let updated = self.people().update(&call_in(&acme), &txn, update).await;
        self.keep(txn).await;
        updated.expect("an answer")
    }

    pub(super) async fn note_facts(&self, put: PutFacts) -> Result<Vec<FactId>, Problem> {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let written = self.facts().put(&call_in(&acme), &txn, put).await;
        self.keep(txn).await;
        written.expect("an answer")
    }

    /// Everybody whose copies are not what their facts say, and how many people there are.
    async fn differences(&self) -> (Vec<(Profile, Profile)>, usize) {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let people = person::Entity::find()
            .filter(person::Column::MergedInto.is_null())
            .all(txn.conn());
        let people = people.await.expect("people");
        let facts = fact::Entity::find()
            .filter(fact::Column::State.eq(FactState::Current))
            .all(txn.conn());
        let facts = facts.await.expect("facts");
        let pairs = people.iter().map(|person| {
            let mut known = Profile::default();
            for fact in facts
                .iter()
                .filter(|one| one.subject_id == person.contact_id)
            {
                let name = DeclName::parse(fact.name.as_str()).expect("a name");
                details::copy(&mut known, &name, fact.value().as_ref());
            }
            let mut copies = details::of(person);
            copies.note = None;
            (copies, known)
        });
        let different = pairs.filter(|(copies, known)| copies != known).collect();
        self.undo(txn).await;
        (different, people.len())
    }
}

fn a_fact(name: DeclName, value: &str, hours_ago: i64) -> NewFact {
    NewFact {
        name,
        value: FactValue::Text(value.to_owned()),
        about: None,
        source: typed(),
        observed_at: TEST_NOW - Duration::hours(hours_ago),
        ends_at: None,
    }
}

#[tokio::test]
async fn after_a_thousand_writes_no_copy_differs_from_its_fact() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut merges = 0;
    for step in 0..1_000 {
        let wanted = FindOrCreate {
            profile: dice.profile(),
            fill: match dice.below(2) {
                0 => FillRule::EmptyOnly,
                _ => FillRule::Overwrite,
            },
            ..with_address(boats, dice.one(&ADDRESSES))
        };
        let actor = wanted.actor.clone();
        let contact = bench.person(wanted).await.expect("a person").contact.id;
        match dice.below(4) {
            0 => {
                let update = UpdateContact {
                    project: boats,
                    contact,
                    changes: dice.profile(),
                    address: None,
                    source: None,
                    actor,
                };
                bench.write(update).await.expect("a person");
            }
            1 | 2 => {
                let names = ["people.first-name", "people.company", "people.phone"];
                let name = DeclName::from_static(names[dice.below(names.len())]);
                let hours_ago = i64::try_from(dice.below(50)).expect("a small number");
                let facts = vec![a_fact(name, dice.one(&["123", "Boats", "Ada"]), hours_ago)];
                let put = PutFacts {
                    project: boats,
                    contact,
                    facts,
                    actor,
                };
                bench.note_facts(put).await.expect("a fact");
            }
            _ if step % 97 == 0 => {
                let other = bench.person(with_address(boats, ADDRESSES[merges % 4]));
                let other = other.await.expect("a person").contact.id;
                if other != contact {
                    let [acme, _] = two_workspaces();
                    let txn = bench.begin(acme.id).await;
                    let merge = MergeContacts {
                        project: boats,
                        stays: contact,
                        goes: other,
                        actor,
                    };
                    let one = bench.people().merge(&call_in(&acme), &txn, merge).await;
                    one.expect("an answer").expect("one person");
                    bench.keep(txn).await;
                    merges += 1;
                }
            }
            _ => {}
        }
        // The clock of the test stands still. Whoever writes later has to be later.
        bench.host.clock().advance(Duration::SECOND);
        if step % 100 == 99 {
            let (different, people) = bench.differences().await;
            assert_eq!(different, [], "after {step} writes");
            assert!(people > 0);
        }
    }
}

#[tokio::test]
async fn a_detail_seen_earlier_takes_no_place_and_the_ten_before_it_stay() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = bench.person(with_address(boats, ADDRESSES[0])).await;
    let ada = ada.expect("a person").contact.id;
    let company = DeclName::from_static("people.company");
    let put = |value: &str, hours_ago: i64| PutFacts {
        project: boats,
        contact: ada,
        facts: vec![a_fact(company.clone(), value, hours_ago)],
        actor: Actor::LocalOwner,
    };
    let stands = bench.note_facts(put("Boats", 20)).await;
    let late = bench.note_facts(put("Tools", 21)).await;
    assert_eq!(stands, late, "it was seen before");
    for turn in 0..12 {
        let written = bench.note_facts(put(&format!("Boats {turn}"), 19 - turn));
        written.await.expect("a fact");
    }
    let known = bench.known(boats, ADDRESSES[0]).await.expect("Ada");
    assert_eq!(known.profile.company.as_deref(), Some("Boats 11"));

    let [acme, _] = two_workspaces();
    let cx = bench.host.context(&PeopleModule);
    let txn = bench.begin(acme.id).await;
    let people = People {
        cx: &cx,
        txn: &txn,
        project: boats,
    };
    let everything = people.everything_about(ada).await.expect("Ada");
    let earlier = everything.earlier.iter().filter_map(fact::Model::value);
    let earlier: Vec<String> = earlier.map(|value| text_of(&value)).collect();
    let expected: Vec<String> = (1..11).rev().map(|turn| format!("Boats {turn}")).collect();
    assert_eq!(earlier, expected);
}

/// A part cannot write around the rules of a detail, and somebody has one of each.
#[tokio::test]
async fn a_detail_follows_its_rules_also_as_a_fact() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = bench.person(with_address(boats, ADDRESSES[0])).await;
    let ada = ada.expect("a person").contact.id;
    let country = |value: &str| a_fact(DeclName::from_static("people.country"), value, 1);
    let mut ends = country("DE");
    ends.ends_at = Some(TEST_NOW);
    let put = |facts: Vec<NewFact>| PutFacts {
        project: boats,
        contact: ada,
        facts,
        actor: Actor::LocalOwner,
    };
    let refused = bench.note_facts(put(vec![country("Germany"), ends, country(" ")]));
    let refused = refused.await.expect_err("three that are wrong");
    let paths: Vec<&str> = refused.errors.iter().map(|one| one.path.as_str()).collect();
    let expected = ["facts.0.value", "facts.1.ends_at", "facts.2.value"];
    assert_eq!(paths, expected);
    let known = bench.known(boats, ADDRESSES[0]).await.expect("Ada");
    assert_eq!(known.profile.country, None, "none was written");

    // A field the project does not have is none of the people.
    let own = a_fact(fact_name("plan").expect("a name"), "Team", 1);
    let refused = bench.note_facts(put(vec![own.clone()])).await;
    let refused = refused.expect_err("no such field");
    assert_eq!(refused.errors[0].path, "facts.0.name");
    let mut with_plan = with_address(boats, ADDRESSES[1]);
    with_plan
        .profile
        .custom
        .insert("plan".to_owned(), "Solo".to_owned());
    bench.person(with_plan).await.expect("a person");
    bench.note_facts(put(vec![own])).await.expect("a fact");
    let known = bench.known(boats, ADDRESSES[0]).await.expect("Ada");
    assert_eq!(known.profile.custom["plan"], "Team");
}

/// Somebody takes a value away because the person asked for it. The same sighting sent once more does not bring it back.
#[tokio::test]
async fn what_was_cleared_comes_back_only_with_a_later_sighting() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = bench.person(with_address(boats, ADDRESSES[0])).await;
    let ada = ada.expect("a person").contact.id;
    let phone = DeclName::from_static("people.phone");
    let put = |value: &str, hours_ago: i64| PutFacts {
        project: boats,
        contact: ada,
        facts: vec![a_fact(phone.clone(), value, hours_ago)],
        actor: Actor::LocalOwner,
    };
    let stands = bench.note_facts(put("123", 1)).await;
    let cleared = bench.without_phone(boats, ada).await;
    assert_eq!(cleared.profile.phone, None);
    let events = bench.events().len();
    let again = bench.note_facts(put("123", 1)).await;
    assert_eq!(again, stands, "the value it had");
    let other = bench.note_facts(put("456", 2)).await;
    assert_eq!(other, stands);
    let known = bench.known(boats, ADDRESSES[0]).await.expect("Ada");
    assert_eq!(known, cleared);
    assert_eq!(bench.events().len(), events, "nobody is told");

    bench.host.clock().advance(Duration::HOUR);
    let later = bench.note_facts(put("456", -1)).await;
    assert_ne!(later, stands);
    let known = bench.known(boats, ADDRESSES[0]).await.expect("Ada");
    assert_eq!(known.profile.phone.as_deref(), Some("456"));
}

/// A part whose clock is a year ahead keeps nobody else from writing.
#[tokio::test]
async fn a_sighting_of_tomorrow_counts_as_one_of_now() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = bench.person(with_address(boats, ADDRESSES[0])).await;
    let ada = ada.expect("a person").contact.id;
    let company = DeclName::from_static("people.company");
    for (value, hours_ago) in [("Boats", -24 * 365), ("Tools", 0)] {
        let put = PutFacts {
            project: boats,
            contact: ada,
            facts: vec![a_fact(company.clone(), value, hours_ago)],
            actor: Actor::LocalOwner,
        };
        bench.note_facts(put).await.expect("a fact");
        let known = bench.known(boats, ADDRESSES[0]).await.expect("Ada");
        assert_eq!(known.profile.company.as_deref(), Some(value));
    }
}

impl ModuleBench {
    /// Somebody empties the phone number of this person.
    async fn without_phone(&self, project: ProjectId, contact: ContactId) -> Contact {
        let changes = Profile {
            phone: Some(String::new()),
            ..Profile::default()
        };
        let clear = UpdateContact {
            project,
            contact,
            changes,
            address: None,
            source: None,
            actor: Actor::LocalOwner,
        };
        self.write(clear).await.expect("a person")
    }
}

/// What somebody emptied stays empty when a second row of the same person is merged into the first, whoever of the two had
/// it emptied.
#[tokio::test]
async fn a_merge_brings_nothing_back_that_was_cleared() {
    for stays in [0, 1] {
        let bench = ModuleBench::new(Role::Runtime).await;
        let [acme, _] = two_workspaces();
        let boats = a_project();
        let phone = DeclName::from_static("people.phone");
        let put = |contact: ContactId| PutFacts {
            project: boats,
            contact,
            facts: vec![a_fact(phone.clone(), "123", 1)],
            actor: Actor::LocalOwner,
        };
        let mut both = Vec::new();
        for address in &ADDRESSES[..2] {
            let person = bench.person(with_address(boats, address)).await;
            both.push(person.expect("a person").contact.id);
        }
        bench.note_facts(put(both[0])).await.expect("a fact");
        if stays == 0 {
            bench.note_facts(put(both[1])).await.expect("a fact");
        }
        bench.without_phone(boats, both[0]).await;
        let txn = bench.begin(acme.id).await;
        let merge = MergeContacts {
            project: boats,
            stays: both[stays],
            goes: both[1 - stays],
            actor: Actor::LocalOwner,
        };
        let one = bench.people().merge(&call_in(&acme), &txn, merge).await;
        let one = one.expect("an answer").expect("one person");
        bench.keep(txn).await;
        assert_eq!(one.profile.phone, None, "stays {stays}");
        let again = bench.note_facts(put(both[1])).await;
        again.expect("the value it had");
        let known = bench.known(boats, ADDRESSES[1]).await.expect("one person");
        assert_eq!(known.profile.phone, None, "the same sighting once more");
        let (different, _) = bench.differences().await;
        assert_eq!(different, []);
    }
}

/// A row that got out of step can be put right.
#[tokio::test]
async fn a_detail_without_its_fact_can_be_emptied() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ada = bench.person(with_address(boats, ADDRESSES[0])).await;
    let ada = ada.expect("a person").contact.id;
    let txn = bench.begin(acme.id).await;
    let written = person::Entity::update_many()
        .col_expr(person::Column::Phone, Expr::value("123"))
        .filter(person::Column::ContactId.eq(ada.uuid()))
        .exec(txn.conn())
        .await;
    assert_eq!(written.expect("a row").rows_affected, 1);
    bench.keep(txn).await;
    let ada = bench.without_phone(boats, ada).await;
    assert_eq!(ada.profile.phone, None);
}

/// How many rows of the facts this transaction has read so far.
async fn facts_read(txn: &TenantTxn) -> i64 {
    use sea_orm::sea_query::ExprTrait as _;
    let read = Query::select()
        .expr(Expr::col("seq_tup_read").add(Expr::col("idx_tup_fetch")))
        .from("pg_stat_xact_user_tables")
        .and_where(Expr::col("relname").eq("people_facts"))
        .to_owned();
    let row = txn.conn().query_one(&read).await.expect("an answer");
    let row = row.expect("the table");
    row.try_get_by_index(0).expect("a number")
}

/// Whatever is done with one person, the time does not grow with the project.
#[tokio::test]
async fn what_is_known_about_one_is_found_without_reading_the_others() {
    const OTHERS: usize = 3_000;
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let ada = bench.added(boats, ADDRESSES[0]).await.id;
    let txn = bench.begin(acme.id).await;
    let others = std::iter::repeat_with(|| a_row(&txn, boats.uuid(), SystemIds.next()));
    let others: Vec<_> = others.take(OTHERS).collect();
    for some in others.chunks(1_000) {
        let rows = fact::Entity::insert_many(some.to_vec());
        let kept = rows.exec_without_returning(txn.conn()).await;
        kept.expect("facts of others");
    }

    let (call, before) = (call_in(&acme), facts_read(&txn).await);
    let phone = |number: &str| Profile {
        phone: Some(number.to_owned()),
        ..Profile::default()
    };
    let update = UpdateContact {
        project: boats,
        contact: ada,
        changes: phone("555 0100"),
        address: None,
        source: None,
        actor: Actor::LocalOwner,
    };
    let updated = bench.people().update(&call, &txn, update).await;
    updated.expect("an answer").expect("a person");
    let mut ines = with_address(boats, ADDRESSES[1]);
    ines.profile = phone("555 0101");
    let added = bench.people().find_or_create(&call, &txn, ines).await;
    added.expect("an answer").expect("a person");
    let read = facts_read(&txn).await - before;
    assert!(read < 100, "{read} facts were read for two people");
    bench.undo(txn).await;
}
