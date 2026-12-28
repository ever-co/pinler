// SPDX-License-Identifier: Apache-2.0
//! What modules declare for a feature that works with all of them, and how that feature asks.
//!
//! The contract crate of the feature says what is declared, asked and answered: a [`Declaration`]. A module declares with
//! [`ServiceRegistrar::declares`](crate::ServiceRegistrar::declares), and the feature asks with
//! [`ModuleContext::declared`]. Each answer is made in the context of the module that declared it. The one who asks gets
//! the answers and never that context.

use std::any::Any;
use std::marker::PhantomData;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, ModuleId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::ApiResult;
use futures_util::future::join_all;

use crate::context::ModuleContext;
use crate::directory::Unavailable;
use crate::module::{Module, ServiceRegistrar};
use crate::others::{Neighbour, in_time};

/// Answers for a declaration of its module.
#[async_trait]
pub trait Answers<D: Declaration>: Send + Sync + 'static {
    /// The answer for a workspace, made in the context of its own module. What the module must not say is left out by the
    /// module: the one who asks shows what comes.
    async fn answer(
        &self,
        cx: &ModuleContext,
        scope: &TenantScope,
        asked: &D::Asked,
    ) -> ApiResult<D::Answer>;

    /// The answer made inside the transaction of the one who asks, so that both changes are kept or neither. Where a module
    /// does not say how, it cannot be asked in this way.
    async fn answer_within(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        asked: &D::Asked,
    ) -> ApiResult<D::Answer> {
        let _ = (cx, txn, asked);
        let refused = format!("{} does not work inside a transaction", D::DECLARATION);
        Err(Unavailable::failed(refused).into())
    }
}

/// Of a declaration that says everything with its value.
struct SaysItAll;

#[async_trait]
impl<D: Declaration<Answer = Nothing>> Answers<D> for SaysItAll {
    async fn answer(&self, _: &ModuleContext, _: &TenantScope, _: &D::Asked) -> ApiResult<Nothing> {
        Ok(Nothing {})
    }
}

/// One declaration with whoever answers for it.
struct Entry<D> {
    what: D,
    answers: Arc<dyn Answers<D>>,
}

/// A declaration of any kind, as the registrar keeps it.
pub(crate) struct AnyDeclaration {
    /// Its kind.
    pub(crate) kind: ContractRef,
    /// Its own name.
    pub(crate) name: DeclName,
    /// What contradicts itself in it.
    pub(crate) problems: Vec<String>,
    entry: Box<dyn Any + Send>,
}

impl AnyDeclaration {
    fn new<D: Declaration>(what: D, answers: Arc<dyn Answers<D>>) -> Self {
        Self {
            kind: D::DECLARATION,
            name: what.name().clone(),
            problems: what.problems(),
            entry: Box::new(Entry { what, answers }),
        }
    }
}

impl std::fmt::Debug for AnyDeclaration {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} {}", self.kind, self.name)
    }
}

impl ServiceRegistrar {
    /// Declares something for a feature, with whoever answers when that feature asks.
    pub fn declares<D: Declaration>(&mut self, what: D, answers: impl Answers<D>) {
        self.keep(AnyDeclaration::new(what, Arc::new(answers)));
    }

    /// Declares something that is said once and for all, such as the name and the kind of a fact.
    pub fn says<D: Declaration<Answer = Nothing>>(&mut self, what: D) {
        self.keep(AnyDeclaration::new(what, Arc::new(SaysItAll)));
    }
}

/// What a module declares, of every kind.
pub(crate) fn declarations_of(module: &dyn Module) -> Vec<AnyDeclaration> {
    let mut registrar = ServiceRegistrar::default();
    module.services(&mut registrar);
    registrar.into_declarations()
}

/// What a module declares of one kind, before any host runs. A feature that has to know all of them at the start, such as
/// one that listens to the event of each, is given them by the registry of the build. It says what is declared and answers
/// nothing, so it needs no context of the module. Everybody else asks with [`ModuleContext::declared`].
#[must_use]
pub fn said_by<D: Declaration>(module: &dyn Module) -> Vec<D> {
    let entries = of_kind::<D>(module).into_iter();
    entries.map(|entry| entry.what).collect()
}

/// What a module declares of one kind, with whoever answers for it.
fn of_kind<D: Declaration>(module: &dyn Module) -> Vec<Entry<D>> {
    let all = declarations_of(module).into_iter();
    let of_this_kind = all.filter(|one| one.kind == D::DECLARATION);
    let entries = of_this_kind.filter_map(|one| one.entry.downcast::<Entry<D>>().ok());
    entries.map(|entry| *entry).collect()
}

/// What a module declared, before anybody asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said<D> {
    /// The module.
    pub module: ModuleId,
    /// Whether it is on for the workspace.
    pub on: bool,
    /// What it says.
    pub what: D,
}

/// What a module answered.
#[derive(Debug)]
pub struct Told<D: Declaration> {
    /// The module.
    pub module: ModuleId,
    /// What it declared.
    pub what: D,
    /// Its answer, or why there is none, for the log. A page says that this one could not be read.
    pub answer: Result<D::Answer, Unavailable>,
}

/// The declarations of one kind of all modules, from [`ModuleContext::declared`].
pub struct Declared<'a, D> {
    cx: &'a ModuleContext,
    scope: &'a TenantScope,
    kind: PhantomData<fn() -> D>,
}

impl<D: Declaration> std::fmt::Debug for Declared<'_, D> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Declared({})", D::DECLARATION)
    }
}

impl ModuleContext {
    /// What the modules of this installation declared of this kind, for a workspace.
    #[must_use]
    pub const fn declared<'a, D: Declaration>(&'a self, scope: &'a TenantScope) -> Declared<'a, D> {
        Declared {
            cx: self,
            scope,
            kind: PhantomData,
        }
    }
}

impl<D: Declaration> Declared<'_, D> {
    /// What every module says, in the order of the host, also of the modules that are off here.
    pub async fn all(&self) -> Result<Vec<Said<D>>, Unavailable> {
        let mut said = Vec::new();
        for neighbour in self.cx.neighbours(self.scope).await? {
            let module = neighbour.module.id();
            let entries = of_kind::<D>(neighbour.module.as_ref()).into_iter();
            said.extend(entries.map(|entry| Said {
                module: module.clone(),
                on: neighbour.on,
                what: entry.what,
            }));
        }
        Ok(said)
    }

    /// Asks all of them the same. They are asked side by side, each has two seconds, and one that fails or is off stops no
    /// other.
    pub async fn ask(&self, asked: &D::Asked) -> Result<Vec<Told<D>>, Unavailable> {
        let questions = self.entries().await?.into_iter();
        let answers = questions.map(|(neighbour, entry)| tell(self.scope, neighbour, entry, asked));
        Ok(join_all(answers).await)
    }

    /// Asks each of them what `question` makes for it, in the same way. Without a question one is left out.
    pub async fn ask_each(
        &self,
        question: impl Fn(&D) -> Option<D::Asked> + Send,
    ) -> Result<Vec<Told<D>>, Unavailable> {
        let mut questions = Vec::new();
        for (neighbour, entry) in self.entries().await? {
            if let Some(asked) = question(&entry.what) {
                questions.push((neighbour, entry, asked));
            }
        }
        let answers = questions
            .into_iter()
            .map(|(neighbour, entry, asked)| async move {
                tell(self.scope, neighbour, entry, &asked).await
            });
        Ok(join_all(answers).await)
    }

    /// Asks the one with this name. It has fifteen seconds. A name nobody declared and a module that is off are "not
    /// available".
    pub async fn ask_one(&self, name: &DeclName, asked: &D::Asked) -> ApiResult<D::Answer> {
        let (neighbour, entry) = self.named(name).await?;
        in_time(entry.answers.answer(&neighbour.cx, self.scope, asked)).await
    }

    /// Asks the one with this name inside this transaction, which has to be one of the same workspace.
    pub async fn ask_one_within(
        &self,
        txn: &TenantTxn,
        name: &DeclName,
        asked: &D::Asked,
    ) -> ApiResult<D::Answer> {
        if txn.scope() != self.scope {
            let refused = Unavailable::failed("the transaction belongs to another workspace");
            return Err(refused.into());
        }
        let (neighbour, entry) = self.named(name).await?;
        in_time(entry.answers.answer_within(&neighbour.cx, txn, asked)).await
    }

    async fn entries(&self) -> Result<Vec<(Neighbour, Entry<D>)>, Unavailable> {
        let mut all = Vec::new();
        for neighbour in self.cx.neighbours(self.scope).await? {
            let entries = of_kind::<D>(neighbour.module.as_ref()).into_iter();
            all.extend(entries.map(|entry| (neighbour.clone(), entry)));
        }
        Ok(all)
    }

    async fn named(&self, name: &DeclName) -> Result<(Neighbour, Entry<D>), Unavailable> {
        let neighbour = self.cx.neighbour(self.scope, name.module()).await?;
        let mut entries = of_kind::<D>(neighbour.module.as_ref()).into_iter();
        let entry = entries.find(|entry| entry.what.name() == name);
        let entry = entry.ok_or(Unavailable::NotInstalled)?;
        Ok((neighbour, entry))
    }
}

async fn tell<D: Declaration>(
    scope: &TenantScope,
    neighbour: Neighbour,
    entry: Entry<D>,
    asked: &D::Asked,
) -> Told<D> {
    let answer = entry.answers.answer(&neighbour.cx, scope, asked);
    let answer = neighbour.read(answer).await;
    Told {
        module: neighbour.module.id(),
        what: entry.what,
        answer,
    }
}
