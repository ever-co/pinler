// SPDX-License-Identifier: Apache-2.0
//! The list of a made-up assistant.

use ever_pinler_agents_api::{
    AbilityDecl, AbilityKind, AbilityTool, AnswerPath, Leaves, NarrowedBy,
};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, ToolName};
use ever_pinler_mod_agents::domain::list::Abilities;

fn ability(name: &'static str, kind: AbilityKind, leaves: Leaves, words: &str) -> AbilityDecl {
    AbilityDecl {
        name: DeclName::from_static(name),
        kind,
        words: words.to_owned(),
        tools: vec![AbilityTool::new(ToolName::from_static("read_something"))],
        narrowed_by: None,
        holds_people: false,
        leaves,
        opens: None,
    }
}

fn of_people(mut ability: AbilityDecl) -> AbilityDecl {
    ability.holds_people = true;
    ability
}

fn opening(mut ability: AbilityDecl, page: &str) -> AbilityDecl {
    ability.opens = Some(page.to_owned());
    ability
}

/// All of them on the list, apart from `submissions.entries`, which only this installation has.
pub(crate) fn list() -> Abilities {
    let mut conversations = of_people(ability(
        "inbox.conversations",
        AbilityKind::Looks,
        Leaves::Nothing,
        "Read the conversations of a mailbox",
    ));
    conversations.narrowed_by = Some(NarrowedBy {
        reach: DeclName::from_static("inbox.mailboxes"),
        input: "mailboxIds".to_owned(),
    });
    conversations.tools = vec![
        AbilityTool::new(ToolName::from_static("list_conversations"))
            .with_records(AnswerPath::parse("conversations[].id").expect("a path")),
    ];
    let drafts = ability(
        "inbox.drafts",
        AbilityKind::Makes,
        Leaves::Nothing,
        "Write drafts of answers",
    );
    let headlines = ability(
        "content.headlines",
        AbilityKind::Makes,
        Leaves::Nothing,
        "Propose headlines",
    );
    let entries = ability(
        "submissions.entries",
        AbilityKind::Makes,
        Leaves::Nothing,
        "Prepare entries for lists",
    );
    let known = vec![
        conversations,
        opening(of_people(drafts), "/inbox?show=drafts"),
        of_people(ability(
            "people.list",
            AbilityKind::Looks,
            Leaves::Nothing,
            "Read who came back",
        )),
        ability(
            "visibility.answers",
            AbilityKind::Looks,
            Leaves::Nothing,
            "Read the answers of answer engines",
        ),
        ability(
            "site.pages",
            AbilityKind::Looks,
            Leaves::OwnPages,
            "Read the pages of your site",
        ),
        ability(
            "site.links",
            AbilityKind::Looks,
            Leaves::FixedInput,
            "See which links are broken",
        ),
        ability(
            "places.search",
            AbilityKind::Looks,
            Leaves::WordsOfItsOwn,
            "Search for places that list companies",
        ),
        ability(
            "research.paid",
            AbilityKind::Spends,
            Leaves::WordsOfItsOwn,
            "Ask a paid research service",
        ),
        opening(headlines, "/articles"),
        opening(entries, "/submissions"),
    ];
    for ability in &known {
        assert_eq!(ability.problems(), [] as [String; 0], "{}", ability.name);
    }
    let names: Vec<DeclName> = known.iter().map(|one| one.name.clone()).collect();
    let on_the_list = names
        .into_iter()
        .filter(|name| name.as_str() != "submissions.entries");
    on_the_list.fold(Abilities::of(known), |list, name| {
        list.with(name, Vec::new())
    })
}
