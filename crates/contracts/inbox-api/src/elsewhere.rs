// SPDX-License-Identifier: Apache-2.0
//! What waits in another part and shows in the inbox too: an answer that was pasted into a list of letters, somebody who
//! asks for a change where we sent something in.
//!
//! The part keeps its record, and people answer it there. It says so with [`InboxElsewhere`] in the transaction that
//! changes the record. The inbox keeps which record it is, when it changed and whether it waits, and nothing more: title,
//! state and address come from the card of this kind of record, and who it is and one line from an [`ElsewhereDecl`].

use std::collections::BTreeSet;

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// The longest words of a kind, in characters.
pub const WORDS_LENGTH: usize = 60;

/// How many records one question asks for at most.
pub const MAX_ELSEWHERE: usize = 100;

/// How a record of another part stands in the inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShownElsewhere {
    /// The person it is about, when the project knows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// Whether it waits for us.
    pub waits: bool,
    /// When it changed last, for the order of the list.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// A record of another part changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteElsewhere {
    /// The project.
    pub project: ProjectId,
    /// The record. Its module has to declare its kind with an [`ElsewhereDecl`].
    pub record: RecordRef,
    /// How it stands now, or nothing when it does not show any more. A record that is deleted is noted like that too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows: Option<ShownElsewhere>,
}

/// A mistake of the caller: no module declares this kind of record for the inbox.
#[must_use]
pub fn unknown_kind(record: &RecordRef) -> CallError {
    let log = format!(
        "no module declares {}.{} for the inbox",
        record.module, record.kind
    );
    CallError::permanent("unknown_kind", log)
}

contract! {
    /// Records of other parts that show in the inbox. A module that has some uses this contract when it is there, and goes
    /// on without it when it is not.
    pub trait InboxElsewhere = "inbox.elsewhere" @ 1, Service {
        /// Keeps how a record stands now. The last call counts, also one with an older time, and the same call twice
        /// changes nothing. A record that is not there and does not show is no mistake.
        ///
        /// The part writes its own record first and notes it after that, in the same transaction. So of two changes of one
        /// record the second one waits before it notes anything, and the inbox ends with what the part ends with.
        ///
        /// A kind that nobody declares is one: [`unknown_kind`].
        fn note(in transaction, NoteElsewhere) -> Nothing as "note", resend Safe;
    }
}

/// A kind of record that shows in the inbox and is answered in its own part. Its name is the kind of record behind the id
/// of the module, such as `mentions.letter`, and the module declares a card for the same kind: a record without a card is
/// left out of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ElsewhereDecl {
    /// The kind of record.
    pub name: DeclName,
    /// What the list calls one of them, such as "Letter from Mentions".
    pub words: String,
}

/// What the inbox asks about a kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ElsewhereAsked {
    /// Which records show now. It is asked for each project when the inbox is switched on, page after page, in the
    /// transaction that keeps them. Before the first page the inbox removes every row of this kind that the project has,
    /// because nobody noted what ended while it was off. The module holds the records until then by writing each as it is, so a change of one
    /// waits until its row is there.
    Open {
        /// The project.
        project: ProjectId,
        /// The last record of the page before, or nothing for the first one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<Uuid>,
        /// How many at most, up to [`MAX_ELSEWHERE`].
        limit: u16,
    },
    /// Who and what to show for these records, at most [`MAX_ELSEWHERE`]. The inbox asks for the cards of its rows first,
    /// and here only about records whose card this caller got: the words of a person are for those who may open the record.
    /// One that is gone is left out of the answer, and the inbox may take its row away.
    Lines {
        /// The project.
        project: ProjectId,
        /// The records.
        ids: Vec<Uuid>,
    },
}

/// A record that shows now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenElsewhere {
    /// The record.
    pub id: Uuid,
    /// How it stands.
    pub shows: ShownElsewhere,
}

/// What the list shows beside the card of a record. Nothing of it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ElsewhereLine {
    /// The record.
    pub id: Uuid,
    /// Who wrote, as the part shows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    /// One line of what they wrote. A part that does not keep the words has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

/// What the module answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ElsewhereTold {
    /// The records that show, ordered by their ids. An empty page is the end.
    Open(Vec<OpenElsewhere>),
    /// The lines, in any order.
    Lines(Vec<ElsewhereLine>),
}

impl Declaration for ElsewhereDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("inbox.elsewhere-kind", 1);
    type Asked = ElsewhereAsked;
    type Answer = ElsewhereTold;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let length = self.words.chars().count();
        if !self.words.trim().is_empty() && length <= WORDS_LENGTH {
            return Vec::new();
        }
        vec![format!("its words need 1 to {WORDS_LENGTH} characters")]
    }
}

impl ElsewhereDecl {
    /// Whether a record is of this kind.
    #[must_use]
    pub fn is_of(&self, record: &RecordRef) -> bool {
        let (module, kind) = (record.module.as_str(), record.kind.as_str());
        let name = self.name.as_str().split_once('.');
        name.is_some_and(|name| name == (module, kind))
    }
}

impl ElsewhereAsked {
    /// The page that was asked for. An answer that is longer, goes back or is of another question is a mistake of the
    /// module, and the inbox keeps nothing of it.
    pub fn page(&self, told: ElsewhereTold) -> Answer<Vec<OpenElsewhere>> {
        let (Self::Open { after, limit, .. }, ElsewhereTold::Open(page)) = (self, told) else {
            return Err(wrong_answer("it answers another question"));
        };
        if page.len() > usize::from(*limit) {
            let log = format!("{} records, asked for at most {limit}", page.len());
            return Err(wrong_answer(log));
        }
        let mut before = *after;
        for one in &page {
            if before.is_some_and(|before| one.id <= before) {
                return Err(wrong_answer(
                    "the records are not in the order of their ids",
                ));
            }
            before = Some(one.id);
        }
        Ok(page)
    }

    /// The lines that were asked for. A record nobody asked about is a mistake of the module.
    pub fn lines(&self, told: ElsewhereTold) -> Answer<Vec<ElsewhereLine>> {
        let (Self::Lines { ids, .. }, ElsewhereTold::Lines(lines)) = (self, told) else {
            return Err(wrong_answer("it answers another question"));
        };
        let mut asked: BTreeSet<Uuid> = ids.iter().copied().collect();
        if lines.iter().all(|line| asked.remove(&line.id)) {
            return Ok(lines);
        }
        Err(wrong_answer(
            "a record that nobody asked about, or one twice",
        ))
    }
}

fn wrong_answer(log: impl Into<String>) -> CallError {
    CallError::permanent("wrong_answer", log.into())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(1));
    const SHOWN: ShownElsewhere = ShownElsewhere {
        contact: None,
        waits: true,
        at: datetime!(2026-03-02 09:00 UTC),
    };

    fn letters() -> ElsewhereDecl {
        ElsewhereDecl {
            name: DeclName::from_static("mentions.letter"),
            words: "Letter from Mentions".to_owned(),
        }
    }

    fn open(id: u128) -> OpenElsewhere {
        OpenElsewhere {
            id: Uuid::from_u128(id),
            shows: SHOWN,
        }
    }

    fn line(id: u128) -> ElsewhereLine {
        ElsewhereLine {
            id: Uuid::from_u128(id),
            who: Some("Ada Example".to_owned()),
            line: None,
        }
    }

    #[test]
    fn the_service_works_in_the_transaction_of_the_part() {
        let operations = <dyn InboxElsewhere as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        assert_eq!(marks, [("note", Resend::Safe, true)]);
        let name = <dyn InboxElsewhere as Contract>::CONTRACT.to_string();
        assert_eq!(name, "inbox.elsewhere@1");
    }

    #[test]
    fn a_kind_is_the_kind_of_a_record_with_words() {
        let decl = letters();
        assert_eq!(
            ElsewhereDecl::DECLARATION.to_string(),
            "inbox.elsewhere-kind@1"
        );
        assert_eq!(decl.problems(), [] as [&str; 0]);
        for words in [" ".to_owned(), "x".repeat(WORDS_LENGTH + 1)] {
            let wrong = ElsewhereDecl { words, ..letters() };
            assert_eq!(wrong.problems(), ["its words need 1 to 60 characters"]);
        }
        let record = |module, kind| {
            let (module, kind) = (ModuleId::from_static(module), RecordKind::from_static(kind));
            RecordRef::new(module, kind, Uuid::nil())
        };
        assert!(decl.is_of(&record("mentions", "letter")));
        assert!(!decl.is_of(&record("mentions", "page")));
        assert!(!decl.is_of(&record("emails", "letter")));
        let mistake = unknown_kind(&record("emails", "letter"));
        let expected = "no module declares emails.letter for the inbox";
        assert_eq!((&*mistake.code, &*mistake.log), ("unknown_kind", expected));
    }

    #[test]
    fn a_page_goes_on_where_the_last_one_ended() {
        let asked = |after: Option<u128>| ElsewhereAsked::Open {
            project: PROJECT,
            after: after.map(Uuid::from_u128),
            limit: 2,
        };
        let page = |ids: &[u128]| ElsewhereTold::Open(ids.iter().copied().map(open).collect());
        let good = asked(Some(3)).page(page(&[4, 7]));
        assert_eq!(good, Ok(vec![open(4), open(7)]));
        assert_eq!(asked(None).page(page(&[])), Ok(Vec::new()));
        let table = [
            (
                asked(None),
                page(&[1, 2, 3]),
                "3 records, asked for at most 2",
            ),
            (
                asked(None),
                page(&[2, 1]),
                "the records are not in the order of their ids",
            ),
            (
                asked(None),
                page(&[2, 2]),
                "the records are not in the order of their ids",
            ),
            (
                asked(Some(3)),
                page(&[3]),
                "the records are not in the order of their ids",
            ),
            (
                asked(None),
                ElsewhereTold::Lines(Vec::new()),
                "it answers another question",
            ),
        ];
        for (asked, told, expected) in table {
            let mistake = asked.page(told).expect_err("a mistake");
            assert_eq!((&*mistake.code, &*mistake.log), ("wrong_answer", expected));
        }
    }

    #[test]
    fn a_line_belongs_to_a_record_that_was_asked_about() {
        let asked = ElsewhereAsked::Lines {
            project: PROJECT,
            ids: [1, 2].map(Uuid::from_u128).to_vec(),
        };
        let lines = |ids: &[u128]| ElsewhereTold::Lines(ids.iter().copied().map(line).collect());
        assert_eq!(asked.lines(lines(&[2])), Ok(vec![line(2)]), "one is gone");
        for wrong in [lines(&[3]), lines(&[1, 1]), ElsewhereTold::Open(Vec::new())] {
            assert_eq!(
                asked.lines(wrong).expect_err("a mistake").code,
                "wrong_answer"
            );
        }
        let json = json!({ "lines": { "project": PROJECT, "ids": [Uuid::from_u128(1), Uuid::from_u128(2)] } });
        assert_eq!(serde_json::to_value(&asked).expect("JSON"), json);
        let json = json!({ "lines": [{ "id": Uuid::from_u128(1), "who": "Ada Example" }] });
        assert_eq!(serde_json::to_value(lines(&[1])).expect("JSON"), json);
    }
}
