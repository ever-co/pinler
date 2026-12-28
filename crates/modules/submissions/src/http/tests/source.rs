// SPDX-License-Identifier: Apache-2.0
//! A source-control host that only reads, with one made-up list. A module meets plugins only through their contract,
//! so its tests bring their own host.

use std::collections::BTreeMap;
use std::future::pending;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_source_control_api::{
    Around, AroundPage, BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, Head,
    Host, Identity, MentionState, MentionsOf, OpenIssue, OpenPull, PathIn, Permissions, PullIn,
    PullRequestMention, PullState, Release, ReleasesOf, RenamePull, Repository, RepositoryCounts,
    RepositoryFacts, SourceControl, Step, StoredFile, TargetFile, Thread, ThreadIn, ThreadRef,
    WriteFile,
};
use tokio::sync::Notify;

/// The list file of the made-up list, with two sections and a link to another list.
pub(super) const LIST: &str = "# Awesome Databases\n\nSee also [Awesome Go](https://github.com/example-org/awesome-go).\n\n## Relational\n\n- [Ada DB](https://ada.example.com) - Stores rows.\n- [Zed SQL](https://zed.example.com) - Queries rows.\n\n## Graphs\n\n- [Node Store](https://node.example.com) - Stores graphs.\n";

/// A read the host holds until the test lets it answer.
#[derive(Debug, Default)]
pub(super) struct Pause {
    /// Told when the read arrived.
    pub(super) reached: Notify,
    /// Lets the read answer.
    pub(super) go_on: Notify,
}

/// The account that forks, writes and opens on the made-up host.
pub(super) const FORKER: &str = "maker";

/// What the host was asked to write, and what it holds after.
#[derive(Debug, Default, Clone)]
pub(super) struct Writes {
    /// The list file on each branch of a fork, by `repository:branch`.
    pub(super) branches: BTreeMap<String, String>,
    /// The files written, in order.
    pub(super) written: Vec<WriteFile>,
    /// The pull requests opened, in order, with what the host gave back.
    pub(super) pulls: Vec<(OpenPull, ThreadRef)>,
    /// The issues opened, in order, with what the host gave back.
    pub(super) issues: Vec<(OpenIssue, ThreadRef)>,
    /// The searches for an earlier pull request, and for an earlier issue.
    pub(super) pull_searches: Vec<FindPull>,
    pub(super) issue_searches: Vec<FindIssue>,
    /// The forks it made.
    pub(super) forks: usize,
    /// Whether the account may not fork, as when an organization blocks outside apps.
    pub(super) refuse_fork: bool,
    /// Whether the next pull request opens and its answer is lost.
    pub(super) lose_next_pull: bool,
    /// The write that is done and never answered, as when the process stops right after it.
    pub(super) never_answers: Option<&'static str>,
}

/// What the host holds and how it answers.
#[derive(Debug)]
struct Holds {
    list: String,
    thread: Option<Thread>,
    facts: Option<RepositoryFacts>,
    pause: Option<Arc<Pause>>,
    identity: Option<Identity>,
    reachable: bool,
    asked: Vec<&'static str>,
    writes: Writes,
}

/// The made-up host.
#[derive(Debug)]
pub(super) struct MadeUpSource {
    holds: Mutex<Holds>,
    /// Told when a write that is never answered is done.
    pub(super) done: Notify,
}

impl Default for MadeUpSource {
    fn default() -> Self {
        let holds = Holds {
            list: LIST.to_owned(),
            thread: None,
            facts: None,
            pause: None,
            identity: None,
            reachable: true,
            asked: Vec::new(),
            writes: Writes::default(),
        };
        Self {
            holds: Mutex::new(holds),
            done: Notify::new(),
        }
    }
}

impl MadeUpSource {
    fn read(&self, step: &'static str) -> Answer<String> {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.asked.push(step);
        if !holds.reachable {
            return Err(Host("GitHub").unreachable());
        }
        Ok(holds.list.clone())
    }

    /// Changes the list file.
    pub(super) fn write_list(&self, list: &str) {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.list = list.to_owned();
    }

    /// Sets the pull request or issue the host shows, or none.
    pub(super) fn show_thread(&self, thread: Option<Thread>) {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.thread = thread;
    }

    /// Sets the facts the host gives of every repository, or none.
    pub(super) fn show_facts(&self, facts: Option<RepositoryFacts>) {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.facts = facts;
    }

    /// Holds the next read of facts until the test lets it answer.
    pub(super) fn pause_facts(&self) -> Arc<Pause> {
        let pause = Arc::new(Pause::default());
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.pause = Some(pause.clone());
        pause
    }

    /// Sets the account every token stands for, with its scopes, or none: then the host refuses every token.
    pub(super) fn identify_as(&self, account: Option<(&str, &[&str])>) {
        let identity = account.map(|(login, scopes)| Identity {
            login: login.to_owned(),
            scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        });
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.identity = identity;
    }

    /// Makes every read fail as an unreachable host does, or answer again.
    pub(super) fn set_reachable(&self, reachable: bool) {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.reachable = reachable;
    }

    /// Lets the account fork, or not.
    pub(super) fn refuse_fork(&self, refused: bool) {
        self.holds().writes.refuse_fork = refused;
    }

    /// Opens the next pull request and loses its answer.
    pub(super) fn lose_next_pull(&self) {
        self.holds().writes.lose_next_pull = true;
    }

    /// Does the next write of this step and never answers it.
    pub(super) fn never_answer(&self, step: &'static str) {
        self.holds().writes.never_answers = Some(step);
    }

    /// Waits for good after the write the test named, and says that it is done.
    async fn answer_after(&self, step: &'static str) {
        let is_named = self.holds().writes.never_answers == Some(step);
        if is_named {
            self.holds().writes.never_answers = None;
            self.done.notify_one();
            pending::<()>().await;
        }
    }

    /// What it was asked to write, and holds.
    pub(super) fn writes(&self) -> Writes {
        self.holds().writes.clone()
    }

    fn holds(&self) -> std::sync::MutexGuard<'_, Holds> {
        self.holds.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts a write: noted, and refused while the host cannot be reached.
    fn writing(&self, step: &'static str) -> Answer<std::sync::MutexGuard<'_, Holds>> {
        let mut holds = self.holds();
        holds.asked.push(step);
        if !holds.reachable {
            return Err(Host("GitHub").unreachable());
        }
        Ok(holds)
    }

    /// The reads it got, in order.
    pub(super) fn asked(&self) -> Vec<&'static str> {
        let holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.asked.clone()
    }
}

fn only_reads() -> CallError {
    CallError::permanent("only_reads", "the made-up host of these tests only reads")
}

#[async_trait]
impl SourceControl for MadeUpSource {
    async fn facts(&self, _: &Call, _: Repository) -> Answer<Option<RepositoryFacts>> {
        self.read("facts")?;
        let (facts, pause) = {
            let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
            let facts = holds.facts.clone();
            (facts, holds.pause.take())
        };
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.go_on.notified().await;
        }
        Ok(facts)
    }

    async fn file(&self, _: &Call, input: PathIn) -> Answer<Option<TargetFile>> {
        let content = self.read("file")?;
        let is_list = input.path == "README.md";
        Ok(is_list.then(|| TargetFile {
            branch: "main".to_owned(),
            sha: "a1b2c3d".to_owned(),
            content,
        }))
    }

    async fn head(&self, _: &Call, _: Repository) -> Answer<Option<Head>> {
        self.read("head")?;
        Ok(Some(Head {
            branch: "main".to_owned(),
            sha: "a1b2c3d".to_owned(),
        }))
    }

    async fn exists(&self, _: &Call, _: PathIn) -> Answer<bool> {
        self.read("exists")?;
        Ok(false)
    }

    async fn thread(&self, _: &Call, _: ThreadIn) -> Answer<Option<Thread>> {
        self.read("thread")?;
        let holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(holds.thread.clone())
    }

    async fn mentions(
        &self,
        _: &Call,
        input: MentionsOf,
    ) -> Answer<Option<Vec<PullRequestMention>>> {
        self.read("mentions")?;
        let earlier = PullRequestMention {
            url: format!("https://github.com/{}/pull/7", input.repository),
            state: MentionState::Closed,
            merged: false,
            title: format!("Add {}", input.term),
        };
        Ok(Some(vec![earlier]))
    }

    async fn identify(&self, _: &Call, _: Nothing) -> Answer<Identity> {
        let mut holds = self.holds.lock().unwrap_or_else(PoisonError::into_inner);
        holds.asked.push("identify");
        if !holds.reachable {
            return Err(Host("GitHub").unreachable_for_now());
        }
        let identity = holds.identity.clone();
        identity.ok_or_else(|| Host("GitHub").token_refused())
    }

    async fn repository(&self, _: &Call, _: Repository) -> Answer<Option<Permissions>> {
        Err(only_reads())
    }

    async fn fork(&self, _: &Call, input: Repository) -> Answer<Repository> {
        let done = {
            let mut holds = self.writing("fork")?;
            if holds.writes.refuse_fork {
                return Err(Host("GitHub").refused(403, &Step::Fork(input.repository)));
            }
            holds.writes.forks += 1;
            let name = input.repository.rsplit('/').next().unwrap_or_default();
            Repository {
                repository: format!("{FORKER}/{name}"),
            }
        };
        self.answer_after("fork").await;
        Ok(done)
    }

    async fn branch_head(&self, _: &Call, input: BranchIn) -> Answer<Head> {
        let holds = self.writing("branch-head")?;
        Ok(Head {
            branch: input.branch,
            sha: format!("head-{}", holds.list.len()),
        })
    }

    async fn ensure_branch(&self, _: &Call, input: EnsureBranch) -> Answer<Nothing> {
        let done = {
            let mut holds = self.writing("ensure-branch")?;
            let list = holds.list.clone();
            let key = format!("{}:{}", input.repository, input.branch);
            holds.writes.branches.entry(key).or_insert(list);
            Nothing {}
        };
        self.answer_after("ensure-branch").await;
        Ok(done)
    }

    async fn read_file(&self, _: &Call, input: FileAt) -> Answer<Option<StoredFile>> {
        let holds = self.writing("read-file")?;
        let key = format!("{}:{}", input.repository, input.reference);
        let found = holds.writes.branches.get(&key);
        Ok(found.map(|content| StoredFile {
            sha: format!("blob-{}", content.len()),
            content: Some(content.clone()),
        }))
    }

    async fn write_file(&self, _: &Call, input: WriteFile) -> Answer<Nothing> {
        let done = {
            let mut holds = self.writing("write-file")?;
            let key = format!("{}:{}", input.repository, input.branch);
            let current = holds.writes.branches.get(&key);
            let sha = current.map(|content| format!("blob-{}", content.len()));
            if sha != input.sha {
                return Err(Host("GitHub").refused(409, &Step::WriteFile(input.path)));
            }
            holds.writes.branches.insert(key, input.content.clone());
            holds.writes.written.push(input);
            Nothing {}
        };
        self.answer_after("write-file").await;
        Ok(done)
    }

    async fn delete_file(&self, _: &Call, _: DeleteFile) -> Answer<Nothing> {
        Err(only_reads())
    }

    async fn find_pull(&self, _: &Call, input: FindPull) -> Answer<Option<ThreadRef>> {
        let mut holds = self.writing("find-pull")?;
        holds.writes.pull_searches.push(input.clone());
        let mut pulls = holds.writes.pulls.iter().rev();
        let found =
            pulls.find(|(pull, _)| pull.repository == input.repository && pull.head == input.head);
        Ok(found.map(|(_, opened)| opened.clone()))
    }

    async fn open_pull(&self, _: &Call, input: OpenPull) -> Answer<ThreadRef> {
        let done = {
            let mut holds = self.writing("open-pull")?;
            let number = holds.writes.pulls.len() as u64 + 7;
            let opened = ThreadRef {
                url: format!("https://github.com/{}/pull/{number}", input.repository),
                number,
                title: Some(input.title.clone()),
            };
            let repository = input.repository.clone();
            holds.writes.pulls.push((input, opened.clone()));
            if holds.writes.lose_next_pull {
                holds.writes.lose_next_pull = false;
                return Err(Host("GitHub").refused(502, &Step::OpenPull(repository)));
            }
            opened
        };
        self.answer_after("open-pull").await;
        Ok(done)
    }

    async fn pull_state(&self, _: &Call, _: PullIn) -> Answer<PullState> {
        Err(only_reads())
    }

    async fn rename_pull(&self, _: &Call, _: RenamePull) -> Answer<Nothing> {
        Err(only_reads())
    }

    async fn find_issue(&self, _: &Call, input: FindIssue) -> Answer<Option<ThreadRef>> {
        let mut holds = self.writing("find-issue")?;
        holds.writes.issue_searches.push(input.clone());
        let mut issues = holds.writes.issues.iter().rev();
        let found = issues
            .find(|(issue, _)| issue.repository == input.repository && issue.title == input.title);
        Ok(found.map(|(_, opened)| opened.clone()))
    }

    async fn open_issue(&self, _: &Call, input: OpenIssue) -> Answer<ThreadRef> {
        let done = {
            let mut holds = self.writing("open-issue")?;
            let number = holds.writes.issues.len() as u64 + 4;
            let opened = ThreadRef {
                url: format!("https://github.com/{}/issues/{number}", input.repository),
                number,
                title: Some(input.title.clone()),
            };
            holds.writes.issues.push((input, opened.clone()));
            opened
        };
        self.answer_after("open-issue").await;
        Ok(done)
    }

    async fn counts(&self, _: &Call, _: Repository) -> Answer<Option<RepositoryCounts>> {
        unreachable!("a submission counts nothing")
    }

    async fn releases(&self, _: &Call, _: ReleasesOf) -> Answer<Option<Vec<Release>>> {
        unreachable!("a submission asks for no release")
    }

    async fn people_around(&self, _: &Call, _: Around) -> Answer<AroundPage> {
        Err(Host("GitHub").cannot_say_who())
    }
}
