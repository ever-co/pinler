// SPDX-License-Identifier: Apache-2.0
//! A part says what an assistant may do in it with one crate of contracts, and whoever reads the list knows no part.

use ever_pinler_agents_api::{
    AbilityDecl, AbilityKind, AbilityTool, AnswerPath, Leaves, NarrowedBy, ReachAsked, ReachChoice,
    ReachDecl, ReachTold,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::{DeclName, ModuleId, ToolName};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::{Answers, Module, ModuleContext, ServiceRegistrar};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use ever_pinler_projects_api::ProjectId;
use uuid::Uuid;

use crate::support::{VERSION, module, start};

const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));
const SHELVES: DeclName = DeclName::from_static("library.shelves");

/// Books on two shelves. A book is called after its shelf: `sea-1`.
struct Library;

impl Module for Library {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("library")
    }

    fn manifest(&self) -> Manifest {
        let manifest = Manifest::module(self.id(), "Library", "Lends books.", VERSION);
        manifest.declares::<AbilityDecl>().declares::<ReachDecl>()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        let records = AnswerPath::parse("books[].id").expect("a path");
        let list = AbilityTool::new(ToolName::from_static("list_books")).with_records(records);
        registrar.says(AbilityDecl {
            name: DeclName::from_static("library.books"),
            kind: AbilityKind::Looks,
            words: "Look through the books".to_owned(),
            tools: vec![list],
            narrowed_by: Some(NarrowedBy {
                reach: SHELVES,
                input: "shelf".to_owned(),
            }),
            holds_people: false,
            leaves: Leaves::Nothing,
            opens: None,
        });
        registrar.says(AbilityDecl {
            name: DeclName::from_static("library.lists"),
            kind: AbilityKind::Makes,
            words: "Write lists of books".to_owned(),
            tools: vec![AbilityTool::new(ToolName::from_static("add_book_list"))],
            narrowed_by: None,
            holds_people: false,
            leaves: Leaves::Nothing,
            opens: Some("/library/lists".to_owned()),
        });
        let shelves = ReachDecl {
            name: SHELVES,
            words: "Which shelves?".to_owned(),
        };
        registrar.declares(shelves, Shelves);
    }
}

struct Shelves;

#[async_trait]
impl Answers<ReachDecl> for Shelves {
    async fn answer(
        &self,
        _: &ModuleContext,
        _: &TenantScope,
        asked: &ReachAsked,
    ) -> ApiResult<ReachTold> {
        Ok(match asked {
            ReachAsked::Choices { .. } => {
                let choice = |id: &str| ReachChoice {
                    id: id.to_owned(),
                    words: format!("The shelf {id}"),
                };
                ReachTold::Choices(["sea", "mountains"].map(choice).to_vec())
            }
            ReachAsked::Belongs {
                chosen, records, ..
            } => {
                let is_there = |record: &&String| {
                    let stands_on = record.split_once('-').map_or("", |(place, _)| place);
                    chosen.iter().any(|one| one == stands_on)
                };
                ReachTold::Belongs(records.iter().filter(is_there).cloned().collect())
            }
        })
    }
}

#[tokio::test]
async fn the_abilities_of_a_part_are_read_and_its_choices_asked() {
    let registry = Registry::default().module(Library).module(module("agents"));
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    let running = start(&registry, &[]).expect("a host");
    let scope = running.records.add(WorkspaceKind::Team);
    let agents = running.context("agents");

    let abilities = agents.declared::<AbilityDecl>(&scope).all().await;
    let abilities = abilities.expect("the abilities");
    let words: Vec<_> = abilities
        .iter()
        .map(|one| (one.module.as_str(), one.what.words.as_str()))
        .collect();
    let expected = [
        ("library", "Look through the books"),
        ("library", "Write lists of books"),
    ];
    assert_eq!(words, expected);

    let reach = agents.declared::<ReachDecl>(&scope);
    let asked = ReachAsked::Choices { project: PROJECT };
    let told = reach.ask_one(&SHELVES, &asked).await.expect("an answer");
    let choices = asked.choices(told).expect("the choices");
    assert_eq!(choices.len(), 2);
    let asked = ReachAsked::Belongs {
        project: PROJECT,
        chosen: vec![choices[0].id.clone()],
        records: ["sea-1", "mountains-1", "sea-2"]
            .map(str::to_owned)
            .to_vec(),
    };
    let told = reach.ask_one(&SHELVES, &asked).await.expect("an answer");
    let belong = asked.belonging(told).expect("the records");
    assert_eq!(belong.into_iter().collect::<Vec<_>>(), ["sea-1", "sea-2"]);
}
