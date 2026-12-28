// SPDX-License-Identifier: Apache-2.0
//! An event of a module may leave when the module says how it reads outside. Without that word, or with a field about a
//! person, the server does not start.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{EventType, ModuleId, TaskName};
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_events::{
    Audience, ConsumerDecl, Event, EventConsumer, EventDecl, EventEnvelope, EventHandler,
    ListenerDecl, Question,
};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::{Module, ModuleContext, ServiceRegistrar, module_problems, said_by};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_receivers_api::OutsideEventDecl;
use ever_pinler_receivers_api::testing::made_up::{
    LETTER, LetterLost, LetterRead, letter_lost, letter_read,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const VERSION: Version = Version::new(0, 1, 0);

/// A module `letters` with these events and these words about them.
struct Letters {
    events: fn() -> Vec<EventDecl>,
    said: fn() -> Vec<OutsideEventDecl>,
}

impl Module for Letters {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("letters")
    }

    fn manifest(&self) -> Manifest {
        let manifest = Manifest::module(self.id(), "Letters", "Keeps letters.", VERSION);
        if (self.said)().is_empty() {
            return manifest;
        }
        manifest.declares::<OutsideEventDecl>()
    }

    fn events(&self) -> Vec<EventDecl> {
        (self.events)()
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        for one in (self.said)() {
            registrar.says(one);
        }
    }
}

#[test]
fn a_module_says_how_its_events_read_outside() {
    let letters = Letters {
        events: || vec![EventDecl::of::<LetterRead>(), EventDecl::of::<LetterLost>()],
        said: || vec![letter_read(), letter_lost()],
    };
    assert_eq!(module_problems(&letters, &VERSION), Vec::<String>::new());
    let said: Vec<OutsideEventDecl> = said_by(&letters);
    assert_eq!(said, [letter_read(), letter_lost()]);
}

#[test]
fn an_event_that_leaves_without_a_word_keeps_the_server_from_starting() {
    let letters = Letters {
        events: || vec![EventDecl::of::<LetterRead>(), EventDecl::of::<LetterLost>()],
        said: || vec![letter_read()],
    };
    let expected =
        "event letters.letter.lost.v1 leaves, and no OutsideEventDecl says how it reads outside";
    assert_eq!(module_problems(&letters, &VERSION), [expected]);
}

/// What must never leave.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct LetterAddressed {
    project_id: Uuid,
    email: String,
}

impl Event for LetterAddressed {
    const TYPE: EventType = EventType::from_static("letters.letter.addressed.v1");
    const DESCRIPTION: &'static str = "Somebody wrote an address on a letter.";
    const AUDIENCES: &'static [Audience] = &[Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.project_id)
    }
}

#[test]
fn an_event_with_an_address_in_it_keeps_the_server_from_starting() {
    let letters = Letters {
        events: || vec![EventDecl::of::<LetterAddressed>()],
        said: || {
            let addressed = LetterAddressed {
                project_id: Uuid::from_u128(1),
                email: "ada@letters.example".to_owned(),
            };
            let says = "Somebody wrote an address on a letter.";
            vec![OutsideEventDecl::of(&addressed, LETTER, says)]
        },
    };
    let expected = "letters.letter.addressed.v1.email is named like personal data (email)";
    assert_eq!(module_problems(&letters, &VERSION), [expected]);
}

/// A module that takes one event and listens to all that leave, both under one name.
struct Hears;

#[async_trait]
impl Question for Hears {
    async fn wants(&self, _: &Txn, _: WorkspaceId, _: &EventEnvelope) -> Result<bool, DbErr> {
        Ok(true)
    }
}

#[async_trait]
impl EventHandler<ModuleContext> for Hears {
    async fn handle(&self, _: &ModuleContext, _: &EventEnvelope) -> Result<(), JobError> {
        Ok(())
    }
}

#[async_trait]
impl EventConsumer<ModuleContext, LetterRead> for Hears {
    async fn consume(
        &self,
        _: &ModuleContext,
        _: LetterRead,
        _: &EventEnvelope,
    ) -> Result<(), JobError> {
        Ok(())
    }
}

impl Module for Hears {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("hears")
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), "Hears", "Listens to letters.", VERSION)
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        let name = TaskName::from_static("hear");
        vec![ConsumerDecl::of::<LetterRead>(name, Self)]
    }

    fn listeners(&self) -> Vec<ListenerDecl<ModuleContext>> {
        let name = TaskName::from_static("hear");
        vec![ListenerDecl::new(name, Audience::Webhooks, Self, Self)]
    }
}

#[test]
fn a_consumer_and_a_listener_have_names_of_their_own() {
    let expected = "consumer hear is declared twice";
    assert_eq!(module_problems(&Hears, &VERSION), [expected]);
}
