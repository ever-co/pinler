// SPDX-License-Identifier: Apache-2.0
//! What somebody who is erased leaves behind: the companies that were here because of them, and their name elsewhere.

use ever_pinler_core::name::DeclName;
use ever_pinler_module_api::DataPlan as _;
use ever_pinler_people_api::{
    About, CompanyId, Elsewhere, FindOrCreateCompany, GoneCompany, StillIntroduced, StillNamed,
    StillNoted, ToldBy, Whom,
};

use super::career::at;
use super::companies::a_fact;
use super::erased::erase_beside;
use super::*;
use crate::companies::change::CompanyChange;
use crate::or_nothing::OrNothing;
use crate::people::positions::{At, Positions};
use crate::people::relations::{Introducer, Relations};
use crate::tables::{company, note};

/// The two ways to erase somebody that this module has: in one project, and in all of them.
const EVERYWHERE: [bool; 2] = [false, true];

fn called(project: ProjectId, address: &str, first: &str, last: &str) -> FindOrCreate {
    let mut wanted = with_address(project, address);
    wanted.profile.first_name = Some(first.to_owned());
    wanted.profile.last_name = Some(last.to_owned());
    wanted
}

fn with_a_login(project: ProjectId, login: &str) -> FindOrCreate {
    FindOrCreate {
        whom: Whom::Elsewhere(Elsewhere {
            host: "code.example.com".to_owned(),
            login: login.to_owned(),
            link: format!("https://code.example.com/{login}"),
        }),
        ..with_address(project, "nobody@example.com")
    }
}

/// Somebody a file or a page brought. Nobody typed where they work.
fn from_a_page(project: ProjectId, address: &str, company: Option<&str>) -> FindOrCreate {
    let mut wanted = with_address(project, address);
    wanted.source = a_page(-1);
    wanted.profile.company = company.map(str::to_owned);
    wanted
}

impl ModuleBench {
    async fn there(&self, wanted: FindOrCreate) -> ContactId {
        self.person(wanted).await.expect("a person").contact.id
    }

    async fn erased(&self, contact: ContactId, project: Option<ProjectId>) -> Erased {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let erased = leave::erase(&txn, acme.id, contact, project).await;
        self.keep(txn).await;
        erased.expect("an erase")
    }

    /// The name or the site of every company that is left.
    async fn companies_left(&self, project: ProjectId) -> Vec<String> {
        let left = self.companies_of(project).await.into_iter();
        let mut left: Vec<String> = left.filter_map(|one| one.name.or(one.site)).collect();
        left.sort_unstable();
        left
    }

    async fn tag_company(&self, project: ProjectId, company: CompanyId) {
        let txn = self.begin(two_workspaces()[0].id).await;
        let tag = crate::tables::tests::a_tag(&txn, project.uuid(), "customer");
        let tag = crate::tables::tag::Entity::insert(tag).exec_with_returning(txn.conn());
        let given = tagged::ActiveModel {
            workspace_id: sea_orm::Set(txn.scope().workspace().uuid()),
            tag_id: sea_orm::Set(tag.await.expect("a tag").id),
            subject: sea_orm::Set(Subject::Company),
            subject_id: sea_orm::Set(company.uuid()),
            project_id: sea_orm::Set(project.uuid()),
        };
        let given = tagged::Entity::insert(given).exec_without_returning(txn.conn());
        given.await.expect("a tag on the company");
        self.keep(txn).await;
    }

    /// Somebody writes this about a person or a company.
    async fn write_down(&self, project: ProjectId, subject: (Subject, Uuid), text: &str) {
        let [acme, _] = two_workspaces();
        let txn = self.begin(acme.id).await;
        let mut row = crate::tables::tests::a_note(&txn, project.uuid(), subject.1);
        row.subject = sea_orm::Set(subject.0);
        row.text = sea_orm::Set(text.to_owned());
        let written = note::Entity::insert(row).exec_without_returning(txn.conn());
        written.await.expect("a note");
        self.keep(txn).await;
    }
}

/// The companies that went, and those that may still say who it was.
fn names(erased: &Erased) -> [Vec<&str>; 2] {
    let gone = erased.gone.iter().map(|one| one.name.as_str());
    let named = erased.still_named.iter().map(|one| one.carries.as_str());
    [gone.collect(), named.collect()]
}

/// Only the name of a company says that it is the person. A site that reads like it is for somebody to look at.
#[tokio::test]
async fn a_company_with_the_name_of_the_person_goes_with_them() {
    for everywhere in EVERYWHERE {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let ada = called(boats, "ada@gmail.com", "Ada", "Lovelace");
        let ada = bench.there(ada).await;
        let own = "Ada Lovelace Ltd";
        bench.company(boats, None, own).await;
        let site = "ada-lovelace.example.org";
        bench.company(boats, Some(site), "").await;
        let more = "Lovelace & Ada Boats";
        bench.company(boats, None, more).await;
        bench.company(boats, None, "Birch Boats").await;

        let erased = bench.erased(ada, (!everywhere).then_some(boats)).await;
        let left = bench.companies_left(boats).await;
        assert_eq!(left, ["Birch Boats", more, site]);
        assert_eq!(names(&erased), [vec![own], vec![site, more]]);
        assert_eq!(erased.notes, StillNoted::default());
        let [_, sources, _] = bench.left().await;
        assert_eq!(sources, 3, "of the companies that stay");
    }
}

/// Nobody can bring back what somebody wrote, so a company it is about stays.
#[tokio::test]
async fn what_was_written_keeps_a_company_with_the_name() {
    for everywhere in EVERYWHERE {
        for what in ["a fact", "a note", "a tag"] {
            let bench = ModuleBench::new(Role::Runtime).await;
            let boats = a_project();
            let ada = called(boats, "ada@gmail.com", "Ada", "Lovelace");
            let ada = bench.there(ada).await;
            let own = "Ada Lovelace Ltd";
            let company = bench.company(boats, None, own).await.company.id;
            match what {
                "a fact" => {
                    let facts = vec![a_fact("people.company-country", "PT")];
                    let written = bench.note_about(boats, company, facts).await;
                    written.expect("a fact");
                }
                "a note" => {
                    let about = (Subject::Company, company.uuid());
                    bench.write_down(boats, about, "Asked twice").await;
                }
                _ => bench.tag_company(boats, company).await,
            }
            let erased = bench.erased(ada, (!everywhere).then_some(boats)).await;
            assert_eq!(bench.companies_left(boats).await, [own], "{what}");
            assert_eq!(names(&erased)[1], [own], "{what}");
            assert_eq!(erased.gone, [], "{what}");
        }
    }
}

#[tokio::test]
async fn a_company_where_somebody_else_works_stays_and_is_named() {
    for everywhere in EVERYWHERE {
        let bench = ModuleBench::new(Role::Runtime).await;
        let (boats, tools) = (a_project(), a_project());
        let own = "Ada Lovelace Ltd";
        let mut ada = called(boats, "ada@gmail.com", "Ada", "Lovelace");
        ada.profile.company = Some(own.to_owned());
        let ada = bench.there(ada).await;
        let (_, there) = bench.worker(boats, "tom@example.org", Some(own)).await;
        // The other project knows her address and no name.
        bench.there(with_address(tools, "ada@gmail.com")).await;
        bench.company(tools, None, own).await;
        bench.company(tools, None, "Birch Boats").await;

        let erased = bench.erased(ada, (!everywhere).then_some(boats)).await;
        assert_eq!(bench.companies_left(boats).await, [own]);
        let named = StillNamed {
            project: boats,
            company: CompanyId(there.expect("a company")),
            carries: own.to_owned(),
        };
        assert_eq!(erased.still_named, [named]);
        let gone = GoneCompany {
            project: tools,
            name: own.to_owned(),
        };
        let gone: &[GoneCompany] = if everywhere { &[gone] } else { &[] };
        assert_eq!(erased.gone, gone, "an erase stays in its project");
        let left = bench.companies_of(tools).await;
        assert_eq!(left.len(), if everywhere { 1 } else { 2 });
    }
}

/// What somebody added stays when its only person goes, and so does a company with a name, wherever it came from. A bare site
/// that came with the people goes with the last of them.
#[tokio::test]
async fn what_somebody_added_stays_and_what_came_with_them_goes() {
    for everywhere in EVERYWHERE {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let project = (!everywhere).then_some(boats);
        // Typed by hand: as a company, and as where somebody works.
        bench.company(boats, Some("birch.example.com"), "").await;
        let mia = bench.there(from_a_page(boats, "mia@birch.example.com", None));
        let mia = mia.await;
        let says = Some("Cedar Tools");
        let (kim, _) = bench.worker(boats, "kim@cedar.example.com", says).await;
        // Brought by a file: a name, and the site behind an address with somebody else, with a fact and with a note.
        let mut wanted = from_a_page(boats, "leo@example.org", Some("Oak Works"));
        wanted.source.kind = SourceKind::Imported;
        let leo = bench.there(wanted).await;
        let mut others = Vec::new();
        for site in ["elm", "fir", "ash", "yew"] {
            let address = format!("one@{site}.example.com");
            others.push(bench.there(from_a_page(boats, &address, None)).await);
        }
        let eva = from_a_page(boats, "eva@elm.example.com", None);
        bench.there(eva).await;
        let fir = bench.workplace(boats, others[1]).await.expect("a company");
        let facts = vec![a_fact("people.company-technology", "PostgreSQL")];
        let written = bench.note_about(boats, CompanyId(fir), facts).await;
        written.expect("a fact");
        let ash = bench.workplace(boats, others[2]).await.expect("a company");
        let ash = (Subject::Company, ash);
        bench.write_down(boats, ash, "Met at the fair").await;

        let mut gone = Vec::new();
        for person in [mia, kim, leo].into_iter().chain(others) {
            let erased = bench.erased(person, project).await;
            assert_eq!(erased.still_named, []);
            gone.extend(erased.gone);
        }
        let gone: Vec<_> = gone.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(gone, ["yew.example.com"]);
        let left = bench.companies_left(boats).await;
        let expected = [
            "Cedar Tools",
            "Oak Works",
            "ash.example.com",
            "birch.example.com",
            "elm.example.com",
            "fir.example.com",
        ];
        assert_eq!(left, expected);
    }
}

/// Three ways to have left a company whose site can still say who somebody was.
#[tokio::test]
async fn a_company_they_had_left_goes_too() {
    for everywhere in EVERYWHERE {
        for way in 0..3 {
            let bench = ModuleBench::new(Role::Runtime).await;
            let boats = a_project();
            let ada = from_a_page(boats, "ada@countess.example.com", None);
            let ada = bench.there(ada).await;
            assert_eq!(bench.companies_left(boats).await, ["countess.example.com"]);
            match way {
                // Somebody types where she works.
                0 => {
                    let says = super::companies::who_works_at("Birch Boats");
                    bench.changed(boats, ada, says).await;
                }
                // She gets an address elsewhere.
                1 => drop(bench.moved(boats, ada, "ada@birch.example.com").await),
                // Somebody types a company and takes it away again.
                _ => {
                    for says in ["Birch Boats", ""] {
                        let says = super::companies::who_works_at(says);
                        bench.changed(boats, ada, says).await;
                    }
                }
            }
            bench.erased(ada, (!everywhere).then_some(boats)).await;
            let left = bench.companies_left(boats).await;
            let expected: &[&str] = if way == 1 { &[] } else { &["Birch Boats"] };
            assert_eq!(left, expected, "way {way}");
        }
    }
}

/// A bare site where somebody worked before goes with them, unless somebody else worked there or a company belongs to it.
#[tokio::test]
async fn where_somebody_worked_before_goes_with_them() {
    for everywhere in EVERYWHERE {
        for others in ["nobody", "somebody", "a company"] {
            let bench = ModuleBench::new(Role::Runtime).await;
            let boats = a_project();
            let ada = from_a_page(boats, "ada@birch.example.com", None);
            let ada = bench.there(ada).await;
            let birch = bench.workplace(boats, ada).await.expect("a company");
            let tom = bench.there(with_address(boats, "tom@gmail.com")).await;
            let mut worked = vec![ada];
            if others == "somebody" {
                worked.push(tom);
            }
            for person in worked {
                let positions = Positions {
                    present: Some(OrNothing::Nothing),
                    earlier: vec![at(At::Known(birch))],
                };
                let saved = bench.with(boats, async |people| {
                    let saved = people.save_positions(person, positions, &Actor::LocalOwner);
                    saved.await
                });
                saved.await.expect("positions");
            }
            if others == "a company" {
                let cedar = bench.company(boats, None, "Cedar Tools").await.company.id;
                let change = CompanyChange {
                    belongs_to: Some(OrNothing::This(birch)),
                    ..CompanyChange::default()
                };
                let changed = bench.with(boats, async |people| {
                    let changed = people.change_company(cedar, change, &Actor::LocalOwner);
                    changed.await
                });
                changed.await.expect("an owner");
            }
            let erased = bench.erased(ada, (!everywhere).then_some(boats)).await;
            let left = bench.companies_of(boats).await;
            let stays = left.iter().any(|one| one.id == birch);
            assert_eq!(stays, others != "nobody", "{others}");
            assert_eq!(erased.gone.len(), usize::from(!stays), "{others}");
        }
    }
}

/// Somebody can stand on the page of others as the one who introduced them. That name goes when it is theirs and nothing
/// else, in the projects the erase is about.
#[tokio::test]
async fn whoever_is_erased_introduced_nobody_any_more() {
    for everywhere in EVERYWHERE {
        let bench = ModuleBench::new(Role::Runtime).await;
        let (boats, tools) = (a_project(), a_project());
        let ada = called(boats, "ada@example.com", "Ada", "Lovelace");
        let ada = bench.there(ada).await;
        // The other project knows her without a name.
        bench.there(with_address(tools, "ada@example.com")).await;
        let mut others = Vec::new();
        for project in [boats, tools] {
            let eva = bench.there(with_address(project, "eva@example.com")).await;
            let names = ["ÁDA lovelace", "Ada of the fair", "Ada Lovelace's sister"];
            let names = names.into_iter().map(str::to_owned);
            let relations = Relations {
                looks_after: vec!["Ada Lovelace".to_owned()],
                introduced_by: names.map(Introducer::Named).collect(),
            };
            let saved = bench.with(project, async |people| {
                let saved = people.save_relations(eva, &relations, &Actor::LocalOwner);
                saved.await
            });
            saved.await.expect("relations");
            others.push((project, eva));
        }
        bench.erased(ada, (!everywhere).then_some(boats)).await;
        for (project, eva) in others {
            let (_, ties) = bench.story(project, eva).await;
            let is_covered = everywhere || project == boats;
            assert_eq!(ties.introduced_by.len(), if is_covered { 2 } else { 3 });
            let has_her = ties
                .introduced_by
                .iter()
                .any(|one| one.name.starts_with('Á'));
            assert_eq!(has_her, !is_covered);
            assert_eq!(ties.looks_after, ["Ada Lovelace"], "the name of a product");
        }
    }
}

/// An address says more clearly who somebody was than a name does. The one they have now counts, each they had, their login,
/// and those of everybody they were merged with.
#[tokio::test]
async fn an_address_or_a_login_that_others_typed_is_found_too() {
    for everywhere in EVERYWHERE {
        let bench = ModuleBench::new(Role::Runtime).await;
        let boats = a_project();
        let ada = bench.there(with_address(boats, "ada@example.com")).await;
        bench.moved(boats, ada, "lovelace@example.org").await;
        let coder = bench.there(with_a_login(boats, "Ada-L")).await;
        let merge = MergeContacts {
            project: boats,
            stays: ada,
            goes: coder,
            actor: Actor::LocalOwner,
        };
        let [acme, _] = two_workspaces();
        let txn = bench.begin(acme.id).await;
        let merged = bench.people().merge(&call_in(&acme), &txn, merge).await;
        merged.expect("an answer").expect("one person");
        bench.keep(txn).await;
        let eva = bench.there(with_address(boats, "eva@example.com")).await;
        let names = [
            "ADA@example.com",
            "lovelace@example.org",
            "@ada-l",
            "nada@example.com",
            "Tom, over ada@example.com",
        ];
        let names = names.into_iter().map(str::to_owned);
        let relations = Relations {
            looks_after: Vec::new(),
            introduced_by: names.map(Introducer::Named).collect(),
        };
        let saved = bench.with(boats, async |people| {
            let saved = people.save_relations(eva, &relations, &Actor::LocalOwner);
            saved.await
        });
        saved.await.expect("relations");
        let of_eva = (Subject::Person, eva.uuid());
        for text in [
            "Ask ada@example.com",
            "Her page is code.example/Ada-L",
            "Ask nada@example.com",
            "Ada-Louise called",
        ] {
            bench.write_down(boats, of_eva, text).await;
        }

        let erased = bench.erased(ada, (!everywhere).then_some(boats)).await;
        assert_eq!((erased.introduced, erased.notes.number), (3, 2));
        let still = StillIntroduced {
            project: boats,
            contact: eva,
        };
        assert_eq!(erased.still_introduced, [still]);
        let (_, ties) = bench.story(boats, eva).await;
        let left = ties.introduced_by.iter().map(|one| one.name.as_str());
        let left: std::collections::BTreeSet<_> = left.collect();
        let expected = ["Tom, over ada@example.com", "nada@example.com"];
        assert_eq!(left, expected.into());
    }
}

/// A login can be the first name of somebody. Another one of that name is not taken away from the page of somebody else.
#[tokio::test]
async fn a_login_that_is_half_a_name_is_named_and_not_taken_away() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = FindOrCreate {
        profile: Profile {
            first_name: Some("Ada".to_owned()),
            last_name: Some("Lovelace".to_owned()),
            ..Profile::default()
        },
        ..with_a_login(boats, "ada")
    };
    let ada = bench.there(ada).await;
    let eva = bench.there(with_address(boats, "eva@example.com")).await;
    let relations = Relations {
        looks_after: Vec::new(),
        introduced_by: vec![Introducer::Named("Ada".to_owned())],
    };
    let saved = bench.with(boats, async |people| {
        let saved = people.save_relations(eva, &relations, &Actor::LocalOwner);
        saved.await
    });
    saved.await.expect("relations");
    let erased = bench.erased(ada, Some(boats)).await;
    assert_eq!((erased.introduced, erased.still_introduced.len()), (0, 1));
    let (_, ties) = bench.story(boats, eva).await;
    assert_eq!(ties.introduced_by.len(), 1);
}

/// The note that came along with somebody else and the fields of the project are named by the page they are on.
#[tokio::test]
async fn details_of_others_that_say_who_it_was_are_counted_and_not_changed() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let (boats, tools) = (a_project(), a_project());
    let ada = called(boats, "ada@example.com", "Ada", "Lovelace");
    let ada = bench.there(ada).await;
    let told = |project: ProjectId, address: &str, note: &str, contact: &str| {
        let mut wanted = with_address(project, address);
        wanted.profile.note = Some(note.to_owned());
        let field = ("who_sent_them".to_owned(), contact.to_owned());
        wanted.profile.custom.extend([field]);
        wanted
    };
    let tom = told(
        boats,
        "tom@example.com",
        "Ada Lovelace sent me",
        "ada@example.com",
    );
    let tom = bench.there(tom).await;
    let eva = told(boats, "eva@example.com", "Ada sent me", "Lovelace, Ada");
    let eva = bench.there(eva).await;
    bench
        .there(told(
            tools,
            "eva@example.com",
            "Ada Lovelace",
            "Ada Lovelace",
        ))
        .await;
    // What stood there before is on the page too. It counts once with what stands there now.
    let now = Profile {
        custom: [(
            "who_sent_them".to_owned(),
            "Asks for ada@example.com".to_owned(),
        )]
        .into(),
        ..Profile::default()
    };
    bench.changed(boats, eva, now).await;

    let erased = bench.erased(ada, Some(boats)).await;
    assert_eq!((erased.told.number, erased.notes.number), (3, 0));
    let still = |contact: ContactId, field: Option<DeclName>| ToldBy {
        project: boats,
        contact,
        field,
    };
    let field = Some(DeclName::from_static("people.own-who-sent-them"));
    let expected = [
        still(tom, None),
        still(tom, field.clone()),
        still(eva, field),
    ];
    let found = &erased.told.first;
    assert_eq!(found.len(), expected.len());
    assert!(expected.iter().all(|one| found.contains(one)), "{found:?}");
    let tom = bench.known(boats, "tom@example.com").await.expect("Tom");
    assert_eq!(tom.profile.note.as_deref(), Some("Ada Lovelace sent me"));
    assert_eq!(tom.profile.custom["who_sent_them"], "ada@example.com");
}

/// No machine changes what somebody wrote. The erase says how many notes carry the name, and where.
#[tokio::test]
async fn notes_that_carry_the_name_are_counted_and_not_changed() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let (boats, tools) = (a_project(), a_project());
    let ada = called(boats, "ada@example.com", "Ada", "Lovelace");
    let ada = bench.there(ada).await;
    let tom = bench.there(with_address(boats, "tom@example.com")).await;
    let birch = bench.company(boats, None, "Birch Boats").await.company.id;
    let of_tom = (Subject::Person, tom.uuid());
    bench.write_down(boats, of_tom, "Knows Ada Lovelace").await;
    bench.write_down(boats, of_tom, "Likes boats").await;
    let of_birch = (Subject::Company, birch.uuid());
    bench
        .write_down(boats, of_birch, "lovelace, ADA works there")
        .await;
    bench.write_down(tools, of_tom, "Ada Lovelace again").await;
    let of_ada = (Subject::Person, ada.uuid());
    bench
        .write_down(boats, of_ada, "Ada Lovelace herself")
        .await;

    let erased = bench.erased(ada, Some(boats)).await;
    assert_eq!(erased.notes.number, 2);
    let about = erased
        .notes
        .first
        .iter()
        .map(|one| (one.project, one.about));
    let about: Vec<_> = about.collect();
    let expected = [About::Contact(tom), About::Company(birch)];
    assert_eq!(about, expected.map(|one| (boats, one)), "the oldest first");
    let txn = bench.begin(two_workspaces()[0].id).await;
    let notes = note::Entity::find().all(txn.conn()).await;
    let notes = notes.expect("an answer");
    assert_eq!(notes.len(), 4, "only her own went");
    assert!(notes.iter().any(|one| one.text == "Knows Ada Lovelace"));
}

/// Eva starts to work at a company while the only one who works there is erased.
#[tokio::test]
async fn an_erase_takes_no_company_away_from_somebody_who_comes() {
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mia = from_a_page(boats, "mia@birch.example.com", None);
    let mia = bench.there(mia).await;
    let birch = bench.workplace(boats, mia).await;
    let people = bench.people();

    let adding = bench.begin(acme.id).await;
    let eva = from_a_page(boats, "eva@birch.example.com", None);
    let eva = people.find_or_create(&call, &adding, eva).await;
    let eva = eva.expect("an answer").expect("a person").contact.id;
    erase_beside(&bench, adding, mia, None).await;
    assert_eq!(bench.workplace(boats, eva).await, birch);

    // The other way round: whoever comes while the company goes waits, and is told to try again.
    let erasing = bench.begin(acme.id).await;
    let erased = leave::erase(&erasing, acme.id, eva, None).await;
    erased.expect("an erase");
    let adding = bench.begin(acme.id).await;
    let tom = || from_a_page(boats, "tom@birch.example.com", None);
    let overtaken = {
        let late = people.find_or_create(&call, &adding, tom());
        tokio::pin!(late);
        let too_early = timeout(Wait::from_millis(300), &mut late).await;
        too_early.expect_err("it waits for the erase");
        bench.keep(erasing).await;
        late.await
    };
    overtaken.expect_err("the company is gone");
    bench.undo(adding).await;
    assert_eq!(bench.companies_left(boats).await, [] as [&str; 0]);
    bench.there(tom()).await;
    assert_eq!(bench.companies_left(boats).await, ["birch.example.com"]);
}

/// A part notes something about a company while the only one who works there is erased.
#[tokio::test]
async fn an_erase_waits_for_whoever_writes_about_the_company() {
    let [acme, _] = two_workspaces();
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let mia = from_a_page(boats, "mia@birch.example.com", None);
    let mia = bench.there(mia).await;
    let birch = bench.workplace(boats, mia).await.expect("a company");
    let writing = bench.begin(acme.id).await;
    let put = ever_pinler_people_api::PutCompanyFacts {
        project: boats,
        company: CompanyId(birch),
        facts: vec![a_fact("people.company-country", "PT")],
        actor: Actor::LocalOwner,
    };
    let put = bench.companies().put(&call_in(&acme), &writing, put).await;
    put.expect("an answer").expect("a fact");
    erase_beside(&bench, writing, mia, None).await;
    let left = bench.companies_of(boats).await;
    assert_eq!(left.len(), 1);
    assert_eq!(
        (left[0].id, left[0].country.as_deref()),
        (birch, Some("PT"))
    );
}

/// The page somebody was read on can say who it was, so no company keeps it.
#[tokio::test]
async fn no_company_keeps_the_page_a_person_was_read_on() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let boats = a_project();
    let mut wanted = from_a_page(boats, "ada@birch.example.com", None);
    wanted.source.place = "https://fair.example.org/speakers/ada-lovelace".to_owned();
    let ada = bench.there(wanted).await;
    bench
        .there(from_a_page(boats, "eva@birch.example.com", None))
        .await;
    bench.erased(ada, None).await;
    let txn = bench.begin(acme.id).await;
    let sources = source::Entity::find().all(txn.conn()).await;
    let sources = sources.expect("an answer");
    assert!(!format!("{sources:?}").contains("lovelace"));
    let of_companies = sources.iter().filter(|one| one.subject == Subject::Company);
    assert!(of_companies.map(|one| &one.place).all(String::is_empty));
    let there = company::Entity::find().all(txn.conn()).await;
    assert_eq!(there.expect("an answer").len(), 1);
}

/// A workspace that moves to one that erased somebody brings nothing of them along. Whoever works beside them comes with
/// their company, also when they go over first.
#[tokio::test]
async fn a_move_forgets_somebody_and_not_the_company_of_a_colleague() {
    for colleague_goes_first in [true, false] {
        let bench = ModuleBench::new(Role::Runtime).await;
        let [acme, birch] = two_workspaces();
        let (boats, theirs) = (a_project(), a_project());
        let mut both = Vec::new();
        for (address, first, last) in [
            ("ada@birch.example.com", "Ada", "Lovelace"),
            ("eva@birch.example.com", "Eva", "Berg"),
        ] {
            let mut wanted = called(boats, address, first, last);
            wanted.source = a_page(-1);
            both.push((
                bench.there(wanted).await,
                address,
                format!("{first} {last}"),
            ));
        }
        // The move takes them in the order of their ids, and nobody chooses those.
        both.sort_unstable();
        if !colleague_goes_first {
            both.reverse();
        }
        let [(stays, colleague, _), (_, gone, name)] = &both[..] else {
            panic!("two people");
        };
        let there = bench.workplace(boats, *stays).await;
        bench.company(boats, None, &format!("{name} Ltd")).await;
        let txn = bench.begin(birch.id).await;
        let wanted = with_address(theirs, gone);
        let people = bench.people();
        let known = people.find_or_create(&call_in(&birch), &txn, wanted).await;
        let known = known.expect("an answer").expect("a person").contact.id;
        let erased = leave::erase(&txn, birch.id, known, None).await;
        erased.expect("an erase");
        bench.keep(txn).await;

        let cx = bench.host.context(&PeopleModule);
        let owner = bench.owner().await;
        let txn = owner.txn().await.expect("a transaction");
        let moved = crate::data::PeoplePlan.relocate(&cx, &txn, acme.id, birch.id);
        moved.await.expect("moved");
        let left = company::Entity::find().all(txn.conn()).await;
        let left = left.expect("companies");
        assert_eq!(left.len(), 1, "the one with the name went");
        let expected = (there, birch.id.uuid());
        assert_eq!((Some(left[0].id), left[0].workspace_id), expected);
        let people = person::Entity::find().all(txn.conn()).await;
        let people = people.expect("people");
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].address.as_deref(), Some(*colleague));
        assert_eq!(people[0].company_id, there);
    }
}

/// Somebody asks for a company that is really the person who is erased at this moment.
#[tokio::test]
async fn whoever_asks_for_a_company_that_goes_is_told_to_try_again() {
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let bench = ModuleBench::new(Role::Runtime).await;
    let boats = a_project();
    let ada = called(boats, "ada@example.com", "Ada", "Lovelace");
    let ada = bench.there(ada).await;
    let own = "Ada Lovelace Ltd";
    bench.company(boats, None, own).await;
    let erasing = bench.begin(acme.id).await;
    let erased = leave::erase(&erasing, acme.id, ada, None).await;
    erased.expect("an erase");
    let asking = bench.begin(acme.id).await;
    let wanted = FindOrCreateCompany {
        project: boats,
        site: None,
        name: Some(own.to_owned()),
        source: a_page(0),
        actor: Actor::LocalOwner,
    };
    let companies = bench.companies();
    let overtaken = {
        let late = companies.find_or_create(&call, &asking, wanted);
        tokio::pin!(late);
        let too_early = timeout(Wait::from_millis(300), &mut late).await;
        too_early.expect_err("it waits for the erase");
        bench.keep(erasing).await;
        late.await.expect_err("the company is gone")
    };
    let is_retry = matches!(overtaken.kind, ever_pinler_core::contract::Failure::Retry);
    assert!(is_retry, "{overtaken:?}");
    bench.undo(asking).await;
    assert_eq!(bench.companies_left(boats).await, [] as [&str; 0]);
}
