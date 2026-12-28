// SPDX-License-Identifier: Apache-2.0
//! What an automation can do.

use ever_pinler_catalog_api::{Field, Fields, Named};
use ever_pinler_core::contract::{Answer, ContractRef, Resend};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, EventType};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::described::ActionDescribed;
use crate::form::{Settings, SettingsForm};
use crate::step::{DropPrepared, PrepareStep, Prepared, RunStep, StepResult, check_key};
use crate::words::{mistake, problem_of_words, wrong_answer};

/// What a step did wrong that costs money and never said so.
const COSTS_NOTHING: &str = "it costs money, and is declared as one that does not";

/// Something an automation can do: `automation.action@1`. The engine asks the module that declared this what a step means,
/// and to do it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActionDecl {
    /// Its name, such as `emails.send`. An automation keeps it.
    pub name: DeclName,
    /// What a person reads in the list, such as "Send an e-mail".
    pub words: String,
    /// What a person can set.
    pub form: SettingsForm,
    /// What it does at most.
    pub effect: Effect,
    /// Whether it can cost money, whatever else it does: a mail with a sentence that a model writes does both.
    #[serde(default)]
    pub costs_money: bool,
    /// Where it runs.
    pub runs: Runs,
    /// Whether it is about a person. Such a step cannot follow a start without one.
    pub needs_person: bool,
    /// Whether it can make ready what a person reads before the yes, up to 3 days ahead.
    #[serde(default)]
    pub prepares: bool,
    /// What it tells the steps behind it, such as whether a tool found something.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub gives: Named<Field>,
    /// The starts it can set off, such as `people.tag-added`. Which values it sets depends on the settings, see
    /// [`ActionDescribed::sets_off`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets_off: Vec<DeclName>,
    /// The events that end a step that [waits](StepResult::Waits). They can be of another module, such as the mail that left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended_by: Vec<EventType>,
    /// Whether a step that runs outside may be asked again with the same key when its answer was lost. After
    /// [`Resend::Never`] nobody knows whether it was done: the engine writes [`NotKnown`](StepResult::NotKnown) itself, and the
    /// person goes on.
    pub resend: Resend,
}

/// What a step does at most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    /// Somebody outside gets something. An automation with such a step starts only after a person said yes to it.
    Sends,
    /// It changes what Pinler knows. It can ask somebody outside for that, such as a tool, and says then what
    /// [leaves](ActionDescribed::leaves).
    Changes,
    /// The team sees something, and nobody else. Nothing about a person leaves Pinler.
    NothingOutside,
}

/// Where a step runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Runs {
    /// In the transaction of the engine, so the step and the next due time are written together or not at all. It asks nothing
    /// outside of the database.
    Inside,
    /// In a job of its own, such as a tool or a plugin.
    Outside,
}

/// What the engine asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ActionAsked {
    /// What does a step with these settings do?
    Describe {
        /// The project of the automation.
        project: ProjectId,
        /// What a person set so far. They can be wrong.
        settings: Settings,
    },
    /// Make ready what a person reads before the yes. Asked only of one that [`prepares`](ActionDecl::prepares), and once more
    /// when somebody wants other words. It is asked outside of a transaction, also of one that runs [`Inside`](Runs::Inside),
    /// because a model may write the words. When the answer is lost, it is asked again.
    Prepare(Box<PrepareStep>),
    /// Let go of what was made ready: the person left, or nobody said yes. Asked in the transaction of the engine, and as
    /// often as it likes. What it did cost stays counted.
    Drop(Box<DropPrepared>),
    /// Do it. One that runs [`Inside`](Runs::Inside) is asked in the transaction of the engine.
    Run(Box<RunStep>),
}

/// What the module answers, each to its question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ActionTold {
    /// What the step does.
    Described(ActionDescribed),
    /// It is ready to be read.
    Prepared(Prepared),
    /// It is gone, or was gone before.
    Dropped,
    /// What came of it.
    Ran(StepResult),
}

impl Declaration for ActionDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("automation.action", 1);
    type Asked = ActionAsked;
    type Answer = ActionTold;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::from_iter(problem_of_words(&self.words));
        problems.extend(self.form.problems());
        if self.effect == Effect::Sends && self.runs == Runs::Outside {
            problems.push("it sends, so it has to run inside the transaction".to_owned());
        }
        if self.effect == Effect::Sends && !self.needs_person {
            problems.push("it sends, so it needs a person".to_owned());
        }
        problems
    }
}

impl ActionDecl {
    /// Whether a description is what the declaration says.
    pub fn check(&self, described: &ActionDescribed) -> Answer<()> {
        let wrong = |what: &str| Err(mistake("wrong_description", &self.name, what));
        if described.sends.is_some() && self.effect != Effect::Sends {
            return wrong("it sends, and is declared as one that does not");
        }
        let is_silent = described.sends.is_none() && described.problems.is_empty();
        if self.effect == Effect::Sends && is_silent {
            return wrong("it sends, and says neither what nor what is missing for it");
        }
        if let Some(why) = described
            .sends
            .as_ref()
            .and_then(|sends| sends.mistake(described))
        {
            return wrong(why);
        }
        if !self.costs_money && !described.highest_cost.is_nothing() {
            return wrong(COSTS_NOTHING);
        }
        if self.effect == Effect::NothingOutside && !described.leaves.is_empty() {
            return wrong(
                "it tells somebody outside about a person, and is declared as one that does not",
            );
        }
        let mut starts = described.sets_off.iter().map(|one| &one.start);
        match starts.find(|start| !self.sets_off.contains(start)) {
            None => Ok(()),
            Some(start) => wrong(&format!("it sets off {start}, which it does not declare")),
        }
    }

    /// Whether this step may run. The engine asks this before it calls the module, and the module once more. What a step costs
    /// is not in it, so only [`ActionDescribed::is_still`] sees one that costs money without a yes.
    pub fn check_step(&self, step: &RunStep) -> Answer<()> {
        self.check_asked(step)?;
        self.check_yes(step)
    }

    /// Whether this step may be made ready. It comes before the yes, so it asks for none.
    pub fn check_prepare(&self, asked: &PrepareStep) -> Answer<()> {
        let refused = |what: &str| Err(mistake("wrong_question", &self.name, what));
        if !self.prepares {
            return refused("it makes nothing ready");
        }
        if asked.wording == 0 {
            return refused("the first wording is 1");
        }
        self.check_asked(&asked.step)
    }

    /// What holds for a step whether somebody said yes or not.
    fn check_asked(&self, step: &RunStep) -> Answer<()> {
        let refused = |code, what: &str| Err(mistake(code, &self.name, what));
        check_key(&step.key)?;
        if self.needs_person && step.contact.is_none() {
            return refused("no_person", "it needs a person");
        }
        match self.form.check(&step.settings).first() {
            None => Ok(()),
            Some(problem) => {
                let what = format!("{} {}", problem.path, problem.message);
                refused("wrong_settings", &what)
            }
        }
    }

    /// Whether a step has the yes it needs, and whether that yes is for what it sends.
    fn check_yes(&self, step: &RunStep) -> Answer<()> {
        let refused = |code, what: &str| Err(mistake(code, &self.name, what));
        let sends = self.effect == Effect::Sends;
        if !sends && step.leaves.is_empty() {
            return Ok(());
        }
        let Some(approval) = &step.approval else {
            return refused("not_ready", "nobody said yes to it");
        };
        if !sends {
            return Ok(());
        }
        let (Some(sends), Some(contact)) = (&step.sends, step.contact) else {
            return refused("not_ready", "it sends, and the step does not say what");
        };
        // What was made ready goes out as it is, so the yes is for its words and not for the text they came from.
        let texts = match &step.prepared {
            Some(prepared) => std::slice::from_ref(&prepared.mark),
            None => sends.texts.as_slice(),
        };
        let is_covered = |text| approval.covers_message(text, contact, &sends.sender.mark);
        if texts.is_empty() || !texts.iter().all(is_covered) {
            return refused("not_approved", "the yes is for something else");
        }
        Ok(())
    }

    /// Whether what was made ready is what the declaration says.
    pub fn check_prepared(&self, prepared: &Prepared) -> Answer<()> {
        if self.costs_money || prepared.cost.is_nothing() {
            return Ok(());
        }
        Err(mistake("wrong_result", &self.name, COSTS_NOTHING))
    }

    /// Whether a result is what the declaration says.
    pub fn check_result(&self, result: &StepResult) -> Answer<()> {
        let wrong = |what: &str| Err(mistake("wrong_result", &self.name, what));
        let names_nothing = matches!(
            result,
            StepResult::Done { record: None, .. } | StepResult::NotKnown { record: None, .. }
        );
        if self.effect == Effect::Sends && names_nothing {
            return wrong("it sends, and does not name the mail");
        }
        match result {
            StepResult::Done { cost, .. } if !self.costs_money && !cost.is_nothing() => {
                wrong(COSTS_NOTHING)
            }
            StepResult::Done { values, .. } => {
                let problems = Fields::of(self.gives.clone()).problems(values);
                match problems.first() {
                    None => Ok(()),
                    Some(problem) => wrong(&format!("{} {}", problem.path, problem.message)),
                }
            }
            StepResult::Waits { .. } if self.ended_by.is_empty() => {
                wrong("it waits, and declares no event that ends it")
            }
            _ => Ok(()),
        }
    }
}

impl ActionTold {
    /// The answer to [`ActionAsked::Describe`] from the step with this name.
    pub fn described(self, name: &DeclName) -> Answer<ActionDescribed> {
        match self {
            Self::Described(described) => Ok(described),
            _ => Err(wrong_answer(name)),
        }
    }

    /// The answer to [`ActionAsked::Prepare`] from the step with this name.
    pub fn prepared(self, name: &DeclName) -> Answer<Prepared> {
        match self {
            Self::Prepared(prepared) => Ok(prepared),
            _ => Err(wrong_answer(name)),
        }
    }

    /// The answer to [`ActionAsked::Drop`] from the step with this name.
    pub fn dropped(self, name: &DeclName) -> Answer<()> {
        match self {
            Self::Dropped => Ok(()),
            _ => Err(wrong_answer(name)),
        }
    }

    /// The answer to [`ActionAsked::Run`] from the step with this name.
    pub fn ran(self, name: &DeclName) -> Answer<StepResult> {
        match self {
            Self::Ran(result) => Ok(result),
            _ => Err(wrong_answer(name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_approvals_api::{
        Approval, Approver, Covers, Fingerprint, People, PersonMark, PurposeKind, approval_outdated,
    };
    use ever_pinler_catalog_api::FieldKind;
    use ever_pinler_core::actor::Actor;
    use ever_pinler_core::id::ContactId;
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_core::problem::FieldProblem;
    use ever_pinler_core::record::{Cause, RecordRef};
    use ever_pinler_inbox_api::{GroupId, SenderId};
    use ever_pinler_subscribers_api::AudienceId;
    use serde_json::json;
    use time::OffsetDateTime;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::{Cost, KEY_LENGTH, LeavesPinler, Sends, SetOff, StepSender};

    const AT: OffsetDateTime = datetime!(2026-12-01 09:00 UTC);

    fn text(title: &str) -> Field {
        Field::new(FieldKind::String, title)
    }

    fn send() -> ActionDecl {
        ActionDecl {
            name: DeclName::from_static("emails.send"),
            words: "Send an e-mail".to_owned(),
            form: SettingsForm::none().needs("email", text("E-mail")),
            effect: Effect::Sends,
            costs_money: false,
            runs: Runs::Inside,
            needs_person: true,
            prepares: true,
            gives: Named::default(),
            sets_off: Vec::new(),
            ended_by: vec![EventType::from_static("delivery.message.sent.v1")],
            resend: Resend::Safe,
        }
    }

    fn find() -> ActionDecl {
        let found = Field::new(FieldKind::Boolean, "Something was found");
        ActionDecl {
            name: DeclName::from_static("toolbox.run"),
            words: "Run a tool".to_owned(),
            effect: Effect::Changes,
            costs_money: true,
            runs: Runs::Outside,
            needs_person: false,
            prepares: false,
            gives: Named::from_iter([("found".to_owned(), found)]),
            sets_off: vec![DeclName::from_static("people.tag-added")],
            ended_by: Vec::new(),
            ..send()
        }
    }

    /// A mail with a sentence that a model writes for each person.
    fn write_and_send() -> ActionDecl {
        ActionDecl {
            costs_money: true,
            ..send()
        }
    }

    /// A row for the team.
    fn note() -> ActionDecl {
        ActionDecl {
            name: DeclName::from_static("tracker.note"),
            words: "Write a task for the team".to_owned(),
            effect: Effect::NothingOutside,
            runs: Runs::Inside,
            costs_money: false,
            ..find()
        }
    }

    fn told_outside() -> Vec<LeavesPinler> {
        vec![LeavesPinler {
            to: "api.example.com".to_owned(),
            facts: vec![DeclName::from_static("people.email")],
        }]
    }

    fn mark(byte: u8) -> Fingerprint {
        Fingerprint::from([byte; 32])
    }

    fn describes(purpose: PurposeKind) -> ActionDescribed {
        ActionDescribed {
            sentence: "Send the e-mail Three things to try first".to_owned(),
            problems: Vec::new(),
            asks_each: purpose.is_a_letter(),
            sends: Some(Sends {
                purpose,
                texts: vec![mark(1)],
                sender: StepSender {
                    id: SenderId(Uuid::from_u128(2)),
                    mark: mark(2),
                },
                audience: (purpose == PurposeKind::Marketing)
                    .then_some(AudienceId(Uuid::from_u128(3))),
            }),
            sets_off: Vec::new(),
            highest_cost: Cost::Free,
            leaves: Vec::new(),
        }
    }

    /// A step whose settings are not complete.
    fn unfinished(purpose: PurposeKind) -> ActionDescribed {
        ActionDescribed {
            problems: vec![FieldProblem {
                path: "email".to_owned(),
                message: "has no text yet".to_owned(),
            }],
            ..describes(purpose)
        }
    }

    /// What the step of a [mail](send) sends.
    fn sends() -> Option<Sends> {
        describes(PurposeKind::Marketing).sends
    }

    fn quiet() -> ActionDescribed {
        ActionDescribed {
            sends: None,
            ..describes(PurposeKind::Marketing)
        }
    }

    fn step() -> RunStep {
        let covers = Covers {
            people: Some(People::WhoEnters {
                rule: mark(5),
                most_a_day: None,
            }),
            sender: Some(mark(2)),
            plan: Some(mark(6)),
            ..Covers::texts(vec![mark(1), mark(9)])
        };
        let approval = Approval::issue(covers, mark(3), Approver::LocalOwner, AT);
        let ours = |kind| {
            let (module, kind) = (
                ModuleId::from_static("automation"),
                RecordKind::from_static(kind),
            );
            RecordRef::new(module, kind, Uuid::from_u128(7))
        };
        RunStep {
            key: "automation:7:s2:1".to_owned(),
            project: ProjectId(Uuid::from_u128(1)),
            contact: Some(ContactId(Uuid::from_u128(2))),
            what_for: ours("enrolment"),
            owner: None,
            group: None,
            settings: serde_json::from_value(json!({ "email": "e1" })).expect("settings"),
            given: Settings::new(),
            approval: Some(approval),
            sends: sends(),
            highest_cost: Cost::Free,
            leaves: Vec::new(),
            prepared: None,
            actor: Actor::LocalOwner,
            cause: Cause::by(ours("automation"), None),
        }
    }

    fn code(checked: Answer<()>) -> Result<(), (String, String)> {
        checked.map_err(|mistake| (mistake.code.into_owned(), mistake.log))
    }

    fn mistaken(code: &str, log: &str) -> Result<(), (String, String)> {
        Err((code.to_owned(), log.to_owned()))
    }

    #[test]
    fn a_step_is_declared_and_says_what_contradicts_itself() {
        assert_eq!(ActionDecl::DECLARATION.to_string(), "automation.action@1");
        for fine in [send(), find(), note(), write_and_send()] {
            assert_eq!(fine.problems(), [] as [&str; 0]);
        }
        let wrong = ActionDecl {
            words: " ".to_owned(),
            form: SettingsForm::none().with("email", text("")),
            runs: Runs::Outside,
            needs_person: false,
            ..send()
        };
        let expected = [
            "its words need 1 to 120 characters",
            "the setting email has no title",
            "it sends, so it has to run inside the transaction",
            "it sends, so it needs a person",
        ];
        assert_eq!(wrong.problems(), expected);
    }

    #[test]
    fn a_description_is_held_to_the_declaration() {
        let costly = |cost| ActionDescribed {
            highest_cost: cost,
            ..quiet()
        };
        let costly_mail = ActionDescribed {
            highest_cost: Cost::MicroUsd(900),
            ..describes(PurposeKind::Marketing)
        };
        let open = || ActionDescribed {
            leaves: told_outside(),
            ..quiet()
        };
        let tags = |start| ActionDescribed {
            sets_off: vec![SetOff {
                start: DeclName::from_static(start),
                values: Settings::new(),
            }],
            ..quiet()
        };
        let table = [
            (find(), costly(Cost::MicroUsd(5)), Ok(())),
            (find(), costly(Cost::NotMeasured), Ok(())),
            (note(), costly(Cost::MicroUsd(0)), Ok(())),
            (write_and_send(), costly_mail.clone(), Ok(())),
            (find(), tags("people.tag-added"), Ok(())),
            (
                find(),
                describes(PurposeKind::Marketing),
                Err("it sends, and is declared as one that does not"),
            ),
            (note(), quiet(), Ok(())),
            (find(), open(), Ok(())),
            (
                note(),
                open(),
                Err(
                    "it tells somebody outside about a person, and is declared as one that does not",
                ),
            ),
            (send(), costly_mail, Err(COSTS_NOTHING)),
            (note(), costly(Cost::MicroUsd(1)), Err(COSTS_NOTHING)),
            (note(), costly(Cost::NotMeasured), Err(COSTS_NOTHING)),
            (
                find(),
                tags("people.segment-left"),
                Err("it sets off people.segment-left, which it does not declare"),
            ),
        ];
        for (decl, described, expected) in table {
            let name = decl.name.clone();
            let expected =
                expected.or_else(|what| mistaken("wrong_description", &format!("{name}: {what}")));
            assert_eq!(code(decl.check(&described)), expected);
        }
    }

    #[test]
    fn what_a_step_sends_holds_together() {
        let unasked = ActionDescribed {
            asks_each: false,
            ..describes(PurposeKind::Outreach)
        };
        let changed = |described: ActionDescribed, change: fn(&mut Sends)| {
            let mut described = described;
            described.sends.iter_mut().for_each(change);
            described
        };
        let marketing = || describes(PurposeKind::Marketing);
        let to_nobody = |sends: &mut Sends| sends.audience = None;
        let to_an_audience = |sends: &mut Sends| sends.audience = Some(AudienceId(Uuid::nil()));
        let without_text = |sends: &mut Sends| sends.texts.clear();
        let sends_nothing = ActionDescribed {
            sends: None,
            ..unfinished(PurposeKind::Marketing)
        };
        let table = [
            (describes(PurposeKind::Marketing), Ok(())),
            (describes(PurposeKind::Outreach), Ok(())),
            (sends_nothing, Ok(())),
            (
                changed(unfinished(PurposeKind::Marketing), without_text),
                Ok(()),
            ),
            (
                unasked,
                Err("it sends letters, and each letter needs a yes of its own"),
            ),
            (
                quiet(),
                Err("it sends, and says neither what nor what is missing for it"),
            ),
            (
                describes(PurposeKind::Service),
                Err(
                    "a service mail needs a reason from the list of delivery, and none of them is an automation",
                ),
            ),
            (
                describes(PurposeKind::Reply),
                Err("an answer names the message it answers, and no step is told of one"),
            ),
            (
                changed(marketing(), to_nobody),
                Err("marketing names its audience, and nothing else has one"),
            ),
            (
                changed(describes(PurposeKind::Outreach), to_an_audience),
                Err("marketing names its audience, and nothing else has one"),
            ),
            (
                changed(marketing(), without_text),
                Err("it sends, and names no text"),
            ),
        ];
        for (described, expected) in table {
            let expected = expected.or_else(|what: &str| {
                mistaken("wrong_description", &format!("emails.send: {what}"))
            });
            assert_eq!(code(send().check(&described)), expected);
        }
    }

    #[test]
    fn whoever_sends_pays_or_tells_outside_needs_a_yes() {
        let asks_each = ActionDescribed {
            asks_each: true,
            ..quiet()
        };
        let costly = |highest_cost| ActionDescribed {
            highest_cost,
            ..quiet()
        };
        let tells = ActionDescribed {
            leaves: told_outside(),
            ..quiet()
        };
        let table = [
            (quiet(), false),
            (costly(Cost::MicroUsd(0)), false),
            (describes(PurposeKind::Marketing), true),
            (asks_each, true),
            (costly(Cost::MicroUsd(1)), true),
            (costly(Cost::NotMeasured), true),
            (tells, true),
        ];
        for (described, needs_yes) in table {
            assert_eq!(described.needs_yes(), needs_yes, "{described:?}");
        }
    }

    #[test]
    fn whoever_sends_names_a_sender() {
        let mut json = serde_json::to_value(describes(PurposeKind::Marketing)).expect("JSON");
        assert!(serde_json::from_value::<ActionDescribed>(json.clone()).is_ok());
        let sends = json["sends"].as_object_mut().expect("what it sends");
        sends.remove("sender").expect("a sender");
        assert!(serde_json::from_value::<ActionDescribed>(json).is_err());
    }

    #[test]
    fn a_step_that_changed_behind_its_settings_needs_a_new_yes() {
        let now = |change: fn(&mut Sends)| {
            let mut described = describes(PurposeKind::Marketing);
            described.sends.iter_mut().for_each(change);
            described
        };
        assert_eq!(now(|_| ()).is_still(&step()), Ok(()));
        let changes: [fn(&mut Sends); 5] = [
            |sends| sends.audience = Some(AudienceId(Uuid::from_u128(4))),
            |sends| sends.sender.id = SenderId(Uuid::from_u128(4)),
            |sends| sends.sender.mark = mark(4),
            |sends| sends.texts = vec![mark(4)],
            |sends| sends.purpose = PurposeKind::Outreach,
        ];
        let mut others = Vec::from_iter(changes.map(now));
        others.push(ActionDescribed {
            leaves: told_outside(),
            ..now(|_| ())
        });
        others.push(quiet());
        for described in others {
            let is_still = described.is_still(&step());
            assert_eq!(is_still, Err(approval_outdated()), "{described:?}");
        }
        let unread = RunStep {
            approval: None,
            sends: None,
            ..step()
        };
        assert_eq!(quiet().is_still(&unread), Ok(()));
        let costs_now = ActionDescribed {
            highest_cost: Cost::MicroUsd(1),
            ..quiet()
        };
        assert_eq!(costs_now.is_still(&unread), Err(approval_outdated()));
        let was_read = |highest_cost| RunStep {
            sends: None,
            highest_cost,
            ..step()
        };
        let was_free = was_read(Cost::MicroUsd(0));
        assert_eq!(costs_now.is_still(&was_free), Err(approval_outdated()));
        let costs_more = ActionDescribed {
            highest_cost: Cost::NotMeasured,
            ..quiet()
        };
        let had_a_price = was_read(Cost::MicroUsd(1));
        assert_eq!(costs_more.is_still(&had_a_price), Ok(()), "the budget");
        assert_eq!(quiet().is_still(&had_a_price), Ok(()), "free by now");
    }

    #[test]
    fn a_step_runs_with_its_key_its_person_and_its_yes() {
        assert_eq!(code(send().check_step(&step())), Ok(()));
        let with_key = |length| RunStep {
            key: "k".repeat(length),
            ..step()
        };
        assert_eq!(code(send().check_step(&with_key(KEY_LENGTH))), Ok(()));
        for length in [0, KEY_LENGTH + 1] {
            let log = format!("a key has 1 to 200 characters, and this one {length}");
            let wrong_key = mistaken("wrong_key", &log);
            assert_eq!(code(send().check_step(&with_key(length))), wrong_key);
        }
        let nobody = RunStep {
            contact: None,
            ..step()
        };
        let no_person = mistaken("no_person", "emails.send: it needs a person");
        assert_eq!(code(send().check_step(&nobody)), no_person);
        assert_eq!(code(find().check_step(&nobody)), Ok(()));
        let unread = RunStep {
            approval: None,
            ..step()
        };
        let not_ready = mistaken("not_ready", "emails.send: nobody said yes to it");
        assert_eq!(code(send().check_step(&unread)), not_ready);
        assert_eq!(code(find().check_step(&unread)), Ok(()));
        let tells = RunStep {
            leaves: told_outside(),
            ..unread
        };
        let not_ready = mistaken("not_ready", "toolbox.run: nobody said yes to it");
        assert_eq!(code(find().check_step(&tells)), not_ready);
        let silent = RunStep {
            sends: None,
            ..step()
        };
        let not_ready = "emails.send: it sends, and the step does not say what";
        let not_ready = mistaken("not_ready", not_ready);
        assert_eq!(code(send().check_step(&silent)), not_ready);
        let others: [fn(&mut Sends); 3] = [
            |sends| sends.texts = vec![mark(1), mark(4)],
            |sends| sends.texts.clear(),
            |sends| sends.sender.mark = mark(4),
        ];
        let not_approved = "emails.send: the yes is for something else";
        let not_approved = mistaken("not_approved", not_approved);
        for change in others {
            let mut other = step();
            other.sends.iter_mut().for_each(change);
            assert_eq!(code(send().check_step(&other)), not_approved);
        }
        let empty = RunStep {
            settings: Settings::new(),
            ..step()
        };
        let wrong_settings = mistaken("wrong_settings", "emails.send: email is missing");
        assert_eq!(code(send().check_step(&empty)), wrong_settings);
    }

    #[test]
    fn a_step_is_made_ready_before_the_yes() {
        let unread = || PrepareStep {
            step: RunStep {
                approval: None,
                ..step()
            },
            wording: 1,
            words: None,
        };
        assert_eq!(code(send().check_prepare(&unread())), Ok(()));
        let other_words = PrepareStep {
            wording: 2,
            words: Some(step().what_for),
            ..unread()
        };
        assert_eq!(code(send().check_prepare(&other_words)), Ok(()));
        let nothing_ready = mistaken("wrong_question", "toolbox.run: it makes nothing ready");
        assert_eq!(code(find().check_prepare(&unread())), nothing_ready);
        let uncounted = PrepareStep {
            wording: 0,
            ..unread()
        };
        let not_first = mistaken("wrong_question", "emails.send: the first wording is 1");
        assert_eq!(code(send().check_prepare(&uncounted)), not_first);
        let mut nobody = unread();
        nobody.step.contact = None;
        let no_person = mistaken("no_person", "emails.send: it needs a person");
        assert_eq!(code(send().check_prepare(&nobody)), no_person);
        let mut empty = unread();
        empty.step.settings.clear();
        let wrong_settings = mistaken("wrong_settings", "emails.send: email is missing");
        assert_eq!(code(send().check_prepare(&empty)), wrong_settings);
    }

    #[test]
    fn a_yes_is_for_the_words_that_were_made_ready() {
        let ready = |byte| Prepared {
            record: step().what_for,
            mark: mark(byte),
            cost: Cost::Free,
        };
        let yes_to = |byte| {
            let covers = Covers {
                people: step().contact.map(|contact| People::One {
                    person: PersonMark::of(contact),
                }),
                sender: Some(mark(2)),
                ..Covers::texts(vec![mark(byte)])
            };
            Approval::issue(covers, mark(3), Approver::LocalOwner, AT)
        };
        let run = |approved, prepared| RunStep {
            approval: Some(yes_to(approved)),
            prepared: Some(ready(prepared)),
            ..step()
        };
        let not_approved = "emails.send: the yes is for something else";
        let not_approved = mistaken("not_approved", not_approved);
        assert_eq!(code(send().check_step(&run(7, 7))), Ok(()));
        assert_eq!(
            code(send().check_step(&run(7, 8))),
            not_approved,
            "new words"
        );
        let the_text = "the text before the names were filled in";
        assert_eq!(
            code(send().check_step(&run(1, 7))),
            not_approved,
            "{the_text}"
        );
        let mut other = run(7, 7);
        other.contact = Some(ContactId(Uuid::from_u128(9)));
        assert_eq!(code(send().check_step(&other)), not_approved, "a person");
    }

    #[test]
    fn what_was_made_ready_costs_what_the_declaration_says() {
        let prepared = |cost| Prepared {
            record: step().what_for,
            mark: mark(4),
            cost,
        };
        let not_said = mistaken("wrong_result", &format!("emails.send: {COSTS_NOTHING}"));
        let table = [
            (Cost::Free, Ok(())),
            (Cost::MicroUsd(700), not_said.clone()),
            (Cost::NotMeasured, not_said),
        ];
        for (cost, of_a_free_one) in table {
            let ready = prepared(cost);
            assert_eq!(code(write_and_send().check_prepared(&ready)), Ok(()));
            assert_eq!(code(send().check_prepared(&ready)), of_a_free_one);
        }
    }

    #[test]
    fn a_result_is_held_to_the_declaration() {
        let done = |values: serde_json::Value| StepResult::Done {
            record: None,
            values: serde_json::from_value(values).expect("an object"),
            cost: Cost::MicroUsd(1200),
            at: AT,
        };
        let waits = StepResult::Waits {
            on: step().what_for,
            until: AT,
        };
        assert_eq!(
            code(find().check_result(&done(json!({ "found": true })))),
            Ok(())
        );
        assert_eq!(code(send().check_result(&waits)), Ok(()));
        let table = [
            (
                done(json!({ "found": "yes" })),
                "found must be true or false",
            ),
            (done(json!({ "more": 1 })), "more is not known here"),
            (waits, "it waits, and declares no event that ends it"),
        ];
        for (result, problem) in table {
            let expected = mistaken("wrong_result", &format!("toolbox.run: {problem}"));
            assert_eq!(code(find().check_result(&result)), expected);
        }
        let mut mail = done(json!({}));
        let nameless = mistaken(
            "wrong_result",
            "emails.send: it sends, and does not name the mail",
        );
        assert_eq!(code(write_and_send().check_result(&mail)), nameless);
        let not_known = StepResult::NotKnown {
            record: None,
            at: AT,
        };
        assert_eq!(code(send().check_result(&not_known)), nameless);
        assert_eq!(code(find().check_result(&not_known)), Ok(()));
        if let StepResult::Done { record, .. } = &mut mail {
            *record = Some(step().what_for);
        }
        assert_eq!(code(write_and_send().check_result(&mail)), Ok(()));
        let not_said = mistaken("wrong_result", &format!("emails.send: {COSTS_NOTHING}"));
        assert_eq!(code(send().check_result(&mail)), not_said);
    }

    #[test]
    fn what_nobody_knows_counts_like_a_mail_that_went() {
        let record = Some(step().what_for);
        let not_known = StepResult::NotKnown { record, at: AT };
        let json = serde_json::to_value(&not_known).expect("JSON");
        assert_eq!(json["not-known"]["at"], "2026-12-01T09:00:00Z");
        for decl in [send(), find()] {
            assert_eq!(code(decl.check_result(&not_known)), Ok(()));
        }
        let done = StepResult::Done {
            record: None,
            values: Settings::new(),
            cost: Cost::Free,
            at: AT,
        };
        let waits = StepResult::Waits {
            on: step().what_for,
            until: AT,
        };
        let left_out = StepResult::LeftOut {
            code: "bounced".to_owned(),
            why: "The address takes no mail.".to_owned(),
        };
        let failed = StepResult::Failed(approval_outdated());
        let table = [
            (not_known, Some(AT)),
            (done, Some(AT)),
            (waits, None),
            (left_out, None),
            (failed, None),
        ];
        for (result, counts_from) in table {
            assert_eq!(result.counts_from(), counts_from, "{result:?}");
        }
    }

    #[test]
    fn an_answer_belongs_to_its_question_and_has_a_json_form() {
        let name = send().name;
        let left_out = StepResult::LeftOut {
            code: "bounced".to_owned(),
            why: "The address takes no mail.".to_owned(),
        };
        let told = ActionTold::Ran(left_out.clone());
        assert_eq!(told.clone().ran(&name), Ok(left_out));
        assert!(told.clone().described(&name).is_err());
        assert!(told.clone().prepared(&name).is_err());
        assert!(told.clone().dropped(&name).is_err());
        assert_eq!(ActionTold::Dropped.dropped(&name), Ok(()));
        let json = serde_json::to_value(&told).expect("JSON");
        assert_eq!(json["ran"]["left-out"]["code"], "bounced");
        let asked = ActionAsked::Run(Box::new(step()));
        let json = serde_json::to_value(&asked).expect("JSON");
        assert_eq!(json["run"]["key"], "automation:7:s2:1");
        assert_eq!(json["run"]["cause"]["depth"], 1);
        assert_eq!(
            (&json["run"]["owner"], &json["run"]["group"]),
            (&json!(null), &json!(null))
        );
        let back: ActionAsked = serde_json::from_value(json).expect("the same question");
        assert_eq!(back, asked);
        let of_a_campaign = RunStep {
            owner: Some(step().cause.record),
            group: Some(GroupId(Uuid::from_u128(8))),
            ..step()
        };
        let json = serde_json::to_value(&of_a_campaign).expect("JSON");
        assert_eq!(json["group"], Uuid::from_u128(8).to_string());
        let back: RunStep = serde_json::from_value(json).expect("the same step");
        assert_eq!(back, of_a_campaign);
    }
}
