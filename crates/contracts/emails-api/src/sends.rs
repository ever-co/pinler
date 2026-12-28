// SPDX-License-Identifier: Apache-2.0
//! `emails.sends@1`: e-mails for the records of other parts.

use ever_pinler_approvals_api::{Approval, Fingerprint, People};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_delivery_api::{SenderId, SentMessageId, not_approved};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_templates_api::VersionId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::email::{Email, EmailId};
use crate::left_out::LeftOut;
use crate::refusals::check_email;

/// How many e-mails one call reads at most.
pub const MAX_READ: usize = 50;

/// The longest name of an e-mail, in characters.
pub const NAME_LENGTH: usize = 120;

/// The longest reason why something was stopped, in characters.
pub const WHY_LENGTH: usize = 500;

/// How many versions one e-mail has at a time: as many as one yes covers.
const MAX_TEXTS: usize = ever_pinler_approvals_api::MAX_TEXTS;

/// Which e-mails somebody would like to see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhichEmails {
    /// These, at most [`MAX_READ`].
    Ids(Vec<EmailId>),
    /// The ones of these records of another part, at most [`MAX_READ`].
    Records(Vec<RecordRef>),
}

/// The question where some e-mails are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadEmails {
    /// The project.
    pub project: ProjectId,
    /// Which ones.
    pub which: WhichEmails,
}

/// An e-mail for a record of another part, such as a step of a series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenEmail {
    /// The project.
    pub project: ProjectId,
    /// The record it belongs to. A record has one e-mail.
    pub record: RecordRef,
    /// Its name in the list, 1 to [`NAME_LENGTH`] characters.
    pub name: String,
    /// The audience it goes to. The way out in each mail leads out of it.
    pub audience: AudienceId,
    /// Who it comes from.
    pub sender: SenderId,
    /// The versions that may go out, 1 to 50. The figures are counted for each of them, also for one that is not named any
    /// more.
    pub texts: Vec<VersionId>,
    /// Who opens it.
    pub actor: Actor,
}

/// One person who gets an e-mail now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddPerson {
    /// The project.
    pub project: ProjectId,
    /// The e-mail.
    pub email: EmailId,
    /// Who.
    pub contact: ContactId,
    /// Their stay in the series, as its module names it. In one stay a person gets the e-mail once, and in the next one once
    /// more.
    pub stay: Uuid,
    /// The version they get.
    pub version: VersionId,
    /// It does not go out before this time.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub not_before: Option<OffsetDateTime>,
    /// It does not go out after this time.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub not_after: Option<OffsetDateTime>,
    /// The yes of a person to whoever comes in, with this version and the sender of the e-mail.
    pub approval: Approval,
}

/// What became of a person somebody added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Added {
    /// Their mail is queued. Everything that speaks against it is asked again right before it goes out.
    Queued {
        /// The message.
        message: SentMessageId,
        /// Whether it was there before, because somebody asked twice.
        was_there: bool,
    },
    /// They get none in this stay.
    LeftOut(LeftOut),
}

/// Somebody who should not get an e-mail any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TakeOut {
    /// The project.
    pub project: ProjectId,
    /// The e-mail.
    pub email: EmailId,
    /// Who.
    pub contact: ContactId,
    /// Only this stay. Left out: every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stay: Option<Uuid>,
    /// Why, one sentence for whoever looks at it later, 1 to [`WHY_LENGTH`] characters.
    pub why: String,
    /// Who takes them out.
    pub actor: Actor,
}

/// An e-mail that should not go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopEmail {
    /// The project.
    pub project: ProjectId,
    /// The e-mail.
    pub email: EmailId,
    /// Why, one sentence for whoever looks at it later, 1 to [`WHY_LENGTH`] characters.
    pub why: String,
    /// Who stops it.
    pub actor: Actor,
}

/// How many mails do not go because of a call. One that a mail service has in hand still goes and is not in the number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WillNotGo {
    /// How many.
    pub mails: u32,
}

/// Refuses a call that breaks a rule no person can do anything about.
fn wrong_call(code: &'static str, log: impl Into<String>) -> CallError {
    CallError::permanent(code, log.into())
}

fn check_why(why: &str) -> Answer<()> {
    if (1..=WHY_LENGTH).contains(&why.trim().chars().count()) {
        return Ok(());
    }
    let log = format!("whoever stops something says why, in 1 to {WHY_LENGTH} characters");
    Err(wrong_call("wrong_call", log))
}

impl ReadEmails {
    /// Refuses more than [`MAX_READ`]. Whoever fills the contract asks this first, here and below.
    pub fn check(&self) -> Answer<()> {
        let count = match &self.which {
            WhichEmails::Ids(ids) => ids.len(),
            WhichEmails::Records(records) => records.len(),
        };
        if count <= MAX_READ {
            return Ok(());
        }
        let log = format!("{count} e-mails in one call, at most {MAX_READ} are read");
        Err(wrong_call("too_many", log))
    }
}

impl OpenEmail {
    /// The same without spaces around its name, or what is wrong with it. An e-mail of the module's own page belongs to no
    /// record, so a record of `emails` is a mistake of the caller.
    pub fn check(self) -> Answer<Result<Self, Problem>> {
        if self.record.module == EmailId(self.record.id).record().module {
            return Err(wrong_call("wrong_record", self.record.to_string()));
        }
        let open = Self {
            name: self.name.trim().to_owned(),
            ..self
        };
        let mut wrong = Vec::new();
        let mut add = |path: &str, message: String| {
            let path = path.to_owned();
            wrong.push(FieldProblem { path, message });
        };
        if !(1..=NAME_LENGTH).contains(&open.name.chars().count()) {
            add("name", format!("must have 1 to {NAME_LENGTH} characters"));
        }
        if !(1..=MAX_TEXTS).contains(&open.texts.len()) {
            add("texts", format!("must be 1 to {MAX_TEXTS} texts"));
        }
        Ok(if wrong.is_empty() {
            Ok(open)
        } else {
            Err(check_email(wrong))
        })
    }
}

impl AddPerson {
    /// Refuses a last moment that is not after the first one.
    pub fn check(&self) -> Result<(), Problem> {
        let times = self.not_before.zip(self.not_after);
        if times.is_some_and(|(before, after)| after <= before) {
            let wrong = FieldProblem {
                path: "not_after".to_owned(),
                message: "must be later than `not_before`".to_owned(),
            };
            return Err(check_email(vec![wrong]));
        }
        Ok(())
    }

    /// Whether somebody said yes to this: whoever comes in, the text with this mark and the sender with this one. A yes for
    /// one person or for a list that was fixed is a yes to something else.
    pub fn is_approved(&self, text: &Fingerprint, sender: &Fingerprint) -> Result<(), Problem> {
        let people = self.approval.covers().people.as_ref();
        let is_for_whoever_enters = matches!(people, Some(People::WhoEnters { .. }));
        let covers = self.approval.covers_message(text, self.contact, sender);
        if is_for_whoever_enters && covers {
            Ok(())
        } else {
            Err(not_approved())
        }
    }
}

impl TakeOut {
    /// Refuses one without a reason.
    pub fn check(&self) -> Answer<()> {
        check_why(&self.why)
    }
}

impl StopEmail {
    /// Refuses one without a reason.
    pub fn check(&self) -> Answer<()> {
        check_why(&self.why)
    }
}

contract! {
    /// E-mails for the records of other parts, with one count for all of them.
    ///
    /// The yes to such an e-mail is the one of its record: the module of the record asks a person and hands the approval over
    /// with each person it adds. Nothing goes out without one.
    pub trait EmailSends = "emails.sends" @ 1, Service {
        /// Where these e-mails are and what came of them, in the order they were asked for. One the project does not have is
        /// left out.
        fn read(ReadEmails) -> Vec<Email> as "read", resend Safe;
        /// The e-mail of a record of another part. The first call makes it, and a later one gives it the name, audience,
        /// sender and texts of that call. One that was stopped stays stopped and is refused.
        fn open(in transaction, OpenEmail) -> Result<Email, Problem> as "open", resend Safe;
        /// Queues the mail of one person, once for each stay of theirs. The same person in the same stay gets the first answer
        /// again, whatever else the call says.
        fn add_person(in transaction, AddPerson) -> Result<Added, Problem> as "add-person", resend Safe;
        /// Takes a person out: what waits for them does not go. Somebody who is not in it is fine.
        fn take_out(in transaction, TakeOut) -> WillNotGo as "take-out", resend Safe;
        /// Ends an e-mail. What waits does not go, and nobody comes in any more. One that is over already is fine.
        fn stop(in transaction, StopEmail) -> WillNotGo as "stop", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_approvals_api::{Approver, Covers, PersonMark};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use time::macros::datetime;

    use super::*;

    fn mark(digit: char) -> Fingerprint {
        Fingerprint::parse(digit.to_string().repeat(64)).expect("a fingerprint")
    }

    fn step(module: &'static str) -> RecordRef {
        let kind = RecordKind::from_static("step");
        RecordRef::new(ModuleId::from_static(module), kind, Uuid::from_u128(1))
    }

    fn open() -> OpenEmail {
        OpenEmail {
            project: ProjectId(Uuid::from_u128(2)),
            record: step("automation"),
            name: "  Three things to try first ".to_owned(),
            audience: AudienceId(Uuid::from_u128(3)),
            sender: SenderId(Uuid::from_u128(4)),
            texts: vec![VersionId(Uuid::from_u128(5))],
            actor: Actor::LocalOwner,
        }
    }

    fn added(people: Option<People>) -> AddPerson {
        let covers = Covers {
            people,
            sender: Some(mark('b')),
            ..Covers::texts(vec![mark('a')])
        };
        let at = datetime!(2026-03-02 09:00 UTC);
        AddPerson {
            project: ProjectId(Uuid::from_u128(2)),
            email: EmailId(Uuid::from_u128(6)),
            contact: ContactId(Uuid::from_u128(7)),
            stay: Uuid::from_u128(8),
            version: VersionId(Uuid::from_u128(5)),
            not_before: None,
            not_after: None,
            approval: Approval::issue(covers, mark('c'), Approver::LocalOwner, at),
        }
    }

    #[test]
    fn an_e_mail_has_a_name_and_a_text() {
        let taken = open().check().expect("a call").expect("an e-mail");
        assert_eq!(taken.name, "Three things to try first");
        let wrong = |open: OpenEmail| {
            let refused = open.check().expect("a call").expect_err("refused");
            let paths = refused.errors.into_iter().map(|one| one.path);
            paths.collect::<Vec<String>>()
        };
        let without = OpenEmail {
            name: "  ".to_owned(),
            texts: Vec::new(),
            ..open()
        };
        assert_eq!(wrong(without), ["name", "texts"]);
        let long = OpenEmail {
            name: "a".repeat(NAME_LENGTH + 1),
            texts: vec![VersionId(Uuid::nil()); MAX_TEXTS + 1],
            ..open()
        };
        assert_eq!(wrong(long), ["name", "texts"]);
    }

    #[test]
    fn an_e_mail_belongs_to_no_e_mail() {
        let own = OpenEmail {
            record: step("emails"),
            ..open()
        };
        let refused = own.check().expect_err("a mistake of the caller");
        assert_eq!(refused.code, "wrong_record");
    }

    #[test]
    fn only_a_yes_to_whoever_comes_in_lets_somebody_in() {
        let rule = mark('d');
        let enters = Some(People::WhoEnters {
            rule,
            most_a_day: Some(200),
        });
        let yes = added(enters);
        assert_eq!(yes.is_approved(&mark('a'), &mark('b')), Ok(()));
        for (text, sender) in [('c', 'b'), ('a', 'c')] {
            let refused = yes.is_approved(&mark(text), &mark(sender));
            assert_eq!(refused, Err(not_approved()), "{text} from {sender}");
        }
        let one = People::One {
            person: PersonMark::of(yes.contact),
        };
        let list = People::Snapshot {
            snapshot: Uuid::nil(),
            count: 1,
        };
        for people in [None, Some(one), Some(list)] {
            let refused = added(people.clone()).is_approved(&mark('a'), &mark('b'));
            assert_eq!(refused, Err(not_approved()), "{people:?}");
        }
    }

    #[test]
    fn a_mail_has_a_first_and_a_later_last_moment() {
        let at = datetime!(2026-03-02 09:00 UTC);
        let with = |not_after| AddPerson {
            not_before: Some(at),
            not_after: Some(not_after),
            ..added(None)
        };
        assert_eq!(with(at + time::Duration::SECOND).check(), Ok(()));
        let refused = with(at).check().expect_err("refused");
        assert_eq!(refused.errors[0].path, "not_after");
    }

    #[test]
    fn whoever_stops_something_says_why() {
        let stop = |why: &str| StopEmail {
            project: ProjectId(Uuid::nil()),
            email: EmailId(Uuid::nil()),
            why: why.to_owned(),
            actor: Actor::LocalOwner,
        };
        assert!(stop("The offer is over.").check().is_ok());
        for why in ["", "   ", "a".repeat(WHY_LENGTH + 1).as_str()] {
            let refused = stop(why).check().expect_err("refused");
            assert_eq!(refused.code, "wrong_call");
        }
    }

    #[test]
    fn a_call_reads_at_most_fifty() {
        let ask = |count| ReadEmails {
            project: ProjectId(Uuid::nil()),
            which: WhichEmails::Ids(vec![EmailId(Uuid::nil()); count]),
        };
        assert!(ask(MAX_READ).check().is_ok());
        let refused = ask(MAX_READ + 1).check().expect_err("refused");
        assert_eq!(refused.code, "too_many");
    }
}
