// SPDX-License-Identifier: Apache-2.0
//! The fake of `people.audience@1` passes the suite, and the suite notices each fault planted into it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_audience_rule::testing::conformance::{self, Bench, OwnBench};
use ever_pinler_audience_rule::testing::{FakeAudience, FakeOwnFields, FakePerson, File, Person};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_people_api::{
    Audience, CheckRule, Condition, CountGroup, ExplainRule, Explained, Group, GroupCount,
    GroupToRead, KeepSnapshot, LONGEST_KEPT, MAX_IN_SNAPSHOT, MAX_PEOPLE, NarrowSnapshot,
    PageOfGroup, Rule, RuleInWords, SNAPSHOT_KEY_LENGTH, SegmentId, Snapshot, TakeSnapshot,
    WhoFits,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions, call_in, two_workspaces};
use serde_json::json;
use time::OffsetDateTime;

/// The project [`FakeBench`] makes first.
const FIRST: ProjectId = ProjectId(CountedIds::nth(1));

/// Which question a careless implementation got wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Check,
    Count,
    Page,
    WhoFits,
    Explain,
    Snapshot,
    Narrow,
    Keep,
}

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    SaysZeroWhenItIsSlow,
    CountsEveryAddress,
    ReadsOnlyTheFirst,
    /// Answers everybody of the group, and not only those who were named.
    AnswersWhomNobodyNamed,
    AnswersInItsOwnOrder,
    /// Answers whoever is on a page, made-up people as well.
    WritesToTheMadeUp,
    ForgetsTheNames,
    HidesTheConditions,
    SaysThatAStrangerFits,
    BeginsEachPageAnew,
    CountsTheRowsBefore,
    TakesAnewEachTime,
    GivesTheOldOneForAnotherGroup,
    LetsTheErasedStay,
    KeepsWhatIsUndone,
    GivesPagesTooEarly,
    NarrowsForEver,
    NarrowsNobody,
    /// Answers about the first workspace, whoever asks.
    MixesWorkspaces(Method),
    /// Answers about the first project, whichever is asked for.
    MixesProjects(Method),
    TakesAnyPage,
    TakesAnyKey,
    TakesAnyNumber,
    CountsTheMadeUp,
    HidesTheMadeUp,
    LetsPeopleGoWhoChanged,
    RemembersTheNumber,
    AsksWhatIsOff,
    AnswersAnyRule(Method),
    /// Answers a segment of a part that is off, as if it were one for everybody.
    AnswersAnySegment(Method),
    IgnoresWhatItIsAbout,
    /// Joins what is known about somebody without asking in which project.
    JoinsFactsOfEveryProject(Method),
    TakesAnyAddress,
    TakesMadeUpFromElsewhere(Method),
    ErasesEverywhere,
    ErasesInOneProject,
    ErasesFromEverySnapshot,
    /// Joins what is known about somebody by the id they have now.
    ForgetsTheOtherId(Method),
    KeepsBothAfterAMerge,
    ErasesOneId,
    ErasesOneIdInAProject,
    LosesTheAddress,
    ForgetsTheWish,
    TakesTheLastWish,
    KeepsForEver,
    /// A part that does not answer knows nobody.
    TakesSilenceForNo,
}

/// Who keeps what a rule asks about people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keeps {
    /// Everything is a fact.
    Facts,
    /// Every part but `people` keeps its fields itself.
    Modules,
}

struct Other {
    inner: FakeAudience,
    /// The same people, as somebody knows them who joins what is known the wrong way.
    careless: FakeAudience,
    fault: Fault,
    /// How many people were read, for [`Fault::CountsTheRowsBefore`], and how many snapshots were taken.
    count: Mutex<usize>,
    /// The last snapshot, for the faults that give it again.
    last: Mutex<Option<Snapshot>>,
    /// The first answer for each key, for [`Fault::RemembersTheNumber`].
    remembered: Mutex<BTreeMap<String, Snapshot>>,
    /// The other id of somebody who was erased, for [`Fault::ErasesOneId`].
    forgotten: Mutex<Option<ContactId>>,
}

impl Other {
    /// Where a question comes from, or the place this fault takes for it.
    fn place(&self, method: Method, call: &Call, project: &mut ProjectId) -> Call {
        if self.fault == Fault::MixesProjects(method) {
            *project = FIRST;
        }
        if self.fault == Fault::MixesWorkspaces(method) {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    /// Whom this method asks.
    fn asked(&self, method: Method) -> &FakeAudience {
        let is_careless = match self.fault {
            Fault::JoinsFactsOfEveryProject(one)
            | Fault::TakesMadeUpFromElsewhere(one)
            | Fault::ForgetsTheOtherId(one) => one == method,
            Fault::TakesAnyAddress => method == Method::Count,
            _ => false,
        };
        if is_careless {
            return &self.careless;
        }
        &self.inner
    }

    /// Whether this fault answers a rule that is refused, as if it were one for everybody.
    fn answers_any(&self, method: Method, refusal: Option<&Problem>) -> bool {
        let Some(refusal) = refusal else {
            return false;
        };
        let of_segment = self.fault == Fault::AnswersAnySegment(method);
        self.fault == Fault::AnswersAnyRule(method)
            || of_segment && refusal.code == "field_not_available"
    }

    /// The key without what is wrong with it.
    fn fit(&self, key: &str) -> String {
        if self.fault != Fault::TakesAnyKey {
            return key.to_owned();
        }
        let fits: String = key.chars().take(SNAPSHOT_KEY_LENGTH).collect();
        if fits.is_empty() {
            return "none".to_owned();
        }
        fits
    }

    /// The answer this key got first, for a fault that keeps it.
    fn as_before(&self, key: &str, taken: Snapshot) -> Snapshot {
        if self.fault != Fault::RemembersTheNumber {
            return taken;
        }
        let mut remembered = self.remembered.lock().expect("a free lock");
        remembered.entry(key.to_owned()).or_insert(taken).clone()
    }

    /// Everybody of a group, by their id, made-up people as well.
    async fn whole(&self, call: &Call, asked: &WhoFits) -> Answer<Result<Vec<ContactId>, Problem>> {
        let page = PageOfGroup {
            project: asked.project,
            group: asked.group.clone().into(),
            after: None,
            limit: 200,
        };
        self.inner.page(call, page).await
    }

    /// A page that skips as many people as were read before, instead of going on after the last one.
    async fn page_by_number(&self, call: &Call, asked: PageOfGroup) -> Vec<ContactId> {
        let limit = usize::try_from(asked.limit).expect("a small number");
        let whole = PageOfGroup {
            after: None,
            limit: 200,
            ..asked
        };
        let whole = self.inner.page(call, whole).await;
        let whole = whole.expect("an answer").expect("a page").into_iter();
        let mut before = self.count.lock().expect("a free lock");
        let page: Vec<ContactId> = whole.skip(*before).take(limit).collect();
        *before += page.len();
        page
    }
}

#[async_trait]
impl Audience for Other {
    async fn check(
        &self,
        call: &Call,
        mut asked: CheckRule,
    ) -> Answer<Result<RuleInWords, Problem>> {
        let call = &self.place(Method::Check, call, &mut asked.project);
        if self.fault == Fault::IgnoresWhatItIsAbout {
            asked.rule = about_nothing(asked.rule);
        }
        let mut said = self.inner.check(call, asked.clone()).await?;
        if self.answers_any(Method::Check, said.as_ref().err()) {
            asked.rule = everybody();
            said = self.inner.check(call, asked).await?;
        }
        Ok(said.map(|mut said| {
            if self.fault == Fault::ForgetsTheNames {
                said.sentence = said.sentence.replace("Product news", "a1b2");
            }
            said
        }))
    }

    async fn count(
        &self,
        call: &Call,
        mut asked: CountGroup,
    ) -> Answer<Result<GroupCount, Problem>> {
        let call = &self.place(Method::Count, call, &mut asked.project);
        let audience = self.asked(Method::Count);
        let mut count = audience.count(call, asked.clone()).await?;
        if self.answers_any(Method::Count, count.as_ref().err()) {
            asked.group = Group::Rule(everybody());
            count = self.inner.count(call, asked).await?;
        }
        Ok(count.map(|mut count| {
            match self.fault {
                Fault::SaysZeroWhenItIsSlow => count.people = 0,
                Fault::CountsEveryAddress => count.with_address = count.people,
                _ => {}
            }
            count
        }))
    }

    async fn page(
        &self,
        call: &Call,
        mut asked: PageOfGroup,
    ) -> Answer<Result<Vec<ContactId>, Problem>> {
        let call = &self.place(Method::Page, call, &mut asked.project);
        match self.fault {
            Fault::CountsTheRowsBefore if asked.limit == 3 => {
                return Ok(Ok(self.page_by_number(call, asked).await));
            }
            Fault::ReadsOnlyTheFirst => asked.limit = asked.limit.min(10),
            Fault::BeginsEachPageAnew => asked.after = None,
            Fault::TakesAnyPage => asked.limit = asked.limit.clamp(1, 200),
            _ => {}
        }
        let is_fixed = matches!(asked.group, GroupToRead::Snapshot(_));
        let method = if is_fixed {
            Method::Snapshot
        } else {
            Method::Page
        };
        let audience = self.asked(method);
        let page = audience.page(call, asked.clone()).await?;
        if self.answers_any(Method::Page, page.as_ref().err()) {
            asked.group = GroupToRead::Rule(everybody());
            return self.inner.page(call, asked).await;
        }
        let forgotten = *self.forgotten.lock().expect("a free lock");
        let forgotten = forgotten.filter(|_| is_fixed);
        Ok(page.map(|page| page.into_iter().chain(forgotten).collect()))
    }

    async fn who_fits(
        &self,
        call: &Call,
        mut asked: WhoFits,
    ) -> Answer<Result<Vec<ContactId>, Problem>> {
        let call = &self.place(Method::WhoFits, call, &mut asked.project);
        match self.fault {
            Fault::AnswersWhomNobodyNamed | Fault::WritesToTheMadeUp => {
                let whole = self.whole(call, &asked).await?;
                let is_named = |id: &ContactId| asked.contacts.contains(id);
                let is_wide = self.fault == Fault::AnswersWhomNobodyNamed;
                return Ok(whole.map(|mut whole| {
                    whole.retain(|id| is_wide || is_named(id));
                    whole
                }));
            }
            Fault::TakesAnyNumber => asked.contacts.truncate(MAX_PEOPLE),
            Fault::AnswersInItsOwnOrder => asked.contacts.sort_unstable(),
            _ => {}
        }
        let audience = self.asked(Method::WhoFits);
        let fitting = audience.who_fits(call, asked.clone()).await?;
        if self.answers_any(Method::WhoFits, fitting.as_ref().err()) {
            asked.group = Group::Rule(everybody());
            return self.inner.who_fits(call, asked).await;
        }
        Ok(fitting)
    }

    async fn explain(
        &self,
        call: &Call,
        mut asked: ExplainRule,
    ) -> Answer<Result<Explained, Problem>> {
        let call = &self.place(Method::Explain, call, &mut asked.project);
        let audience = self.asked(Method::Explain);
        let mut explained = audience.explain(call, asked.clone()).await?;
        if self.answers_any(Method::Explain, explained.as_ref().err()) {
            asked.rule = everybody();
            explained = self.inner.explain(call, asked).await?;
        }
        Ok(explained.map(|mut explained| {
            match self.fault {
                Fault::HidesTheConditions => explained.conditions.clear(),
                Fault::SaysThatAStrangerFits => explained.fits |= explained.conditions.is_empty(),
                _ => {}
            }
            explained
        }))
    }

    async fn snapshot(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: TakeSnapshot,
    ) -> Answer<Result<Snapshot, Problem>> {
        let call = &self.place(Method::Snapshot, call, &mut asked.project);
        asked.key = self.fit(&asked.key);
        let key = asked.key.clone();
        match self.fault {
            Fault::TakesAnewEachTime => {
                let mut count = self.count.lock().expect("a free lock");
                *count += 1;
                asked.key = format!("{}-{count}", asked.key);
            }
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.inner.snapshot(call, &own, asked).await;
                own.keep();
                return answer;
            }
            _ => {}
        }
        let audience = self.asked(Method::Snapshot);
        let mut taken = audience.snapshot(call, transaction, asked.clone()).await;
        let refusal = taken.as_ref().ok().and_then(|taken| taken.as_ref().err());
        if self.answers_any(Method::Snapshot, refusal) {
            asked.group = Group::Rule(everybody());
            taken = self.inner.snapshot(call, transaction, asked).await;
        }
        let mut last = self.last.lock().expect("a free lock");
        match (&taken, last.clone()) {
            (Ok(Ok(taken)), _) => *last = Some(taken.clone()),
            (Err(_), Some(last)) if self.fault == Fault::GivesTheOldOneForAnotherGroup => {
                return Ok(Ok(last));
            }
            _ => {}
        }
        Ok(taken?.map(|taken| self.as_before(&key, taken)))
    }

    async fn narrow(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: NarrowSnapshot,
    ) -> Answer<Result<Snapshot, Problem>> {
        match self.fault {
            Fault::GivesPagesTooEarly => asked.is_last = true,
            Fault::NarrowsNobody => asked.without.clear(),
            Fault::TakesAnyNumber => asked.without.truncate(MAX_PEOPLE),
            _ => {}
        }
        let call = &self.place(Method::Narrow, call, &mut asked.project);
        asked.key = self.fit(&asked.key);
        if self.fault == Fault::KeepsWhatIsUndone {
            let own = FakeTransaction::begin();
            let answer = self.inner.narrow(call, &own, asked).await;
            own.keep();
            return answer;
        }
        let (key, is_last) = (asked.key.clone(), asked.is_last);
        let smaller = self.inner.narrow(call, transaction, asked).await;
        let smaller = smaller.map(|smaller| {
            smaller.map(|one| {
                if is_last {
                    return self.as_before(&key, one);
                }
                one
            })
        });
        match (smaller, self.last.lock().expect("a free lock").clone()) {
            (Err(mistake), Some(last))
                if self.fault == Fault::NarrowsForEver && mistake.code == "snapshot_done" =>
            {
                Ok(Ok(last))
            }
            (smaller, _) => smaller,
        }
    }

    async fn keep(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: KeepSnapshot,
    ) -> Answer<Result<Snapshot, Problem>> {
        let call = &self.place(Method::Keep, call, &mut asked.project);
        let own = FakeTransaction::begin();
        let is_kept = self.fault == Fault::KeepsWhatIsUndone;
        let transaction: &dyn Transaction = if is_kept { &own } else { transaction };
        let until = asked.until;
        if self.fault == Fault::ForgetsTheWish {
            asked.until = OffsetDateTime::UNIX_EPOCH;
        }
        let kept = self.inner.keep(call, transaction, asked).await?;
        own.keep();
        Ok(kept.map(|mut kept| {
            match self.fault {
                Fault::TakesTheLastWish => kept.kept_until = until.min(kept.at + LONGEST_KEPT),
                Fault::KeepsForEver => kept.kept_until = until.max(kept.kept_until),
                _ => {}
            }
            kept
        }))
    }
}

/// Everybody the project knows, said as a rule.
fn everybody() -> Rule {
    crate::rule(json!({
        "not": { "where": { "field": "people.tag", "test": { "any-of": ["t-nobody-has-it"] } } }
    }))
}

/// The rule without the things its fields are about.
fn about_nothing(rule: Rule) -> Rule {
    let each = |parts: Vec<Rule>| parts.into_iter().map(about_nothing).collect();
    match rule {
        Rule::All(parts) => Rule::All(each(parts)),
        Rule::Any(parts) => Rule::Any(each(parts)),
        Rule::Not(part) => Rule::Not(Box::new(about_nothing(*part))),
        Rule::Where(condition) => Rule::Where(Condition {
            about: None,
            ..condition
        }),
    }
}

struct FakeBench {
    inner: Arc<Other>,
    /// The parts that answer for their own fields, as the good and as the careless one know them.
    modules: [Vec<FakeOwnFields>; 2],
    made: AtomicU64,
    /// Everybody as they were noted, project by project.
    noted: Mutex<Vec<(ProjectId, ContactId, FakePerson)>>,
    /// Who stayed in a merge, and who went.
    merged: Mutex<Vec<(ContactId, ContactId)>>,
}

impl FakeBench {
    fn with(fault: Fault, keeps: Keeps) -> Self {
        let file = File::read();
        let (fields, said) = match keeps {
            Keeps::Facts => (file.fields(), Vec::new()),
            Keeps::Modules => file.kept_by_modules(),
        };
        let modules = || said.iter().cloned().map(FakeOwnFields::new);
        let modules: [Vec<FakeOwnFields>; 2] = [modules().collect(), modules().collect()];
        let audience = |modules: &[FakeOwnFields]| {
            let audience = FakeAudience::new(fields.clone()).at(file.now);
            let modules = modules.iter().cloned();
            modules.fold(audience, FakeAudience::answered_by)
        };
        let other = Other {
            inner: audience(&modules[0]),
            careless: audience(&modules[1]),
            fault,
            count: Mutex::default(),
            last: Mutex::default(),
            remembered: Mutex::default(),
            forgotten: Mutex::default(),
        };
        Self {
            inner: Arc::new(other),
            modules,
            made: AtomicU64::new(1),
            noted: Mutex::default(),
            merged: Mutex::default(),
        }
    }

    /// Notes somebody, once as they are and once as this fault knows them.
    fn note(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        person: FakePerson,
    ) {
        let mut noted = self.noted.lock().expect("a free lock");
        let mut careless = person.clone();
        let elsewhere = noted
            .iter()
            .filter(|(at, one, _)| *at != project && *one == contact);
        for (_, _, known) in elsewhere {
            match self.inner.fault {
                Fault::JoinsFactsOfEveryProject(_) => careless.known.extend(known.known.clone()),
                Fault::TakesAnyAddress => careless.has_address |= known.has_address,
                Fault::TakesMadeUpFromElsewhere(_) => careless.example |= known.example,
                _ => {}
            }
        }
        self.inner
            .inner
            .put(workspace.id, project, contact, person.clone());
        self.inner
            .careless
            .put(workspace.id, project, contact, careless);
        noted.push((project, contact, person));
    }

    /// What was noted about somebody last, in each project.
    fn noted(&self, contact: ContactId) -> Vec<(ProjectId, FakePerson)> {
        let noted = self.noted.lock().expect("a free lock");
        let of_them = noted.iter().filter(|(_, one, _)| *one == contact);
        let of_them = of_them.map(|(project, _, person)| (*project, person.clone()));
        of_them.collect()
    }

    fn next(&self) -> uuid::Uuid {
        CountedIds::nth(self.made.fetch_add(1, Ordering::SeqCst))
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, _: WorkspaceId) -> FakeTransaction {
        FakeTransaction::begin()
    }

    async fn keep(&self, transaction: FakeTransaction) {
        transaction.keep();
    }

    async fn undo(&self, transaction: FakeTransaction) {
        transaction.undo();
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn audience(&self) -> Arc<dyn Audience> {
        self.inner.clone()
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(self.next())
    }

    async fn add_names(&self, workspace: &Workspace, project: ProjectId, file: &File) {
        let audience = &self.inner.inner;
        audience.name(workspace.id, project, file.names.clone());
    }

    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        file: &File,
        person: &Person,
    ) -> ContactId {
        let id = ContactId(self.next());
        self.note(workspace, project, id, file.person(person));
        id
    }

    async fn add_known(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        file: &File,
        person: &Person,
    ) {
        self.note(workspace, project, contact, file.person(person));
    }

    async fn add_example(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        file: &File,
        person: &Person,
    ) -> ContactId {
        let id = ContactId(self.next());
        let made_up = FakePerson {
            example: self.inner.fault != Fault::CountsTheMadeUp,
            ..file.person(person)
        };
        if self.inner.fault != Fault::HidesTheMadeUp {
            self.note(workspace, project, id, made_up);
        }
        id
    }

    async fn change_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        contact: ContactId,
        file: &File,
        person: &Person,
    ) {
        if self.inner.fault == Fault::LetsPeopleGoWhoChanged {
            self.inner.inner.erase(workspace.id, contact, None);
        }
        self.note(workspace, project, contact, file.person(person));
    }

    async fn merge(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        stays: ContactId,
        goes: ContactId,
    ) {
        let Other {
            inner, careless, ..
        } = &*self.inner;
        inner.merge(workspace.id, project, stays, goes);
        if self.inner.fault == Fault::KeepsBothAfterAMerge {
            let (_, person) = self.noted(goes).remove(0);
            inner.put(workspace.id, project, goes, person);
        }
        if self.inner.fault == Fault::LosesTheAddress {
            let (_, person) = self.noted(stays).remove(0);
            if !person.has_address {
                inner.put(workspace.id, project, stays, person);
            }
        }
        careless.erase(workspace.id, goes, Some(project));
        let mut merged = self.merged.lock().expect("a free lock");
        merged.push((stays, goes));
    }

    async fn erase(&self, workspace: &Workspace, contact: ContactId, project: Option<ProjectId>) {
        let from = match self.inner.fault {
            Fault::LetsTheErasedStay => return,
            Fault::ErasesEverywhere | Fault::ErasesFromEverySnapshot => None,
            Fault::ErasesInOneProject => project.or(Some(FIRST)),
            _ => project,
        };
        for audience in [&self.inner.inner, &self.inner.careless] {
            audience.erase(workspace.id, contact, from);
        }
        let forgets = match self.inner.fault {
            Fault::ErasesOneId => true,
            Fault::ErasesOneIdInAProject => project.is_some(),
            _ => false,
        };
        if forgets {
            let merged = self.merged.lock().expect("a free lock");
            let other = merged.iter().find(|(stays, _)| *stays == contact);
            *self.inner.forgotten.lock().expect("a free lock") = other.map(|(_, goes)| *goes);
        }
        if self.inner.fault != Fault::ErasesFromEverySnapshot {
            return;
        }
        // Only the snapshots were wrong: every other project still knows them.
        for (at, person) in self.noted(contact) {
            if project.is_some_and(|project| project != at) {
                self.inner.inner.put(workspace.id, at, contact, person);
            }
        }
    }

    async fn add_segment(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        rule: &Rule,
    ) -> SegmentId {
        let audience = &self.inner.inner;
        audience.add_segment(workspace.id, project, rule.clone())
    }

    async fn switch_off(&self, workspace: &Workspace, module: ModuleId) {
        if self.inner.fault != Fault::AsksWhatIsOff {
            self.inner.inner.switch_off(workspace.id, module);
        }
    }
}

#[async_trait]
impl OwnBench for FakeBench {
    async fn keep_silent(&self, module: ModuleId, is_silent: bool) {
        let modules = self.modules.iter().flatten();
        let named = modules.filter(|own| own.says().name.module() == module.as_str());
        for own in named {
            if self.inner.fault != Fault::TakesSilenceForNo {
                own.keep_silent(is_silent);
                continue;
            }
            let [acme, _] = two_workspaces();
            let noted = self.noted.lock().expect("a free lock").clone();
            for (project, contact, _) in noted {
                own.put(acme.id, project, contact, []);
            }
        }
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault, keeps: Keeps) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault, keeps);
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    let mut failed = run!(
        answering,
        explaining,
        paging,
        showing_examples,
        fixing,
        staying,
        narrowing,
        keeping,
        keeping_apart,
        sharing,
        merging,
        refusing,
        limiting,
    );
    if keeps == Keeps::Modules {
        failed.extend(run!(waiting));
    }
    failed
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    let nothing: [&str; 0] = [];
    assert_eq!(failed(Fault::None, Keeps::Facts).await, nothing);
}

#[tokio::test]
async fn a_rule_answers_the_same_when_the_parts_keep_their_fields() {
    let nothing: [&str; 0] = [];
    assert_eq!(failed(Fault::None, Keeps::Modules).await, nothing);
}

#[tokio::test]
async fn the_suite_notices_what_goes_wrong_with_the_fields_of_other_parts() {
    let table = [
        (Fault::TakesSilenceForNo, "waiting"),
        (Fault::AsksWhatIsOff, "refusing"),
        (Fault::ForgetsTheOtherId(Method::Count), "merging"),
        (Fault::ForgetsTheOtherId(Method::Page), "merging"),
        (Fault::ForgetsTheOtherId(Method::WhoFits), "merging"),
        (Fault::ForgetsTheOtherId(Method::Explain), "merging"),
        (Fault::ForgetsTheOtherId(Method::Snapshot), "merging"),
    ];
    for (fault, case) in table {
        let failed = failed(fault, Keeps::Modules).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::SaysZeroWhenItIsSlow, "answering"),
        (Fault::CountsEveryAddress, "answering"),
        (Fault::ReadsOnlyTheFirst, "answering"),
        (Fault::AnswersWhomNobodyNamed, "sharing"),
        (Fault::AnswersInItsOwnOrder, "answering"),
        (Fault::WritesToTheMadeUp, "showing_examples"),
        (Fault::ForgetsTheNames, "explaining"),
        (Fault::HidesTheConditions, "explaining"),
        (Fault::SaysThatAStrangerFits, "explaining"),
        (Fault::BeginsEachPageAnew, "paging"),
        (Fault::CountsTheRowsBefore, "paging"),
        (Fault::TakesAnewEachTime, "fixing"),
        (Fault::GivesTheOldOneForAnotherGroup, "fixing"),
        (Fault::LetsTheErasedStay, "fixing"),
        (Fault::KeepsWhatIsUndone, "fixing"),
        (Fault::GivesPagesTooEarly, "narrowing"),
        (Fault::NarrowsForEver, "narrowing"),
        (Fault::NarrowsNobody, "narrowing"),
        (Fault::KeepsWhatIsUndone, "narrowing"),
        (Fault::KeepsWhatIsUndone, "keeping"),
        (Fault::ForgetsTheWish, "keeping"),
        (Fault::TakesTheLastWish, "keeping"),
        (Fault::KeepsForEver, "keeping"),
        (Fault::RemembersTheNumber, "fixing"),
        (Fault::RemembersTheNumber, "narrowing"),
        (Fault::LetsPeopleGoWhoChanged, "staying"),
        (Fault::CountsTheMadeUp, "showing_examples"),
        (Fault::HidesTheMadeUp, "showing_examples"),
        (Fault::AsksWhatIsOff, "refusing"),
        (Fault::IgnoresWhatItIsAbout, "refusing"),
        (Fault::TakesAnyAddress, "sharing"),
        (Fault::TakesMadeUpFromElsewhere(Method::Count), "sharing"),
        (Fault::TakesMadeUpFromElsewhere(Method::Snapshot), "sharing"),
        (Fault::TakesMadeUpFromElsewhere(Method::WhoFits), "sharing"),
        (Fault::ErasesEverywhere, "sharing"),
        (Fault::ErasesInOneProject, "sharing"),
        (Fault::ErasesFromEverySnapshot, "sharing"),
        (Fault::KeepsBothAfterAMerge, "merging"),
        (Fault::ErasesOneId, "merging"),
        (Fault::ErasesOneIdInAProject, "merging"),
        (Fault::LosesTheAddress, "merging"),
        (Fault::AnswersAnySegment(Method::Count), "refusing"),
        (Fault::AnswersAnySegment(Method::Page), "refusing"),
        (Fault::AnswersAnySegment(Method::WhoFits), "refusing"),
        (Fault::AnswersAnySegment(Method::Snapshot), "refusing"),
        (Fault::TakesAnyPage, "limiting"),
        (Fault::TakesAnyKey, "limiting"),
        (Fault::TakesAnyNumber, "limiting"),
    ];
    let methods = [
        Method::Check,
        Method::Count,
        Method::Page,
        Method::WhoFits,
        Method::Explain,
        Method::Snapshot,
        Method::Narrow,
        Method::Keep,
    ];
    let mixed = methods.into_iter().flat_map(|method| {
        let elsewhere = [Fault::MixesWorkspaces(method), Fault::MixesProjects(method)];
        elsewhere.map(|fault| (fault, "keeping_apart"))
    });
    let asks_about_people = [
        Method::Count,
        Method::Page,
        Method::WhoFits,
        Method::Explain,
        Method::Snapshot,
    ];
    let joined = asks_about_people.into_iter().flat_map(|method| {
        [
            (Fault::JoinsFactsOfEveryProject(method), "sharing"),
            (Fault::ForgetsTheOtherId(method), "merging"),
        ]
    });
    let mixed = mixed.chain(joined);
    // Whoever has a snapshot asks no rule any more.
    let asks_a_rule = |one: &Method| !matches!(one, Method::Narrow | Method::Keep);
    let any_rule = methods.into_iter().filter(asks_a_rule);
    let any_rule = any_rule.map(|method| (Fault::AnswersAnyRule(method), "refusing"));
    for (fault, case) in table.into_iter().chain(mixed).chain(any_rule) {
        let failed = failed(fault, Keeps::Facts).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn whoever_was_erased_does_not_come_back_with_what_is_undone() {
    let [acme, _] = two_workspaces();
    let project = ProjectId(CountedIds::nth(1));
    let audience = FakeAudience::new(File::read().fields());
    let [ada, bela, cleo, dario] = [2, 3, 4, 5].map(|number| ContactId(CountedIds::nth(number)));
    for contact in [ada, bela, cleo, dario] {
        audience.put(acme.id, project, contact, FakePerson::default());
    }
    let call = call_in(&acme);
    let whole = TakeSnapshot {
        key: "whole".to_owned(),
        project,
        group: Group::Rule(everybody()),
        actor: Actor::LocalOwner,
    };
    let kept = FakeTransaction::begin();
    let whole = audience.snapshot(&call, &kept, whole).await;
    let whole = whole.expect("an answer").expect("a snapshot");
    let smaller = |without: &[ContactId], is_last: bool| NarrowSnapshot {
        key: "smaller".to_owned(),
        project,
        snapshot: whole.id,
        without: without.to_vec(),
        is_last,
        actor: Actor::LocalOwner,
    };
    let first = audience.narrow(&call, &kept, smaller(&[ada], false)).await;
    first.expect("an answer").expect("a snapshot");
    kept.keep();

    let undone = FakeTransaction::begin();
    let second = audience.narrow(&call, &undone, smaller(&[bela], false));
    second.await.expect("an answer").expect("a snapshot");
    audience.erase(acme.id, cleo, None);
    undone.undo();

    let kept = FakeTransaction::begin();
    let last = audience.narrow(&call, &kept, smaller(&[], true)).await;
    let last = last.expect("an answer").expect("a snapshot");
    kept.keep();
    assert_eq!(last.count, 2);
    let page = PageOfGroup {
        project,
        group: GroupToRead::Snapshot(last.id),
        after: None,
        limit: 200,
    };
    let page = audience.page(&call, page).await.expect("an answer");
    assert_eq!(page, Ok(vec![bela, dario]));
}

#[tokio::test]
async fn a_snapshot_of_too_many_people_gets_a_no() {
    let [acme, _] = two_workspaces();
    let project = ProjectId(CountedIds::nth(1));
    let audience = FakeAudience::new(File::read().fields());
    for number in 1..=u64::from(MAX_IN_SNAPSHOT) + 1 {
        let id = ContactId(CountedIds::nth(number));
        audience.put(acme.id, project, id, FakePerson::default());
    }
    let everybody = TakeSnapshot {
        key: "all".to_owned(),
        project,
        group: Group::Rule(everybody()),
        actor: Actor::LocalOwner,
    };
    let transaction = FakeTransaction::begin();
    let refused = audience
        .snapshot(&call_in(&acme), &transaction, everybody)
        .await;
    let refused = refused.expect("an answer").expect_err("a refusal");
    let sentence = "These are 100,001 people. One snapshot holds at most 100,000.";
    assert_eq!(refused.message, sentence);
}
