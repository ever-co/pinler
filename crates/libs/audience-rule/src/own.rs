// SPDX-License-Identifier: Apache-2.0
//! The fields a module answers for itself, asked before the rest of a rule.
//!
//! The order is always the same: [`CheckedRule::own_questions`] says which module is asked what, [`Held`] takes the
//! answers, and [`CheckedRule::answered`] makes the rule that a backend can be asked. It makes none as long as one answer
//! is missing, so nobody is left out, or let in, because a module was slow.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{OwnAnswers, OwnQuestion, RuleTest, field_not_answered};

use crate::checked::{Asked, CheckedRule, Tree};

/// What one module is asked for a rule, in one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnRequest {
    /// The declaration that answers.
    pub by: DeclName,
    /// The questions, each once.
    pub asked: Vec<OwnQuestion>,
}

/// Whom the questions of a rule hold for, as the modules answered.
#[derive(Debug, Clone, Default)]
pub struct Held {
    answers: HashMap<OwnQuestion, Told>,
}

#[derive(Debug, Clone, Default)]
struct Told {
    /// The pages that came.
    pages: Vec<ContactId>,
    /// Everybody by their id, each once, as soon as the last page came.
    whole: Option<Arc<[ContactId]>>,
}

/// A rule with the answers of the modules that keep some of its fields. Only [`CheckedRule::answered`] makes one, and only
/// this one can be asked.
#[derive(Debug, Clone)]
pub struct AnsweredRule<'a> {
    pub(crate) checked: CheckedRule<'a>,
    pub(crate) whole: Node<'a>,
    /// Each condition alone, in the order of [`CheckedRule::conditions`].
    pub(crate) conditions: Vec<Node<'a>>,
}

/// A rule as a backend is asked it: the fields of modules are the people they named.
#[derive(Debug, Clone)]
pub(crate) enum Node<'a> {
    All(Vec<Node<'a>>),
    Any(Vec<Node<'a>>),
    Not(Box<Node<'a>>),
    Ask(Asked<'a>),
    Held(Arc<[ContactId]>),
}

impl Held {
    /// Takes the answer to these questions, or its next page. An answer that does not fit the questions is a mistake of the
    /// module.
    pub fn take(&mut self, asked: &[OwnQuestion], answers: OwnAnswers) -> Answer<()> {
        let OwnAnswers { held, next } = answers;
        if held.len() != asked.len() {
            let log = format!("{} answers to {} questions", held.len(), asked.len());
            return Err(CallError::permanent("wrong_answer", log));
        }
        for (question, people) in asked.iter().zip(held) {
            let told = self.answers.entry(question.clone()).or_default();
            told.pages.extend(people);
            if next.is_none() {
                told.finish();
            }
        }
        Ok(())
    }

    /// Everybody a test holds for.
    fn of(&self, asked: &Asked<'_>, test: &RuleTest) -> Answer<Arc<[ContactId]>> {
        let told = self.answers.get(&question(asked, test));
        let whole = told.and_then(|told| told.whole.clone());
        whole.ok_or_else(|| field_not_answered(&asked.field.label))
    }
}

impl Told {
    /// Whoever asks about more people than one call takes asks several times, so an answer before this one stays.
    fn finish(&mut self) {
        let mut people = std::mem::take(&mut self.pages);
        people.extend(self.whole.iter().flat_map(|before| before.iter()));
        people.sort_unstable();
        people.dedup();
        self.whole = Some(people.into());
    }
}

impl<'a> CheckedRule<'a> {
    /// What modules have to be asked first, one request for each. Nothing for a rule without a field of theirs.
    #[must_use]
    pub fn own_questions(&self) -> Vec<OwnRequest> {
        let mut requests: BTreeMap<&DeclName, Vec<OwnQuestion>> = BTreeMap::new();
        for asked in self.conditions() {
            let Some(own) = self.fields.own(&asked.field.name) else {
                continue;
            };
            let questions = requests.entry(&own.by).or_default();
            for test in tests_of(asked.test) {
                let question = question(&asked, &test);
                if !questions.contains(&question) {
                    questions.push(question);
                }
            }
        }
        let requests = requests.into_iter();
        requests
            .map(|(by, asked)| OwnRequest {
                by: by.clone(),
                asked,
            })
            .collect()
    }

    /// The rule with the answers of the modules. One that is missing, or whose last page did not come, is an error that is
    /// tried again.
    pub fn answered(self, held: &Held) -> Answer<AnsweredRule<'a>> {
        let whole = self.node(&self.tree, held)?;
        let conditions = self.conditions().into_iter();
        let conditions = conditions.map(|asked| self.condition(asked, held));
        let conditions = conditions.collect::<Answer<_>>()?;
        Ok(AnsweredRule {
            checked: self,
            whole,
            conditions,
        })
    }

    fn node(&self, tree: &Tree<'a>, held: &Held) -> Answer<Node<'a>> {
        let each = |parts: &[Tree<'a>]| -> Answer<Vec<Node<'a>>> {
            parts.iter().map(|part| self.node(part, held)).collect()
        };
        Ok(match tree {
            Tree::All(parts) => Node::All(each(parts)?),
            Tree::Any(parts) => Node::Any(each(parts)?),
            Tree::Not(part) => not(self.node(part, held)?),
            Tree::Where(asked) => self.condition(*asked, held)?,
        })
    }

    /// One condition. For a field of a module it is put together from the single tests here, so that every module gets it
    /// right.
    fn condition(&self, asked: Asked<'a>, held: &Held) -> Answer<Node<'a>> {
        if self.fields.own(&asked.field.name).is_none() {
            return Ok(Node::Ask(asked));
        }
        let holds = |test: &RuleTest| held.of(&asked, test).map(Node::Held);
        let known_but = |test: &RuleTest| -> Answer<Node<'a>> {
            Ok(Node::All(vec![holds(&RuleTest::Known)?, not(holds(test)?)]))
        };
        match asked.test {
            RuleTest::NotKnown => holds(&RuleTest::Known).map(not),
            RuleTest::NoneOf(named) => known_but(&RuleTest::AnyOf(named.clone())),
            RuleTest::NotInLastDays(days) => known_but(&RuleTest::InLastDays(*days)),
            test => holds(test),
        }
    }
}

fn not(node: Node<'_>) -> Node<'_> {
    Node::Not(Box::new(node))
}

/// The single tests a condition is put together from.
fn tests_of(test: &RuleTest) -> Vec<RuleTest> {
    match test {
        RuleTest::NotKnown => vec![RuleTest::Known],
        RuleTest::NoneOf(named) => vec![RuleTest::Known, RuleTest::AnyOf(named.clone())],
        RuleTest::NotInLastDays(days) => vec![RuleTest::Known, RuleTest::InLastDays(*days)],
        test => vec![test.clone()],
    }
}

fn question(asked: &Asked<'_>, test: &RuleTest) -> OwnQuestion {
    OwnQuestion {
        field: asked.field.name.clone(),
        about: asked.about,
        test: test.clone(),
    }
}
