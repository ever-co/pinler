// SPDX-License-Identifier: Apache-2.0
//! A name outside belongs to one event of a build. Two modules that take the same one keep the server from starting, and both
//! events are named.

use ever_pinler_core::name::{EventType, ModuleId, OutsideName, RecordKind};
use ever_pinler_events::{Audience, Event, EventDecl};
use ever_pinler_module_api::{Module, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_receivers_api::OutsideEventDecl;
use ever_pinler_receivers_api::testing::made_up::{LetterRead, letter_read};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const VERSION: Version = Version::new(0, 1, 0);

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct BookRead {
    project_id: ProjectId,
}

impl Event for BookRead {
    const TYPE: EventType = EventType::from_static("books.book.read.v1");
    const DESCRIPTION: &'static str = "Somebody read a book.";
    const AUDIENCES: &'static [Audience] = &[Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.project_id.uuid())
    }
}

fn book_read() -> OutsideEventDecl {
    let read = BookRead {
        project_id: ProjectId(Uuid::from_u128(1)),
    };
    OutsideEventDecl::of(
        &read,
        RecordKind::from_static("book"),
        "Somebody read a book.",
    )
}

struct Sends(&'static str, EventDecl, OutsideEventDecl);

impl Module for Sends {
    fn id(&self) -> ModuleId {
        ModuleId::from_static(self.0)
    }

    fn manifest(&self) -> Manifest {
        let about = "Sends one event that leaves.";
        Manifest::module(self.id(), self.0, about, VERSION).declares::<OutsideEventDecl>()
    }

    fn events(&self) -> Vec<EventDecl> {
        vec![self.1.clone()]
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        registrar.says(self.2.clone());
    }
}

#[test]
fn a_build_knows_how_its_events_read_outside() {
    let registry = Registry::default()
        .module(Sends(
            "letters",
            EventDecl::of::<LetterRead>(),
            letter_read(),
        ))
        .module(Sends("books", EventDecl::of::<BookRead>(), book_read()));
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    assert_eq!(registry.outside_events(), [letter_read(), book_read()]);
}

#[test]
fn two_events_with_one_name_outside_keep_the_server_from_starting() {
    let read = OutsideName::from_static("something.read.v1");
    let letter = letter_read().called(read.clone());
    let book = book_read().called(read);
    let registry = Registry::default()
        .module(Sends("letters", EventDecl::of::<LetterRead>(), letter))
        .module(Sends("books", EventDecl::of::<BookRead>(), book));
    let expected = "something.read.v1 is the outside name of both \
                    letters.letter.read.v1 and books.book.read.v1";
    assert_eq!(registry.problems(&VERSION), [expected]);
}
