// SPDX-License-Identifier: Apache-2.0
//! The suite fails a host that breaks one of its rules: the fake with one fault planted in front of it.

mod bench;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use bench::FakeBench;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_plugin_source_fake::FakeHost;
use ever_pinler_source_control_api::testing::conformance::{Bench, Sample, Situation, source};
use ever_pinler_source_control_api::testing::people::people;
use ever_pinler_source_control_api::{
    Around, AroundPage, BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, Head,
    Host, Identity, MentionsOf, OpenIssue, OpenPull, Part, PathIn, Permissions, PullIn,
    PullRequestMention, PullState, Release, ReleasesOf, RenamePull, Repository, RepositoryCounts,
    RepositoryFacts, SourceControl, StoredFile, TargetFile, Thread, ThreadIn, ThreadRef, TookPart,
    WriteFile,
};
use time::OffsetDateTime;

/// The one rule a host breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    OtherSentenceWhenBlocked,
    RetriedStepIsPermanent,
    RefusedTokenDoesNotHalt,
    ReadFailureWithoutSentence,
    NewForkEachTime,
    ExistingBranchRefused,
    MentionsFail,
    FindsNoPullRequest,
    LostOpeningAskedAgain,
    ReadsOtherContent,
    TellsTheOldestReleaseFirst,
    CountsPrograms,
    GivesPartsNobodyAskedFor,
    ForgetsTheMoment,
    StopsAfterThePageOfPrograms,
    LimitWithoutAnEnd,
}

struct Broken {
    inner: Arc<dyn SourceControl>,
    fault: Fault,
    forks: AtomicU64,
    branches: Mutex<Vec<String>>,
}

impl Broken {
    fn bent(&self, error: CallError) -> CallError {
        let mut error = error;
        match self.fault {
            Fault::OtherSentenceWhenBlocked if error.code == "not_allowed" => {
                error.person = Some("Not allowed.".to_owned());
            }
            Fault::RetriedStepIsPermanent
                if error.code == "refused" && error.kind == Failure::Retry =>
            {
                error.kind = Failure::Permanent;
            }
            Fault::RefusedTokenDoesNotHalt if error.code == "token_refused" => {
                error.kind = Failure::Permanent;
            }
            Fault::ReadFailureWithoutSentence if error.code == "read_failed" => error.person = None,
            Fault::LimitWithoutAnEnd => error.wait_seconds = None,
            _ => {}
        }
        error
    }

    fn keep<T>(&self, answer: Answer<T>) -> Answer<T> {
        answer.map_err(|error| self.bent(error))
    }
}

#[async_trait]
impl SourceControl for Broken {
    async fn facts(&self, call: &Call, input: Repository) -> Answer<Option<RepositoryFacts>> {
        self.keep(self.inner.facts(call, input).await)
    }

    async fn file(&self, call: &Call, input: PathIn) -> Answer<Option<TargetFile>> {
        self.keep(self.inner.file(call, input).await)
    }

    async fn head(&self, call: &Call, input: Repository) -> Answer<Option<Head>> {
        self.keep(self.inner.head(call, input).await)
    }

    async fn exists(&self, call: &Call, input: PathIn) -> Answer<bool> {
        self.keep(self.inner.exists(call, input).await)
    }

    async fn thread(&self, call: &Call, input: ThreadIn) -> Answer<Option<Thread>> {
        self.keep(self.inner.thread(call, input).await)
    }

    async fn mentions(
        &self,
        call: &Call,
        input: MentionsOf,
    ) -> Answer<Option<Vec<PullRequestMention>>> {
        let found = self.inner.mentions(call, input).await;
        let failed = self.fault == Fault::MentionsFail && found == Ok(None);
        if failed {
            return Err(Host("GitHub").unreachable_for_now());
        }
        self.keep(found)
    }

    async fn identify(&self, call: &Call, input: Nothing) -> Answer<Identity> {
        self.keep(self.inner.identify(call, input).await)
    }

    async fn repository(&self, call: &Call, input: Repository) -> Answer<Option<Permissions>> {
        self.keep(self.inner.repository(call, input).await)
    }

    async fn fork(&self, call: &Call, input: Repository) -> Answer<Repository> {
        let forked = self.keep(self.inner.fork(call, input).await)?;
        if self.fault != Fault::NewForkEachTime {
            return Ok(forked);
        }
        let count = self.forks.fetch_add(1, Ordering::SeqCst);
        Ok(Repository {
            repository: format!("{}-{count}", forked.repository),
        })
    }

    async fn branch_head(&self, call: &Call, input: BranchIn) -> Answer<Head> {
        self.keep(self.inner.branch_head(call, input).await)
    }

    async fn ensure_branch(&self, call: &Call, input: EnsureBranch) -> Answer<Nothing> {
        let branch = input.branch.clone();
        let made = self.keep(self.inner.ensure_branch(call, input.clone()).await)?;
        let mut branches = self.branches.lock().unwrap_or_else(PoisonError::into_inner);
        let again = branches.contains(&branch);
        branches.push(branch);
        if self.fault == Fault::ExistingBranchRefused && again {
            return Err(Host("GitHub").refused(422, &input.step()));
        }
        Ok(made)
    }

    async fn read_file(&self, call: &Call, input: FileAt) -> Answer<Option<StoredFile>> {
        let read = self.keep(self.inner.read_file(call, input).await)?;
        if self.fault != Fault::ReadsOtherContent {
            return Ok(read);
        }
        Ok(read.map(|file| StoredFile {
            content: Some("Something else.\n".to_owned()),
            ..file
        }))
    }

    async fn write_file(&self, call: &Call, input: WriteFile) -> Answer<Nothing> {
        self.keep(self.inner.write_file(call, input).await)
    }

    async fn delete_file(&self, call: &Call, input: DeleteFile) -> Answer<Nothing> {
        self.keep(self.inner.delete_file(call, input).await)
    }

    async fn find_pull(&self, call: &Call, input: FindPull) -> Answer<Option<ThreadRef>> {
        let found = self.keep(self.inner.find_pull(call, input).await)?;
        if self.fault == Fault::FindsNoPullRequest {
            return Ok(None);
        }
        Ok(found)
    }

    async fn open_pull(&self, call: &Call, input: OpenPull) -> Answer<ThreadRef> {
        let opened = self.inner.open_pull(call, input.clone()).await;
        let lost = opened
            .as_ref()
            .is_err_and(|error| error.code == CallError::ANSWER_LOST);
        if self.fault == Fault::LostOpeningAskedAgain && lost {
            return self.keep(self.inner.open_pull(call, input).await);
        }
        self.keep(opened)
    }

    async fn pull_state(&self, call: &Call, input: PullIn) -> Answer<PullState> {
        self.keep(self.inner.pull_state(call, input).await)
    }

    async fn rename_pull(&self, call: &Call, input: RenamePull) -> Answer<Nothing> {
        self.keep(self.inner.rename_pull(call, input).await)
    }

    async fn find_issue(&self, call: &Call, input: FindIssue) -> Answer<Option<ThreadRef>> {
        self.keep(self.inner.find_issue(call, input).await)
    }

    async fn open_issue(&self, call: &Call, input: OpenIssue) -> Answer<ThreadRef> {
        self.keep(self.inner.open_issue(call, input).await)
    }

    async fn counts(&self, call: &Call, input: Repository) -> Answer<Option<RepositoryCounts>> {
        self.keep(self.inner.counts(call, input).await)
    }

    async fn releases(&self, call: &Call, input: ReleasesOf) -> Answer<Option<Vec<Release>>> {
        let releases = self.inner.releases(call, input).await;
        let mut releases = self.keep(releases)?;
        if let (Fault::TellsTheOldestReleaseFirst, Some(releases)) = (self.fault, &mut releases) {
            releases.reverse();
        }
        Ok(releases)
    }

    async fn people_around(&self, call: &Call, input: Around) -> Answer<AroundPage> {
        let mut asked = input;
        let first = asked.cursor.is_none();
        match self.fault {
            Fault::GivesPartsNobodyAskedFor => asked.parts.push(Part::Fork),
            Fault::ForgetsTheMoment => asked.since = OffsetDateTime::UNIX_EPOCH,
            _ => {}
        }
        let mut page = self.keep(self.inner.people_around(call, asked).await)?;
        match self.fault {
            Fault::StopsAfterThePageOfPrograms => page.cursor = None,
            Fault::CountsPrograms if first => page.people.push(TookPart {
                login: "list-bot[bot]".to_owned(),
                name: None,
                link: "https://github.test/list-bot".to_owned(),
                part: Part::Issue,
                record: "https://github.test/lists/awesome-salons/issues/9".to_owned(),
                at: OffsetDateTime::UNIX_EPOCH,
            }),
            _ => {}
        }
        Ok(page)
    }
}

struct BrokenBench {
    fake: FakeBench,
    broken: Arc<Broken>,
}

#[async_trait]
impl Bench for BrokenBench {
    fn source(&self) -> Arc<dyn SourceControl> {
        Arc::clone(&self.broken) as Arc<dyn SourceControl>
    }

    fn host(&self) -> String {
        self.fake.host()
    }

    fn sample(&self) -> Sample {
        self.fake.sample()
    }

    async fn next(&self, situation: Situation) -> bool {
        self.fake.next(situation).await
    }
}

fn bench_with(fault: Fault) -> BrokenBench {
    let host = FakeHost::sample();
    let broken = Broken {
        inner: Arc::new(host.clone()),
        fault,
        forks: AtomicU64::new(0),
        branches: Mutex::new(Vec::new()),
    };
    BrokenBench {
        fake: FakeBench(host),
        broken: Arc::new(broken),
    }
}

async fn passes(fault: Fault) -> bool {
    let checked = tokio::spawn(async move { source(&bench_with(fault)).await });
    checked.await.is_ok()
}

async fn passes_with_people(fault: Fault) -> bool {
    let checked = tokio::spawn(async move { people(&bench_with(fault)).await });
    checked.await.is_ok()
}

#[tokio::test]
async fn the_fake_without_a_fault_passes() {
    assert!(passes(Fault::None).await);
    assert!(passes_with_people(Fault::None).await);
}

#[tokio::test]
async fn each_broken_rule_fails_the_suite() {
    let faults = [
        Fault::OtherSentenceWhenBlocked,
        Fault::RetriedStepIsPermanent,
        Fault::RefusedTokenDoesNotHalt,
        Fault::ReadFailureWithoutSentence,
        Fault::NewForkEachTime,
        Fault::ExistingBranchRefused,
        Fault::MentionsFail,
        Fault::FindsNoPullRequest,
        Fault::LostOpeningAskedAgain,
        Fault::ReadsOtherContent,
        Fault::TellsTheOldestReleaseFirst,
    ];
    for fault in faults {
        assert!(!passes(fault).await, "{fault:?} passed");
    }
}

#[tokio::test]
async fn each_broken_rule_about_people_fails_their_suite() {
    let faults = [
        Fault::OtherSentenceWhenBlocked,
        Fault::RefusedTokenDoesNotHalt,
        Fault::CountsPrograms,
        Fault::GivesPartsNobodyAskedFor,
        Fault::ForgetsTheMoment,
        Fault::StopsAfterThePageOfPrograms,
        Fault::LimitWithoutAnEnd,
    ];
    for fault in faults {
        assert!(!passes_with_people(fault).await, "{fault:?} passed");
    }
}
