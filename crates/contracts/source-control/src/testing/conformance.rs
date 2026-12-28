// SPDX-License-Identifier: Apache-2.0
//! What every source-control host holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_source_control_host() {
//!     conformance::source(&RecordedBench::new()).await;
//! }
//! ```
//!
//! The suite reads the sample repository the bench names, sends a change to it as an account would, and plays every
//! way a host can fail on every operation the bench can make fail.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{
    BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, Host, MOST_RELEASES,
    MentionsOf, Missing, OpenIssue, OpenPull, PathIn, PullIn, ReleasesOf, RenamePull, Repository,
    SourceClient, SourceControl, Step, ThreadIn, ThreadKind, ThreadRef, WriteFile,
};

/// The repository the suite works on, as the bench set it up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    /// The original, `owner/name`, which the connected account may fork.
    pub upstream: String,
    /// Its default branch.
    pub default_branch: String,
    /// A file on it.
    pub path: String,
    /// The text of that file.
    pub content: String,
    /// The account of the connected token.
    pub login: String,
    /// A repository that is not there.
    pub absent: String,
}

/// How the next call to the host goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Situation {
    /// The host cannot be reached.
    Unreachable,
    /// The host answers with this status.
    Status(u16),
    /// The host limits the requests of this server.
    Limited,
    /// The host sends more than 10 MB.
    TooLarge,
    /// The host answers without what the step needs, such as the address of a pull request.
    Incomplete,
    /// The host does the thing and its answer is lost on the way back.
    LoseAnswer,
}

/// What the suite needs of the host it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The host under test, connected with the account of the sample, reading with the operator's token.
    fn source(&self) -> Arc<dyn SourceControl>;

    /// How a person knows the host, as its sentences name it.
    fn host(&self) -> String;

    /// The repository the suite works on.
    fn sample(&self) -> Sample;

    /// Makes the next call to the host go this way. False when the bench cannot play it: the suite leaves that case
    /// out.
    async fn next(&self, situation: Situation) -> bool;
}

pub(crate) fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one host, in both forms.
pub async fn source(bench: &dyn Bench) {
    let sample = bench.sample();
    for (round, (form, source)) in both_forms::<dyn SourceControl>(bench.source())
        .into_iter()
        .enumerate()
    {
        let client = SourceClient::new(Arc::clone(&source));
        it_reads_without_a_person(&client, &sample, form).await;
        it_sends_as_the_account(bench, &client, &sample, form, round + 1).await;
        every_read_failure_keeps_its_sentence(bench, &*source, &sample, form).await;
        every_write_failure_keeps_its_sentence(bench, &*source, &sample, form).await;
    }
}

const MISSING_PATH: &str = "missing/file.md";

fn path_in(repository: &str, path: &str) -> PathIn {
    PathIn {
        repository: repository.to_owned(),
        path: path.to_owned(),
    }
}

fn repository(name: &str) -> Repository {
    Repository {
        repository: name.to_owned(),
    }
}

async fn it_reads_without_a_person(client: &SourceClient, sample: &Sample, form: Form) {
    let source = client.source();
    let upstream = &sample.upstream;
    let facts = source
        .facts(&call(), repository(upstream))
        .await
        .expect("facts");
    assert!(facts.is_some(), "{form:?}: the facts of the sample");
    let none = source
        .facts(&call(), repository(&sample.absent))
        .await
        .expect("facts");
    assert_eq!(
        none, None,
        "{form:?}: a repository that is not there is nothing"
    );

    it_counts_and_tells_releases(source, sample, form).await;

    let file = client
        .file(&call(), path_in(upstream, &sample.path))
        .await
        .expect("a file");
    let file = file.expect("the file of the sample");
    assert_eq!(file.branch, sample.default_branch, "{form:?}");
    assert_eq!(file.content, sample.content, "{form:?}");
    assert!(!file.sha.is_empty(), "{form:?}: a file names its version");
    let missing = client
        .file(&call(), path_in(upstream, MISSING_PATH))
        .await
        .expect("no file");
    assert_eq!(
        missing, None,
        "{form:?}: a file that is not there is nothing"
    );

    let head = source
        .head(&call(), repository(upstream))
        .await
        .expect("a head");
    let head = head.expect("the head of the sample");
    assert_eq!(head.branch, sample.default_branch, "{form:?}");
    assert!(!head.sha.is_empty(), "{form:?}: a head names its commit");
    let none = source
        .head(&call(), repository(&sample.absent))
        .await
        .expect("no head");
    assert_eq!(none, None, "{form:?}");

    let there = client
        .exists(&call(), path_in(upstream, &sample.path))
        .await;
    assert_eq!(there, Ok(true), "{form:?}");
    let gone = client
        .exists(&call(), path_in(upstream, MISSING_PATH))
        .await;
    assert_eq!(gone, Ok(false), "{form:?}");

    let unknown = ThreadIn {
        repository: upstream.clone(),
        kind: ThreadKind::PullRequest,
        number: 999_999,
    };
    let thread = source.thread(&call(), unknown).await;
    assert_eq!(
        thread,
        Ok(None),
        "{form:?}: a thread that is not there is nothing"
    );

    let term = MentionsOf {
        repository: upstream.clone(),
        term: "salon".to_owned(),
    };
    let mentions = source.mentions(&call(), term).await.expect("mentions");
    let mentions = mentions.expect("the host could say");
    assert!(
        mentions.len() <= 5,
        "{form:?}: at most five earlier pull requests"
    );
}

fn outcome_unknown(answer: &Answer<ThreadRef>) -> bool {
    answer
        .as_ref()
        .is_err_and(|error| error.code == "outcome_unknown")
}

async fn it_sends_as_the_account(
    bench: &dyn Bench,
    client: &SourceClient,
    sample: &Sample,
    form: Form,
    round: usize,
) {
    let source = client.source();
    let upstream = &sample.upstream;
    let main = &sample.default_branch;
    let identity = source
        .identify(&call(), Nothing {})
        .await
        .expect("the account of the token");
    assert_eq!(identity.login, sample.login, "{form:?}");
    let permissions = source
        .repository(&call(), repository(upstream))
        .await
        .expect("permissions");
    let permissions = permissions.expect("the sample is visible");
    assert_eq!(&permissions.default_branch, main, "{form:?}");
    let hidden = source.repository(&call(), repository(&sample.absent)).await;
    assert_eq!(
        hidden,
        Ok(None),
        "{form:?}: a repository the account cannot see is nothing"
    );

    let forked = source
        .fork(&call(), repository(upstream))
        .await
        .expect("a fork");
    let again = source
        .fork(&call(), repository(upstream))
        .await
        .expect("the same fork");
    assert_eq!(
        forked, again,
        "{form:?}: the fork the account has comes back"
    );
    let copy = forked.repository;
    let base = BranchIn {
        repository: upstream.clone(),
        branch: main.clone(),
    };
    let head = source
        .branch_head(&call(), base)
        .await
        .expect("the head of the default branch");
    let branch = format!("pinler/kit-{round}");
    let ensure = EnsureBranch {
        repository: copy.clone(),
        branch: branch.clone(),
        sha: head.sha,
        default_branch: main.clone(),
    };
    let made = source.ensure_branch(&call(), ensure.clone()).await;
    assert_eq!(made, Ok(Nothing {}), "{form:?}");
    let kept = source.ensure_branch(&call(), ensure).await;
    assert_eq!(
        kept,
        Ok(Nothing {}),
        "{form:?}: a branch that is there is kept"
    );

    it_writes_files(client, &copy, &branch, sample, form, round).await;
    it_opens_threads(bench, client, &copy, &branch, sample, form, round).await;
}

async fn it_writes_files(
    client: &SourceClient,
    copy: &str,
    branch: &str,
    sample: &Sample,
    form: Form,
    round: usize,
) {
    let at_branch = FileAt {
        repository: copy.to_owned(),
        path: sample.path.clone(),
        reference: branch.to_owned(),
    };
    let read = client
        .read_file(&call(), at_branch.clone())
        .await
        .expect("a file");
    let read = read.expect("the file is on the new branch");
    assert_eq!(
        read.content.as_deref(),
        Some(sample.content.as_str()),
        "{form:?}"
    );
    let changed = format!("{}\n- Kit salon {round}\n", sample.content);
    let write = WriteFile {
        repository: copy.to_owned(),
        path: sample.path.clone(),
        branch: branch.to_owned(),
        content: changed.clone(),
        message: format!("Add kit salon {round}"),
        sha: Some(read.sha.clone()),
    };
    assert_eq!(
        client.write_file(&call(), write).await,
        Ok(Nothing {}),
        "{form:?}"
    );
    let written = client
        .read_file(&call(), at_branch)
        .await
        .expect("a file")
        .expect("still there");
    assert_eq!(
        written.content.as_deref(),
        Some(changed.as_str()),
        "{form:?}"
    );
    assert_ne!(
        written.sha, read.sha,
        "{form:?}: a write makes a new version"
    );

    let new_path = format!("kit/{round}.md");
    let new_file = WriteFile {
        repository: copy.to_owned(),
        path: new_path.clone(),
        branch: branch.to_owned(),
        content: "A file of the kit.\n".to_owned(),
        message: "Add a file of the kit".to_owned(),
        sha: None,
    };
    assert_eq!(
        client.write_file(&call(), new_file).await,
        Ok(Nothing {}),
        "{form:?}"
    );
    let at_new = FileAt {
        repository: copy.to_owned(),
        path: new_path.clone(),
        reference: branch.to_owned(),
    };
    let created = client
        .read_file(&call(), at_new.clone())
        .await
        .expect("a file")
        .expect("new");
    let remove = DeleteFile {
        repository: copy.to_owned(),
        path: new_path,
        branch: branch.to_owned(),
        message: "Remove a file of the kit".to_owned(),
        sha: created.sha,
    };
    assert_eq!(
        client.delete_file(&call(), remove).await,
        Ok(Nothing {}),
        "{form:?}"
    );
    let removed = client.read_file(&call(), at_new).await;
    assert_eq!(removed, Ok(None), "{form:?}: a removed file is nothing");
}

async fn it_opens_threads(
    bench: &dyn Bench,
    client: &SourceClient,
    copy: &str,
    branch: &str,
    sample: &Sample,
    form: Form,
    round: usize,
) {
    let source = client.source();
    let upstream = &sample.upstream;
    let main = &sample.default_branch;
    let owner = copy.split('/').next().unwrap_or_default();
    let pull = OpenPull {
        repository: upstream.clone(),
        title: format!("Add kit salon {round}"),
        body: "Adds a salon of the kit.".to_owned(),
        head: format!("{owner}:{branch}"),
        base: main.clone(),
        from_fork: true,
    };
    let pulled = &pull;
    let send = move || async move { client.send_pull(&call(), pulled.clone()).await };
    let opened = an_interrupted_send_finds_what_it_opened(bench, form, send).await;
    let number = opened.number;
    let state = PullIn {
        repository: upstream.clone(),
        number,
    };
    let state = source
        .pull_state(&call(), state)
        .await
        .expect("the state of the pull request");
    assert!(state.open, "{form:?}");
    assert_eq!(state.branch.as_deref(), Some(branch), "{form:?}");
    assert_eq!(state.base.as_deref(), Some(main.as_str()), "{form:?}");
    let title = format!("Add kit salon {round}, renamed");
    let rename = RenamePull {
        repository: upstream.clone(),
        number,
        title: title.clone(),
    };
    assert_eq!(
        source.rename_pull(&call(), rename).await,
        Ok(Nothing {}),
        "{form:?}"
    );
    let wanted = FindPull {
        repository: upstream.clone(),
        head: pull.head.clone(),
    };
    let found = source
        .find_pull(&call(), wanted)
        .await
        .expect("a pull request")
        .expect("found");
    assert_eq!(found.number, number, "{form:?}");
    if let Some(found) = found.title {
        assert_eq!(found, title, "{form:?}: the new title");
    }

    let issue = OpenIssue {
        repository: upstream.clone(),
        title: format!("Add kit salon {round}"),
        body: "Please add a salon of the kit.".to_owned(),
    };
    let issued = &issue;
    let login = sample.login.as_str();
    let send = move || async move {
        client
            .send_issue(&call(), issued.clone(), login, "2000-01-01T00:00:00Z")
            .await
    };
    an_interrupted_send_finds_what_it_opened(bench, form, send).await;
}

/// Sends twice, the first answer lost where the bench can lose it: both attempts name one thread.
async fn an_interrupted_send_finds_what_it_opened<F, S>(
    bench: &dyn Bench,
    form: Form,
    send: S,
) -> ThreadRef
where
    S: Fn() -> F,
    F: Future<Output = Answer<ThreadRef>>,
{
    let lost = bench.next(Situation::LoseAnswer).await;
    if lost {
        let interrupted = send().await;
        assert!(
            outcome_unknown(&interrupted),
            "{form:?}: a lost answer of an opening is never asked again"
        );
    }
    let first = send().await.expect("the thread");
    let second = send().await.expect("the same thread");
    assert_eq!(
        first.number, second.number,
        "{form:?}: a repeated send finds what the first opened"
    );
    first
}

/// The same failure: its kind, code, sentence and wait. The log is the host's own.
pub(crate) fn same(error: &CallError, expected: &CallError) -> bool {
    let kept = (error.kind, &error.code, &error.person, error.wait_seconds);
    kept == (
        expected.kind,
        &expected.code,
        &expected.person,
        expected.wait_seconds,
    )
}

fn releases(repository: &str, limit: u32) -> ReleasesOf {
    ReleasesOf {
        repository: repository.to_owned(),
        limit,
    }
}

async fn it_counts_and_tells_releases(source: &dyn SourceControl, sample: &Sample, form: Form) {
    let counted = source.counts(&call(), repository(&sample.upstream)).await;
    let counted = counted.expect("counts").expect("the counts of the sample");
    let some = [
        counted.stars,
        counted.forks,
        counted.open_issues,
        counted.contributors,
    ];
    assert!(some.iter().any(Option::is_some), "{form:?}: {counted:?}");
    let none = source.counts(&call(), repository(&sample.absent)).await;
    assert_eq!(none, Ok(None), "{form:?}: nothing to count");

    let asked = releases(&sample.upstream, MOST_RELEASES + 1);
    let all = source.releases(&call(), asked).await.expect("releases");
    let all = all.expect("the releases of the sample");
    assert!(all.len() > 1, "{form:?}: the sample has two or more");
    assert!(all.len() <= MOST_RELEASES as usize, "{form:?}");
    let is_in_order = all.is_sorted_by(|newer, older| newer.at >= older.at);
    assert!(is_in_order, "{form:?}: the newest first, {all:?}");
    for release in &all {
        assert!(!release.version.is_empty(), "{form:?}: {release:?}");
        assert!(release.url.starts_with("https://"), "{form:?}: {release:?}");
        let title = release.title.as_deref();
        assert!(title.is_none_or(|title| !title.trim().is_empty()));
    }
    let newest = source
        .releases(&call(), releases(&sample.upstream, 1))
        .await;
    assert_eq!(newest, Ok(Some(all[..1].to_vec())), "{form:?}: the limit");
    let none = source.releases(&call(), releases(&sample.absent, 1)).await;
    assert_eq!(none, Ok(None), "{form:?}: no repository, no releases");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadCall {
    Facts,
    File,
    Head,
    Exists,
    Thread,
    Mentions,
    Counts,
    Releases,
}

const READS: [ReadCall; 8] = [
    ReadCall::Facts,
    ReadCall::File,
    ReadCall::Head,
    ReadCall::Exists,
    ReadCall::Thread,
    ReadCall::Mentions,
    ReadCall::Counts,
    ReadCall::Releases,
];
const READ_SITUATIONS: [Situation; 4] = [
    Situation::Unreachable,
    Situation::Limited,
    Situation::Status(500),
    Situation::TooLarge,
];

/// Calls a read; a mention list comes back as nothing or an answer.
async fn read(source: &dyn SourceControl, sample: &Sample, which: ReadCall) -> Answer<bool> {
    let upstream = &sample.upstream;
    match which {
        ReadCall::Facts => source
            .facts(&call(), repository(upstream))
            .await
            .map(|found| found.is_some()),
        ReadCall::File => source
            .file(&call(), path_in(upstream, &sample.path))
            .await
            .map(|found| found.is_some()),
        ReadCall::Head => source
            .head(&call(), repository(upstream))
            .await
            .map(|found| found.is_some()),
        ReadCall::Exists => {
            source
                .exists(&call(), path_in(upstream, &sample.path))
                .await
        }
        ReadCall::Thread => {
            let thread = ThreadIn {
                repository: upstream.clone(),
                kind: ThreadKind::Issue,
                number: 1,
            };
            source
                .thread(&call(), thread)
                .await
                .map(|found| found.is_some())
        }
        ReadCall::Mentions => {
            let term = MentionsOf {
                repository: upstream.clone(),
                term: "salon".to_owned(),
            };
            source
                .mentions(&call(), term)
                .await
                .map(|found| found.is_some())
        }
        ReadCall::Counts => source
            .counts(&call(), repository(upstream))
            .await
            .map(|found| found.is_some()),
        ReadCall::Releases => source
            .releases(&call(), releases(upstream, 1))
            .await
            .map(|found| found.is_some()),
    }
}

async fn every_read_failure_keeps_its_sentence(
    bench: &dyn Bench,
    source: &dyn SourceControl,
    sample: &Sample,
    form: Form,
) {
    let name = bench.host();
    let host = Host(&name);
    for which in READS {
        for situation in READ_SITUATIONS {
            if !bench.next(situation).await {
                continue;
            }
            let answer = read(source, sample, which).await;
            let case = format!("{form:?} {which:?} {situation:?}");
            if which == ReadCall::Mentions {
                assert_eq!(
                    answer,
                    Ok(false),
                    "{case}: the search of earlier pull requests answers nothing"
                );
                continue;
            }
            let error = answer.expect_err(&case);
            let expected = match (which, situation) {
                (_, Situation::Unreachable) => host.unreachable_for_now(),
                (_, Situation::Limited) => host.limiting(),
                (_, Situation::TooLarge) => host.too_much(),
                (ReadCall::Exists, _) => host.check_failed(&sample.path),
                _ => {
                    let prefix = format!("{name} returned an error for ");
                    let sentence = error.person.clone().unwrap_or_default();
                    let worded = sentence.starts_with(&prefix) && sentence.ends_with('.');
                    assert!(worded, "{case}: {sentence}");
                    host.read_failed(&sentence[prefix.len()..sentence.len() - 1])
                }
            };
            assert!(
                same(&error, &expected),
                "{case}: {error:?}, expected {expected:?}"
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteCall {
    Identify,
    Repository,
    Fork,
    BranchHead,
    EnsureBranch,
    ReadFile,
    WriteFile,
    DeleteFile,
    FindPull,
    OpenPull,
    PullState,
    RenamePull,
    FindIssue,
    OpenIssue,
}

const WRITES: [WriteCall; 14] = [
    WriteCall::Identify,
    WriteCall::Repository,
    WriteCall::Fork,
    WriteCall::BranchHead,
    WriteCall::EnsureBranch,
    WriteCall::ReadFile,
    WriteCall::WriteFile,
    WriteCall::DeleteFile,
    WriteCall::FindPull,
    WriteCall::OpenPull,
    WriteCall::PullState,
    WriteCall::RenamePull,
    WriteCall::FindIssue,
    WriteCall::OpenIssue,
];

const WRITE_SITUATIONS: [Situation; 8] = [
    Situation::Unreachable,
    Situation::Status(401),
    Situation::Status(403),
    Situation::Status(409),
    Situation::Status(422),
    Situation::Status(500),
    Situation::TooLarge,
    Situation::Incomplete,
];

/// What a refused write was trying to do.
struct Attempt {
    step: Step,
    missing: Option<Missing>,
}

fn attempt(which: WriteCall, sample: &Sample) -> Attempt {
    let upstream = sample.upstream.clone();
    let path = sample.path.clone();
    let (step, missing) = match which {
        WriteCall::Identify | WriteCall::Repository => {
            (Step::Read(upstream), Some(Missing::DefaultBranch))
        }
        WriteCall::Fork => (Step::Fork(upstream), Some(Missing::Fork)),
        WriteCall::BranchHead => (Step::Read(upstream), Some(Missing::BranchHead)),
        WriteCall::EnsureBranch => (Step::CreateBranch("pinler/kit-refused".to_owned()), None),
        WriteCall::ReadFile => (Step::ReadFile(path), Some(Missing::File)),
        WriteCall::WriteFile => (Step::WriteFile(path), None),
        WriteCall::DeleteFile => (Step::RemoveFile(path), None),
        WriteCall::FindPull => (Step::ReadPulls(upstream), Some(Missing::Address)),
        WriteCall::OpenPull => (Step::OpenPull(upstream), Some(Missing::Address)),
        WriteCall::PullState => (Step::ReadPull(upstream, 1), None),
        WriteCall::RenamePull => (Step::RenamePull(upstream, 1), None),
        WriteCall::FindIssue => (Step::ReadIssues(upstream), Some(Missing::Address)),
        WriteCall::OpenIssue => (Step::OpenIssue(upstream), Some(Missing::Address)),
    };
    Attempt { step, missing }
}

fn done<T>(_: T) {}

/// The arguments of a refused write, which would work but for the situation the bench plays.
struct Refused {
    upstream: String,
    main: String,
    path: String,
    branch: String,
    head: String,
    title: String,
    body: String,
    login: String,
}

const NO_COMMIT: &str = "0000000000000000000000000000000000000000";

impl Refused {
    fn new(sample: &Sample) -> Self {
        let branch = "pinler/kit-refused".to_owned();
        Self {
            upstream: sample.upstream.clone(),
            main: sample.default_branch.clone(),
            path: sample.path.clone(),
            head: format!("{}:{branch}", sample.login),
            branch,
            title: "Add a refused salon".to_owned(),
            body: "Never opened.".to_owned(),
            login: sample.login.clone(),
        }
    }
}

/// Calls a write of the connected account that changes nothing.
async fn look_up(source: &dyn SourceControl, asked: Refused, which: WriteCall) -> Answer<()> {
    let Refused {
        upstream,
        main,
        path,
        head,
        title,
        login,
        ..
    } = asked;
    match which {
        WriteCall::Identify => source.identify(&call(), Nothing {}).await.map(done),
        WriteCall::Repository => source
            .repository(&call(), repository(&upstream))
            .await
            .map(done),
        WriteCall::BranchHead => {
            let branch = BranchIn {
                repository: upstream,
                branch: main,
            };
            source.branch_head(&call(), branch).await.map(done)
        }
        WriteCall::ReadFile => {
            let at = FileAt {
                repository: upstream,
                path,
                reference: main,
            };
            source.read_file(&call(), at).await.map(done)
        }
        WriteCall::FindPull => {
            let find = FindPull {
                repository: upstream,
                head,
            };
            source.find_pull(&call(), find).await.map(done)
        }
        WriteCall::PullState => {
            let pull = PullIn {
                repository: upstream,
                number: 1,
            };
            source.pull_state(&call(), pull).await.map(done)
        }
        _ => {
            let since = "2000-01-01T00:00:00Z".to_owned();
            let find = FindIssue {
                repository: upstream,
                login,
                title,
                since,
            };
            source.find_issue(&call(), find).await.map(done)
        }
    }
}

/// Calls a write of the connected account that would change something.
async fn change(source: &dyn SourceControl, asked: Refused, which: WriteCall) -> Answer<()> {
    let Refused {
        upstream,
        main,
        path,
        branch,
        head,
        title,
        body,
        ..
    } = asked;
    match which {
        WriteCall::Fork => source.fork(&call(), repository(&upstream)).await.map(done),
        WriteCall::EnsureBranch => {
            let ensure = EnsureBranch {
                repository: upstream,
                branch,
                sha: NO_COMMIT.to_owned(),
                default_branch: main,
            };
            source.ensure_branch(&call(), ensure).await.map(done)
        }
        WriteCall::WriteFile => {
            let change = WriteFile {
                repository: upstream,
                path,
                branch,
                content: body,
                message: title,
                sha: None,
            };
            source.write_file(&call(), change).await.map(done)
        }
        WriteCall::DeleteFile => {
            let change = DeleteFile {
                repository: upstream,
                path,
                branch,
                message: title,
                sha: NO_COMMIT.to_owned(),
            };
            source.delete_file(&call(), change).await.map(done)
        }
        WriteCall::OpenPull => {
            let pull = OpenPull {
                repository: upstream,
                title,
                body,
                head,
                base: main,
                from_fork: true,
            };
            source.open_pull(&call(), pull).await.map(done)
        }
        WriteCall::RenamePull => {
            let rename = RenamePull {
                repository: upstream,
                number: 1,
                title,
            };
            source.rename_pull(&call(), rename).await.map(done)
        }
        _ => {
            let issue = OpenIssue {
                repository: upstream,
                title,
                body,
            };
            source.open_issue(&call(), issue).await.map(done)
        }
    }
}

/// Calls a write with arguments that would work, so only the situation the bench plays makes it fail.
async fn write(source: &dyn SourceControl, sample: &Sample, which: WriteCall) -> Answer<()> {
    let asked = Refused::new(sample);
    let changes = matches!(
        which,
        WriteCall::Fork
            | WriteCall::EnsureBranch
            | WriteCall::WriteFile
            | WriteCall::DeleteFile
            | WriteCall::OpenPull
            | WriteCall::RenamePull
            | WriteCall::OpenIssue
    );
    if changes {
        return change(source, asked, which).await;
    }
    look_up(source, asked, which).await
}

fn expected_identify(host: Host<'_>, situation: Situation) -> Option<CallError> {
    match situation {
        Situation::Unreachable => Some(host.unreachable_for_now()),
        Situation::Status(401) => Some(host.token_refused()),
        Situation::Status(_) => Some(host.token_check_failed()),
        Situation::TooLarge => Some(host.too_much()),
        Situation::Incomplete => Some(host.no_account()),
        Situation::Limited | Situation::LoseAnswer => None,
    }
}

fn expected_write(
    host: Host<'_>,
    which: WriteCall,
    situation: Situation,
    attempt: &Attempt,
) -> Option<CallError> {
    if which == WriteCall::Identify {
        return expected_identify(host, situation);
    }
    let made_or_kept = which == WriteCall::EnsureBranch && situation == Situation::Status(422);
    if made_or_kept {
        return None;
    }
    match situation {
        Situation::Unreachable => Some(host.unreachable()),
        Situation::Status(status) => Some(host.refused(status, &attempt.step)),
        Situation::TooLarge => Some(host.too_much()),
        Situation::Incomplete => attempt.missing.map(|missing| host.incomplete(missing)),
        Situation::Limited | Situation::LoseAnswer => None,
    }
}

async fn every_write_failure_keeps_its_sentence(
    bench: &dyn Bench,
    source: &dyn SourceControl,
    sample: &Sample,
    form: Form,
) {
    let name = bench.host();
    let host = Host(&name);
    for which in WRITES {
        let attempt = attempt(which, sample);
        for situation in WRITE_SITUATIONS {
            let Some(expected) = expected_write(host, which, situation, &attempt) else {
                continue;
            };
            if !bench.next(situation).await {
                continue;
            }
            let case = format!("{form:?} {which:?} {situation:?}");
            let error = write(source, sample, which).await.expect_err(&case);
            assert!(
                same(&error, &expected),
                "{case}: {error:?}, expected {expected:?}"
            );
            let token_refused = error.kind == Failure::Halt;
            assert_eq!(
                token_refused,
                error.code == "token_refused",
                "{case}: only a refused token halts"
            );
        }
    }
}
