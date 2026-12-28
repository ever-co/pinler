// SPDX-License-Identifier: Apache-2.0
//! Messages for tests, each with a proof and a yes that fit it.

use ever_pinler_approvals_api::{
    Approval, Approver, Covers, Fingerprint, People, PersonMark, PurposeKind,
};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::{
    Conversation, ConversationId, ConversationKind, ConversationState, LastWord, ReplyProof,
    SenderId, ThreadMessageId,
};
use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{
    AllowsMail, Basis, Contact, KnownSource, OutreachProof, Profile, Source, SourceKind,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{
    AudienceId, ConsentProof, Membership, MembershipId, MembershipState,
};
use ever_pinler_templates_api::{FinishedMessage, GoesTo, MessageParts, NumberedLink, Part};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};

use crate::{AfterLostAnswer, MarketingProof, NewMessage, Purpose, ServiceReason, To};

/// Somebody who writes to somebody.
#[derive(Debug, Clone)]
pub struct Letters {
    /// The project that writes.
    pub project: ProjectId,
    /// Its sender.
    pub sender: SenderId,
    /// The mark of the sender.
    pub sender_mark: Fingerprint,
    /// The audience of its newsletter.
    pub audience: AudienceId,
    /// Who gets it.
    pub contact: ContactId,
}

/// A fingerprint for a test: another text has another one. It is no hash.
#[must_use]
pub fn test_mark(text: &str) -> Fingerprint {
    let number = text.bytes().fold(7_u128, |number, byte| {
        number.wrapping_mul(1_000_003).wrapping_add(byte.into())
    });
    Fingerprint::parse(format!("{number:064x}")).expect("64 digits")
}

/// A message with this text and the footer of this purpose. Marketing has its way out.
#[must_use]
pub fn finished(purpose: PurposeKind, text: &str) -> FinishedMessage {
    let mut parts = MessageParts {
        subject: "A word from Acme".to_owned(),
        preview: String::new(),
        text: vec![Part::Ready(text.to_owned())],
        html: vec![Part::Ready(format!("<p>{text}</p>"))],
        links: Vec::new(),
        footer: purpose,
        mark: test_mark(text),
        version: None,
        language: None,
    };
    if purpose == PurposeKind::Marketing {
        parts.text.push(Part::Link(1));
        parts.html.push(Part::Link(1));
        parts.links.push(NumberedLink {
            goes_to: GoesTo::WayOut,
        });
    }
    FinishedMessage::from_parts(parts).expect("a message")
}

/// A record a message belongs to.
#[must_use]
pub fn test_record(number: u64) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("emails"),
        RecordKind::from_static("email"),
    );
    RecordRef::new(module, kind, CountedIds::nth(0xE3A_0000 + number))
}

impl Letters {
    /// A yes to this text, from this sender to this person.
    #[must_use]
    pub fn approval(&self, text: &str) -> Approval {
        self.approval_of(Covers {
            people: Some(People::One {
                person: PersonMark::of(self.contact),
            }),
            sender: Some(self.sender_mark.clone()),
            ..Covers::texts(vec![test_mark(text)])
        })
    }

    /// A yes to exactly this.
    #[must_use]
    pub fn approval_of(&self, covers: Covers) -> Approval {
        Approval::issue(
            covers,
            test_mark("the whole of it"),
            Approver::LocalOwner,
            TEST_NOW,
        )
    }

    /// That they joined the audience.
    #[must_use]
    pub fn consent(&self) -> ConsentProof {
        let membership = Membership {
            id: MembershipId(self.contact.0),
            audience: self.audience,
            contact: self.contact,
            state: MembershipState::Subscribed,
            language: None,
            since: TEST_NOW,
        };
        ConsentProof::issue(self.project, &membership).expect("subscribed")
    }

    /// That their address was read on a page of their company.
    #[must_use]
    pub fn source(&self) -> OutreachProof {
        self.source_of(Basis::BusinessContact)
    }

    /// The same on another ground.
    #[must_use]
    pub fn source_of(&self, basis: Basis) -> OutreachProof {
        let source = Source {
            kind: SourceKind::Page,
            place: "https://bakery.example.com/team".to_owned(),
            host: Some("bakery.example.com".to_owned()),
            at: TEST_NOW,
            basis,
            allows_mail: AllowsMail::Yes,
        };
        let contact = Contact {
            id: self.contact,
            also: Vec::new(),
            address: Some(Address::parse("ines@bakery.example.com").expect("an address")),
            elsewhere: Vec::new(),
            profile: Profile::default(),
            tags: Vec::new(),
            sources: vec![KnownSource {
                source,
                brought_address: true,
            }],
            example: false,
            known_since: TEST_NOW,
            changed_at: TEST_NOW,
        };
        OutreachProof::issue(self.project, &contact).expect("a source")
    }

    /// That they wrote to us.
    #[must_use]
    pub fn word(&self) -> ReplyProof {
        let conversation = Conversation {
            id: ConversationId(CountedIds::nth(0xC0_0001)),
            project: self.project,
            contact: self.contact,
            record: test_record(1),
            kind: ConversationKind::Mail,
            title: "A letter".to_owned(),
            state: ConversationState::Yours,
            given_to: None,
            waits_since: Some(TEST_NOW),
            away_until: None,
            last_at: TEST_NOW,
            last_word: Some(LastWord {
                message: ThreadMessageId(CountedIds::nth(0x3E5_0001)),
                at: TEST_NOW,
                sorted: None,
            }),
        };
        ReplyProof::issue(&conversation, None).expect("they wrote")
    }

    /// A purpose of this kind with its proof, and a yes to this text.
    #[must_use]
    pub fn purpose(&self, kind: PurposeKind, text: &str) -> Purpose {
        let approval = self.approval(text);
        match kind {
            PurposeKind::Service => Purpose::Service {
                reason: ServiceReason::ConfirmSignUp,
                asked_at: None,
            },
            PurposeKind::Marketing => Purpose::Marketing {
                proof: MarketingProof::Consent(self.consent()),
                approval,
            },
            PurposeKind::Outreach => Purpose::Outreach {
                proof: self.source(),
                approval,
            },
            PurposeKind::Reply => Purpose::Reply {
                proof: self.word(),
                approval,
            },
        }
    }

    /// A message with this text for this purpose. Its key is the text, and its record the first one.
    #[must_use]
    pub fn message(&self, kind: PurposeKind, text: &str) -> NewMessage {
        let purpose = self.purpose(kind, text);
        let conversation = match &purpose {
            Purpose::Reply { proof, .. } => Some(proof.conversation()),
            _ => None,
        };
        NewMessage {
            key: format!("emails:test:{text}"),
            project: self.project,
            sender: self.sender,
            to: To::Contact(self.contact),
            purpose,
            message: finished(kind, text),
            record: test_record(1),
            group: None,
            not_before: None,
            not_after: None,
            conversation,
            reminds_of: None,
            answers: None,
            older: Vec::new(),
            owner: None,
            after_lost_answer: AfterLostAnswer::Leave,
        }
    }
}
