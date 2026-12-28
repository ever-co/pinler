// SPDX-License-Identifier: Apache-2.0
//! The fake host: a small repository in memory that reads, forks, branches, writes and opens threads as a source-control
//! host does, and fails as a test asks it to.

use std::cmp::Reverse;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_source_control_api::{
    Around, AroundPage, BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, Head,
    Host, Identity, LARGEST_FILE, Limit, MOST_RELEASES, MentionState, MentionsOf, Missing,
    OpenIssue, OpenPull, Part, PathIn, Permissions, PullIn, PullRequestMention, PullState, Release,
    ReleasesOf, RenamePull, Repository, RepositoryCounts, RepositoryFacts, SourceControl, Step,
    StoredFile, TargetFile, Thread, ThreadComment, ThreadIn, ThreadKind, ThreadRef, ThreadReview,
    TookPart, WriteFile, checked_path, file_too_large,
};
use time::format_description::well_known::Rfc3339;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

use crate::state::{Blob, Doing, Issue, Next, Pull, Repo, State, Tree};

/// The original of the sample.
pub const SAMPLE_UPSTREAM: &str = "lists/awesome-salons";
/// A repository the sample does not have.
pub const SAMPLE_ABSENT: &str = "lists/not-there";
/// The token of the sample account.
pub const SAMPLE_TOKEN: &str = "test-token";
/// The login of the sample account.
pub const SAMPLE_LOGIN: &str = "ada-example";
/// The file of the sample.
pub const SAMPLE_PATH: &str = "README.md";
/// Its text.
pub const SAMPLE_CONTENT: &str =
    "# Awesome salons\n\n- [Example Salon](https://salon.example.com)\n";
/// The moment the fake host stands at, until a test moves it.
pub const SAMPLE_NOW: &str = "2026-12-15T09:00:00Z";

/// How many entries a page of the people around a repository looks at, the ones of programs included.
const PAGE_AROUND: usize = 2;
/// How many requests the fake says it takes in an hour.
const REQUESTS: u64 = 5_000;

/// Who took part in the sample: what they did, when, on which page, and whether a program did it.
const AROUND: [(&str, Part, &str, &str, bool); 7] = [
    (
        "list-bot[bot]",
        Part::Issue,
        "issues/9",
        "2026-11-28T08:00:00Z",
        true,
    ),
    (
        "deps-bot[bot]",
        Part::Change,
        "pull/8",
        "2026-11-27T08:00:00Z",
        true,
    ),
    (
        "grace-example",
        Part::Issue,
        "issues/2",
        "2026-11-25T08:00:00Z",
        false,
    ),
    (
        "kofi-example",
        Part::Discussion,
        "discussions/7",
        "2026-11-22T15:30:00Z",
        false,
    ),
    (
        "list-keeper",
        Part::Review,
        "pull/1#review-1",
        "2026-11-20T10:00:00Z",
        false,
    ),
    (
        "grace-example",
        Part::Change,
        "pull/1",
        "2026-11-19T16:00:00Z",
        false,
    ),
    (
        "mina-example",
        Part::Fork,
        "forks",
        "2026-10-02T11:00:00Z",
        false,
    ),
];

/// What the fake does at the start of a write.
enum After {
    Go,
    Lose,
    Answered(u16),
}

/// A source-control host in memory. Clones share the host; each holds the token it was connected with.
#[derive(Debug, Clone)]
pub struct FakeHost {
    state: Arc<Mutex<State>>,
    token: Option<String>,
    name: String,
    address: String,
}

impl Default for FakeHost {
    fn default() -> Self {
        Self::sample()
    }
}

fn lost() -> CallError {
    CallError::answer_lost("the fake host lost the answer on purpose")
}

impl FakeHost {
    /// An empty host, named as a person knows it, with thread addresses under `address`.
    #[must_use]
    pub fn empty(name: &str, address: &str) -> Self {
        let state = State {
            now: SAMPLE_NOW.to_owned(),
            ..State::default()
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            token: None,
            name: name.to_owned(),
            address: address.trim_end_matches('/').to_owned(),
        }
    }

    /// The sample: the list `lists/awesome-salons` with one file, a merged pull request, an open issue and four people
    /// who took part, and the account `ada-example`, connected with its token.
    #[must_use]
    pub fn sample() -> Self {
        let host = Self::empty("GitHub", "https://github.test");
        host.add_account(SAMPLE_TOKEN, SAMPLE_LOGIN, &["public_repo"]);
        host.add_repository(SAMPLE_UPSTREAM, "main", &[(SAMPLE_PATH, SAMPLE_CONTENT)]);
        let facts = RepositoryFacts {
            created_at: Some("2019-04-02T10:00:00Z".to_owned()),
            stars: Some(1_250),
            forks: Some(210),
            license: Some("MIT".to_owned()),
            archived: Some(false),
            release_count: Some(3),
            first_release_at: Some("2019-06-01T08:00:00Z".to_owned()),
            pushed_at: Some("2026-12-01T12:00:00Z".to_owned()),
        };
        let counts = RepositoryCounts {
            stars: facts.stars,
            forks: facts.forks,
            open_issues: Some(1),
            contributors: Some(41),
        };
        host.count(SAMPLE_UPSTREAM, counts);
        host.release(SAMPLE_UPSTREAM, "v1.0", datetime!(2019-06-01 08:00 UTC));
        host.release(SAMPLE_UPSTREAM, "v1.1", datetime!(2023-02-10 08:00 UTC));
        host.release(SAMPLE_UPSTREAM, "v2.0", datetime!(2026-09-15 08:00 UTC));
        let mut state = host.lock();
        let repo = state.repositories.get_mut(SAMPLE_UPSTREAM);
        if let Some(repo) = repo {
            repo.facts = facts;
            let merged = Pull {
                number: repo.next_number(),
                title: "Add Example Salon".to_owned(),
                body: "Adds a salon in Leeds.".to_owned(),
                head: "grace-example:add-example-salon".to_owned(),
                base: "main".to_owned(),
                open: false,
                merged: true,
                author: "grace-example".to_owned(),
                reviews: vec![ThreadReview {
                    login: "list-keeper".to_owned(),
                    state: "APPROVED".to_owned(),
                    submitted_at: "2026-11-20T10:00:00Z".to_owned(),
                }],
                comments: vec![ThreadComment {
                    login: "list-bot[bot]".to_owned(),
                    bot: true,
                    created_at: "2026-11-20T09:00:00Z".to_owned(),
                    url: "https://github.test/lists/awesome-salons/pull/1#issuecomment-1"
                        .to_owned(),
                }],
            };
            repo.pulls.push(merged);
            let question = Issue {
                number: repo.next_number(),
                title: "Add a section for barbers?".to_owned(),
                author: "grace-example".to_owned(),
                created_at: "2026-11-25T08:00:00Z".to_owned(),
                open: true,
                state_reason: None,
                comments: Vec::new(),
            };
            repo.issues.push(question);
        }
        drop(state);
        host.add_people_of_the_sample(SAMPLE_UPSTREAM);
        host.connected_with(Some(SAMPLE_TOKEN.to_owned()))
    }

    /// The same host, connected with this token.
    #[must_use]
    pub fn connected_with(&self, token: Option<String>) -> Self {
        Self {
            token,
            ..self.clone()
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An account a token stands for.
    pub fn add_account(&self, token: &str, login: &str, scopes: &[&str]) {
        let identity = Identity {
            login: login.to_owned(),
            scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        };
        self.lock().accounts.insert(token.to_owned(), identity);
    }

    /// A public repository with these files on its default branch.
    pub fn add_repository(&self, name: &str, default_branch: &str, files: &[(&str, &str)]) {
        let mut state = self.lock();
        let mut tree = Tree::new();
        for (path, content) in files {
            let blob = Blob {
                sha: state.new_sha(),
                content: (*content).to_owned(),
            };
            tree.insert((*path).to_owned(), blob);
        }
        let commit = state.commit(tree);
        let mut repo = Repo {
            default_branch: default_branch.to_owned(),
            ..Repo::default()
        };
        repo.branches
            .insert(default_branch.to_owned(), commit.clone());
        repo.known.insert(commit);
        state.repositories.insert(name.to_owned(), repo);
    }

    /// The host counts so many from now on. A repository that is not there stays away.
    pub fn count(&self, name: &str, counts: RepositoryCounts) {
        if let Some(repo) = self.lock().repositories.get_mut(name) {
            repo.counts = counts;
        }
    }

    /// A release comes out.
    pub fn release(&self, name: &str, version: &str, at: OffsetDateTime) {
        let release = Release {
            version: version.to_owned(),
            title: None,
            url: format!("{}/{name}/releases/tag/{version}", self.address),
            at,
        };
        if let Some(repo) = self.lock().repositories.get_mut(name) {
            repo.releases.push(release);
            repo.releases.sort_by_key(|release| Reverse(release.at));
        }
    }

    /// Changes a file on the default branch, as the maintainers of a list do while an entry is on its way.
    pub fn change_upstream(&self, name: &str, path: &str, content: &str) {
        let mut state = self.lock();
        let Some(repo) = state.repositories.get(name) else {
            return;
        };
        let branch = repo.default_branch.clone();
        let head = repo.branches.get(&branch).cloned().unwrap_or_default();
        let mut tree = state.commits.get(&head).cloned().unwrap_or_default();
        let blob = Blob {
            sha: state.new_sha(),
            content: content.to_owned(),
        };
        tree.insert(path.to_owned(), blob);
        let commit = state.commit(tree);
        if let Some(repo) = state.repositories.get_mut(name) {
            repo.branches.insert(branch, commit.clone());
            repo.known.insert(commit);
        }
    }

    /// The people of the sample, and its two programs, around this repository.
    pub fn add_people_of_the_sample(&self, repository: &str) {
        for (login, part, page, at, by_program) in AROUND {
            let Some(at) = since(at) else { continue };
            let done = TookPart {
                login: login.to_owned(),
                name: (login == "grace-example").then(|| "Grace Example".to_owned()),
                link: format!("{}/{login}", self.address),
                part,
                record: format!("{}/{repository}/{page}", self.address),
                at,
            };
            if let Some(repo) = self.lock().repositories.get_mut(repository) {
                repo.around.push(Doing { done, by_program });
            }
        }
    }

    /// Makes the next call go this way.
    pub fn then(&self, next: Next) {
        self.lock().next.push_back(next);
    }

    /// The next call of this operation, such as `open-pull`, does its work and its answer is lost.
    pub fn lose_answer_of(&self, operation: &'static str) {
        self.lock().lose = Some(operation);
    }

    /// Moves the host's clock, which dates the issues it opens.
    pub fn set_now(&self, now: &str) {
        now.clone_into(&mut self.lock().now);
    }

    /// The operations called so far, in order.
    #[must_use]
    pub fn asked(&self) -> Vec<&'static str> {
        self.lock().asked.clone()
    }

    /// The pull requests of a repository, oldest first.
    #[must_use]
    pub fn pulls(&self, repository: &str) -> Vec<ThreadRef> {
        let state = self.lock();
        let repo = state.repositories.get(repository);
        let pulls = repo.map(|repo| {
            repo.pulls
                .iter()
                .map(|pull| self.pull_ref(repository, pull))
                .collect()
        });
        pulls.unwrap_or_default()
    }

    /// The issues of a repository, oldest first.
    #[must_use]
    pub fn issues(&self, repository: &str) -> Vec<ThreadRef> {
        let state = self.lock();
        let repo = state.repositories.get(repository);
        let issues = repo.map(|repo| {
            repo.issues
                .iter()
                .map(|issue| self.issue_ref(repository, issue))
                .collect()
        });
        issues.unwrap_or_default()
    }

    /// The text of a file at a branch or a commit.
    #[must_use]
    pub fn content(&self, repository: &str, reference: &str, path: &str) -> Option<String> {
        let state = self.lock();
        let tree = state.tree_at(repository, reference)?;
        tree.get(path).map(|blob| blob.content.clone())
    }

    fn host(&self) -> Host<'_> {
        Host(&self.name)
    }

    fn pull_ref(&self, repository: &str, pull: &Pull) -> ThreadRef {
        ThreadRef {
            url: format!("{}/{repository}/pull/{}", self.address, pull.number),
            number: pull.number,
            title: Some(pull.title.clone()),
        }
    }

    fn issue_ref(&self, repository: &str, issue: &Issue) -> ThreadRef {
        ThreadRef {
            url: format!("{}/{repository}/issues/{}", self.address, issue.number),
            number: issue.number,
            title: Some(issue.title.clone()),
        }
    }

    /// Starts a read. `Ok(false)` when the host answered that nothing is there.
    fn reading(
        &self,
        state: &mut State,
        operation: &'static str,
        failed: impl FnOnce() -> CallError,
    ) -> Answer<bool> {
        state.asked.push(operation);
        let host = self.host();
        match state.take_next(false) {
            None | Some(Next::Incomplete) => Ok(true),
            Some(Next::LoseAnswer) => Err(lost()),
            Some(Next::Unreachable) => Err(host.unreachable_for_now()),
            Some(Next::Limited) => Err(host.limiting()),
            Some(Next::TooLarge) => Err(host.too_much()),
            Some(Next::Status(404)) => Ok(false),
            Some(Next::Status(_)) => Err(failed()),
        }
    }

    /// The account of the connected token.
    fn account(&self, state: &State) -> Option<Identity> {
        let token = self.token.as_deref()?;
        state.accounts.get(token).cloned()
    }

    /// Starts a write with the connected token.
    fn writing(
        &self,
        state: &mut State,
        operation: &'static str,
        step: &Step,
        missing: Option<Missing>,
        changes: bool,
    ) -> Answer<(After, Identity)> {
        state.asked.push(operation);
        let host = self.host();
        let targeted = state.lose == Some(operation);
        if targeted {
            state.lose = None;
        }
        let after = match state.take_next(changes) {
            None if targeted => After::Lose,
            None => After::Go,
            Some(Next::LoseAnswer) => After::Lose,
            Some(Next::Unreachable) => return Err(host.unreachable()),
            Some(Next::Limited) => return Err(host.refused(429, step)),
            Some(Next::TooLarge) => return Err(host.too_much()),
            Some(Next::Status(status)) => After::Answered(status),
            Some(Next::Incomplete) => match missing {
                Some(missing) => return Err(host.incomplete(missing)),
                None => After::Go,
            },
        };
        let Some(account) = self.account(state) else {
            return Err(host.refused(401, step));
        };
        Ok((after, account))
    }

    fn answered(&self, after: &After, step: &Step) -> Answer<()> {
        if let After::Answered(status) = after {
            return Err(self.host().refused(*status, step));
        }
        Ok(())
    }

    /// The answer of a call that did its work. A lost answer is lost after the work was done.
    fn done<T>(after: &After, answer: T) -> Answer<T> {
        if matches!(after, After::Lose) {
            return Err(lost());
        }
        Ok(answer)
    }

    fn missing_step(&self, step: &Step) -> CallError {
        self.host().refused(404, step)
    }

    fn sync_fork(state: &mut State, fork: &str) {
        let Some(upstream) = state
            .repositories
            .get(fork)
            .and_then(|repo| repo.fork_of.clone())
        else {
            return;
        };
        let Some(original) = state.repositories.get(&upstream).cloned() else {
            return;
        };
        let head = original.branches.get(&original.default_branch).cloned();
        if let Some(repo) = state.repositories.get_mut(fork) {
            repo.known.extend(original.known);
            if let Some(head) = head {
                repo.branches.insert(repo.default_branch.clone(), head);
            }
        }
    }

    fn change_file(
        state: &mut State,
        repository: &str,
        branch: &str,
        path: &str,
        content: Option<&str>,
    ) {
        let head = state
            .repositories
            .get(repository)
            .and_then(|repo| repo.branches.get(branch).cloned());
        let mut tree = head
            .and_then(|head| state.commits.get(&head).cloned())
            .unwrap_or_default();
        match content {
            Some(content) => {
                let blob = Blob {
                    sha: state.new_sha(),
                    content: content.to_owned(),
                };
                tree.insert(path.to_owned(), blob);
            }
            None => {
                tree.remove(path);
            }
        }
        let commit = state.commit(tree);
        if let Some(repo) = state.repositories.get_mut(repository) {
            repo.branches.insert(branch.to_owned(), commit.clone());
            repo.known.insert(commit);
        }
    }
}

fn since(moment: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(moment, &Rfc3339).ok()
}

fn mention_state(open: bool) -> MentionState {
    if open {
        return MentionState::Open;
    }
    MentionState::Closed
}

fn names(text: &str, term: &str) -> bool {
    text.to_lowercase().contains(&term.to_lowercase())
}

#[async_trait]
impl SourceControl for FakeHost {
    async fn facts(&self, _: &Call, input: Repository) -> Answer<Option<RepositoryFacts>> {
        let mut state = self.lock();
        let what = format!("/repos/{}", input.repository);
        let there = self.reading(&mut state, "facts", || self.host().read_failed(&what))?;
        let repo = state.repositories.get(&input.repository).filter(|_| there);
        Ok(repo.map(|repo| repo.facts.clone()))
    }

    async fn file(&self, _: &Call, input: PathIn) -> Answer<Option<TargetFile>> {
        checked_path(&input.path)?;
        let mut state = self.lock();
        let what = format!("/repos/{}/contents/{}", input.repository, input.path);
        let there = self.reading(&mut state, "file", || self.host().read_failed(&what))?;
        let Some(repo) = state.repositories.get(&input.repository).filter(|_| there) else {
            return Ok(None);
        };
        let branch = repo.default_branch.clone();
        let blob = state
            .tree_at(&input.repository, &branch)
            .and_then(|tree| tree.get(&input.path));
        let Some(blob) = blob else {
            return Ok(None);
        };
        if blob.content.len() as u64 > LARGEST_FILE {
            return Err(file_too_large());
        }
        Ok(Some(TargetFile {
            branch,
            sha: blob.sha.clone(),
            content: blob.content.clone(),
        }))
    }

    async fn head(&self, _: &Call, input: Repository) -> Answer<Option<Head>> {
        let mut state = self.lock();
        let what = format!("/repos/{}", input.repository);
        let there = self.reading(&mut state, "head", || self.host().read_failed(&what))?;
        let repo = state.repositories.get(&input.repository).filter(|_| there);
        let head = repo.and_then(|repo| {
            let sha = repo.branches.get(&repo.default_branch)?;
            Some(Head {
                branch: repo.default_branch.clone(),
                sha: sha.clone(),
            })
        });
        Ok(head)
    }

    async fn exists(&self, _: &Call, input: PathIn) -> Answer<bool> {
        checked_path(&input.path)?;
        let mut state = self.lock();
        let there = self.reading(&mut state, "exists", || {
            self.host().check_failed(&input.path)
        })?;
        let repo = state.repositories.get(&input.repository).filter(|_| there);
        let Some(repo) = repo else {
            return Ok(false);
        };
        let branch = repo.default_branch.clone();
        let tree = state.tree_at(&input.repository, &branch);
        Ok(tree.is_some_and(|tree| tree.contains_key(&input.path)))
    }

    async fn thread(&self, _: &Call, input: ThreadIn) -> Answer<Option<Thread>> {
        let mut state = self.lock();
        let resource = match input.kind {
            ThreadKind::PullRequest => "pulls",
            ThreadKind::Issue => "issues",
        };
        let what = format!("/repos/{}/{resource}/{}", input.repository, input.number);
        let there = self.reading(&mut state, "thread", || self.host().read_failed(&what))?;
        let Some(repo) = state.repositories.get(&input.repository).filter(|_| there) else {
            return Ok(None);
        };
        let thread = match input.kind {
            ThreadKind::PullRequest => repo
                .pulls
                .iter()
                .find(|pull| pull.number == input.number)
                .map(|pull| Thread {
                    url: self.pull_ref(&input.repository, pull).url,
                    open: pull.open,
                    merged: pull.merged,
                    state_reason: None,
                    author: pull.author.clone(),
                    reviews: pull.reviews.clone(),
                    comments: pull.comments.clone(),
                }),
            ThreadKind::Issue => repo
                .issues
                .iter()
                .find(|issue| issue.number == input.number)
                .map(|issue| Thread {
                    url: self.issue_ref(&input.repository, issue).url,
                    open: issue.open,
                    merged: false,
                    state_reason: issue.state_reason.clone(),
                    author: issue.author.clone(),
                    reviews: Vec::new(),
                    comments: issue.comments.clone(),
                }),
        };
        Ok(thread)
    }

    async fn mentions(
        &self,
        _: &Call,
        input: MentionsOf,
    ) -> Answer<Option<Vec<PullRequestMention>>> {
        let mut state = self.lock();
        state.asked.push("mentions");
        if state.take_next(false).is_some() {
            return Ok(None);
        }
        let Some(repo) = state.repositories.get(&input.repository) else {
            return Ok(None);
        };
        let term = input.term.replace('"', "");
        let named = repo
            .pulls
            .iter()
            .rev()
            .filter(|pull| names(&pull.title, &term) || names(&pull.body, &term));
        let mentions = named.take(5).map(|pull| PullRequestMention {
            url: self.pull_ref(&input.repository, pull).url,
            state: mention_state(pull.open),
            merged: pull.merged,
            title: pull.title.clone(),
        });
        Ok(Some(mentions.collect()))
    }

    async fn identify(&self, _: &Call, _: Nothing) -> Answer<Identity> {
        let mut state = self.lock();
        state.asked.push("identify");
        let host = self.host();
        match state.take_next(false) {
            None | Some(Next::LoseAnswer) => {}
            Some(Next::Unreachable) => return Err(host.unreachable_for_now()),
            Some(Next::Status(401)) => return Err(host.token_refused()),
            Some(Next::Status(_) | Next::Limited) => return Err(host.token_check_failed()),
            Some(Next::TooLarge) => return Err(host.too_much()),
            Some(Next::Incomplete) => return Err(host.no_account()),
        }
        self.account(&state).ok_or_else(|| host.token_refused())
    }

    async fn repository(&self, _: &Call, input: Repository) -> Answer<Option<Permissions>> {
        let mut state = self.lock();
        let step = Step::Read(input.repository.clone());
        let (after, account) = self.writing(
            &mut state,
            "repository",
            &step,
            Some(Missing::DefaultBranch),
            false,
        )?;
        if matches!(after, After::Answered(404)) {
            return Ok(None);
        }
        self.answered(&after, &step)?;
        let owner = Repo::owner(&input.repository);
        let mine = owner == account.login;
        let repo = state
            .repositories
            .get(&input.repository)
            .filter(|repo| !repo.private || mine);
        let permissions = repo.map(|repo| Permissions {
            default_branch: repo.default_branch.clone(),
            can_push: mine,
            private: repo.private,
        });
        Self::done(&after, permissions)
    }

    async fn fork(&self, _: &Call, input: Repository) -> Answer<Repository> {
        let mut state = self.lock();
        let step = Step::Fork(input.repository.clone());
        let (after, account) =
            self.writing(&mut state, "fork", &step, Some(Missing::Fork), true)?;
        self.answered(&after, &step)?;
        let Some(original) = state.repositories.get(&input.repository).cloned() else {
            return Err(self.missing_step(&step));
        };
        let name = input.repository.split('/').nth(1).unwrap_or_default();
        let fork = format!("{}/{name}", account.login);
        if !state.repositories.contains_key(&fork) {
            let mut copy = Repo {
                default_branch: original.default_branch.clone(),
                known: original.known.clone(),
                fork_of: Some(input.repository.clone()),
                ..Repo::default()
            };
            let head = original
                .branches
                .get(&original.default_branch)
                .cloned()
                .unwrap_or_default();
            copy.branches.insert(original.default_branch, head);
            state.repositories.insert(fork.clone(), copy);
        }
        Self::done(&after, Repository { repository: fork })
    }

    async fn branch_head(&self, _: &Call, input: BranchIn) -> Answer<Head> {
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(
            &mut state,
            "branch-head",
            &step,
            Some(Missing::BranchHead),
            false,
        )?;
        self.answered(&after, &step)?;
        let repo = state.repositories.get(&input.repository);
        let Some(sha) = repo.and_then(|repo| repo.branches.get(&input.branch)) else {
            return Err(self.missing_step(&step));
        };
        let head = Head {
            branch: input.branch,
            sha: sha.clone(),
        };
        Self::done(&after, head)
    }

    async fn ensure_branch(&self, _: &Call, input: EnsureBranch) -> Answer<Nothing> {
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(&mut state, "ensure-branch", &step, None, true)?;
        let made_or_kept = matches!(after, After::Answered(422));
        if !made_or_kept {
            self.answered(&after, &step)?;
        }
        let Some(repo) = state.repositories.get(&input.repository) else {
            return Err(self.missing_step(&step));
        };
        if repo.branches.contains_key(&input.branch) {
            return Self::done(&after, Nothing {});
        }
        if !repo.known.contains(&input.sha) {
            Self::sync_fork(&mut state, &input.repository);
        }
        let Some(repo) = state.repositories.get_mut(&input.repository) else {
            return Err(self.missing_step(&step));
        };
        if !repo.known.contains(&input.sha) {
            return Err(self.host().refused(422, &step));
        }
        repo.branches.insert(input.branch, input.sha);
        Self::done(&after, Nothing {})
    }

    async fn read_file(&self, _: &Call, input: FileAt) -> Answer<Option<StoredFile>> {
        checked_path(&input.path)?;
        let mut state = self.lock();
        let step = input.step();
        let (after, _) =
            self.writing(&mut state, "read-file", &step, Some(Missing::File), false)?;
        if matches!(after, After::Answered(404)) {
            return Ok(None);
        }
        self.answered(&after, &step)?;
        let tree = state.tree_at(&input.repository, &input.reference);
        let blob = tree.and_then(|tree| tree.get(&input.path));
        let stored = blob.map(|blob| StoredFile {
            sha: blob.sha.clone(),
            content: Some(blob.content.clone()),
        });
        Self::done(&after, stored)
    }

    async fn write_file(&self, _: &Call, input: WriteFile) -> Answer<Nothing> {
        checked_path(&input.path)?;
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(&mut state, "write-file", &step, None, true)?;
        self.answered(&after, &step)?;
        let has_branch = state
            .repositories
            .get(&input.repository)
            .is_some_and(|repo| repo.branches.contains_key(&input.branch));
        if !has_branch {
            return Err(self.missing_step(&step));
        }
        let tree = state.tree_at(&input.repository, &input.branch);
        let current = tree
            .and_then(|tree| tree.get(&input.path))
            .map(|blob| blob.sha.clone());
        match (current, &input.sha) {
            (None, None) => {}
            (Some(_), None) => return Err(self.host().refused(422, &step)),
            (Some(current), Some(given)) if current == *given => {}
            _ => return Err(self.host().refused(409, &step)),
        }
        Self::change_file(
            &mut state,
            &input.repository,
            &input.branch,
            &input.path,
            Some(&input.content),
        );
        Self::done(&after, Nothing {})
    }

    async fn delete_file(&self, _: &Call, input: DeleteFile) -> Answer<Nothing> {
        checked_path(&input.path)?;
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(&mut state, "delete-file", &step, None, true)?;
        self.answered(&after, &step)?;
        let tree = state.tree_at(&input.repository, &input.branch);
        let current = tree
            .and_then(|tree| tree.get(&input.path))
            .map(|blob| blob.sha.clone());
        let Some(current) = current else {
            return Err(self.missing_step(&step));
        };
        if current != input.sha {
            return Err(self.host().refused(409, &step));
        }
        Self::change_file(
            &mut state,
            &input.repository,
            &input.branch,
            &input.path,
            None,
        );
        Self::done(&after, Nothing {})
    }

    async fn find_pull(&self, _: &Call, input: FindPull) -> Answer<Option<ThreadRef>> {
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(
            &mut state,
            "find-pull",
            &step,
            Some(Missing::Address),
            false,
        )?;
        self.answered(&after, &step)?;
        let Some(repo) = state.repositories.get(&input.repository) else {
            return Err(self.missing_step(&step));
        };
        let latest = repo.pulls.iter().rev().find(|pull| pull.head == input.head);
        let found = latest.map(|pull| self.pull_ref(&input.repository, pull));
        Self::done(&after, found)
    }

    async fn open_pull(&self, _: &Call, input: OpenPull) -> Answer<ThreadRef> {
        let mut state = self.lock();
        let step = input.step();
        let (after, account) =
            self.writing(&mut state, "open-pull", &step, Some(Missing::Address), true)?;
        self.answered(&after, &step)?;
        if !state.repositories.contains_key(&input.repository) {
            return Err(self.missing_step(&step));
        }
        let (owner, branch) = input.head.split_once(':').unwrap_or_default();
        let name = input.repository.split('/').nth(1).unwrap_or_default();
        let source = format!("{owner}/{name}");
        let has_head = state
            .repositories
            .get(&source)
            .is_some_and(|repo| repo.branches.contains_key(branch));
        let Some(repo) = state.repositories.get_mut(&input.repository) else {
            return Err(self.missing_step(&step));
        };
        let already = repo
            .pulls
            .iter()
            .any(|pull| pull.open && pull.head == input.head);
        if !has_head || already {
            return Err(self.host().refused(422, &step));
        }
        let pull = Pull {
            number: repo.next_number(),
            title: input.title,
            body: input.body,
            head: input.head,
            base: input.base,
            open: true,
            merged: false,
            author: account.login,
            reviews: Vec::new(),
            comments: Vec::new(),
        };
        let opened = self.pull_ref(&input.repository, &pull);
        repo.pulls.push(pull);
        Self::done(&after, opened)
    }

    async fn pull_state(&self, _: &Call, input: PullIn) -> Answer<PullState> {
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(&mut state, "pull-state", &step, None, false)?;
        self.answered(&after, &step)?;
        let repo = state.repositories.get(&input.repository);
        let pull = repo.and_then(|repo| repo.pulls.iter().find(|pull| pull.number == input.number));
        let Some(pull) = pull else {
            return Err(self.missing_step(&step));
        };
        let branch = pull
            .head
            .split_once(':')
            .map(|(_, branch)| branch.to_owned());
        let stands = PullState {
            open: pull.open,
            branch,
            base: Some(pull.base.clone()),
        };
        Self::done(&after, stands)
    }

    async fn rename_pull(&self, _: &Call, input: RenamePull) -> Answer<Nothing> {
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(&mut state, "rename-pull", &step, None, true)?;
        self.answered(&after, &step)?;
        let repo = state.repositories.get_mut(&input.repository);
        let pull = repo.and_then(|repo| {
            repo.pulls
                .iter_mut()
                .find(|pull| pull.number == input.number)
        });
        let Some(pull) = pull else {
            return Err(self.missing_step(&step));
        };
        pull.title = input.title;
        Self::done(&after, Nothing {})
    }

    async fn find_issue(&self, _: &Call, input: FindIssue) -> Answer<Option<ThreadRef>> {
        let mut state = self.lock();
        let step = input.step();
        let (after, _) = self.writing(
            &mut state,
            "find-issue",
            &step,
            Some(Missing::Address),
            false,
        )?;
        self.answered(&after, &step)?;
        let Some(repo) = state.repositories.get(&input.repository) else {
            return Err(self.missing_step(&step));
        };
        let from = since(&input.since);
        let opened_since = |issue: &&Issue| {
            since(&issue.created_at).is_some_and(|created| from.is_some_and(|from| created >= from))
        };
        let newest = repo
            .issues
            .iter()
            .rev()
            .filter(|issue| issue.author == input.login)
            .take(100);
        let mut matching = newest
            .filter(|issue| issue.title == input.title)
            .filter(opened_since);
        let found = matching
            .next()
            .map(|issue| self.issue_ref(&input.repository, issue));
        Self::done(&after, found)
    }

    async fn open_issue(&self, _: &Call, input: OpenIssue) -> Answer<ThreadRef> {
        let mut state = self.lock();
        let step = input.step();
        let (after, account) = self.writing(
            &mut state,
            "open-issue",
            &step,
            Some(Missing::Address),
            true,
        )?;
        self.answered(&after, &step)?;
        let now = state.now.clone();
        let Some(repo) = state.repositories.get_mut(&input.repository) else {
            return Err(self.missing_step(&step));
        };
        let issue = Issue {
            number: repo.next_number(),
            title: input.title,
            author: account.login,
            created_at: now,
            open: true,
            state_reason: None,
            comments: Vec::new(),
        };
        let opened = self.issue_ref(&input.repository, &issue);
        repo.issues.push(issue);
        Self::done(&after, opened)
    }

    async fn counts(&self, _: &Call, input: Repository) -> Answer<Option<RepositoryCounts>> {
        let mut state = self.lock();
        let what = format!("/repos/{}", input.repository);
        let there = self.reading(&mut state, "counts", || self.host().read_failed(&what))?;
        let repo = state.repositories.get(&input.repository).filter(|_| there);
        Ok(repo.map(|repo| repo.counts))
    }

    async fn releases(&self, _: &Call, input: ReleasesOf) -> Answer<Option<Vec<Release>>> {
        let mut state = self.lock();
        let what = format!("/repos/{}/releases", input.repository);
        let there = self.reading(&mut state, "releases", || self.host().read_failed(&what))?;
        let repo = state.repositories.get(&input.repository).filter(|_| there);
        let limit = input.limit.clamp(1, MOST_RELEASES) as usize;
        let newest = |repo: &Repo| repo.releases.iter().take(limit).cloned().collect();
        Ok(repo.map(newest))
    }

    async fn people_around(&self, _: &Call, input: Around) -> Answer<AroundPage> {
        let mut state = self.lock();
        if state.next.front() == Some(&Next::Limited) {
            state.next.pop_front();
            state.asked.push("people-around");
            return Err(self.host().limiting());
        }
        let step = input.step();
        let (after, _) = self.writing(&mut state, "people-around", &step, None, false)?;
        let gone = matches!(after, After::Answered(404));
        if !gone {
            self.answered(&after, &step)?;
        }
        let asked = u64::try_from(state.asked.len()).unwrap_or(REQUESTS);
        let limit = since(&state.now).map(|now| Limit {
            left: REQUESTS.saturating_sub(asked),
            of: REQUESTS,
            until: now + Duration::HOUR,
        });
        let repo = state.repositories.get(&input.repository);
        let around = repo.filter(|_| !gone && !input.parts.is_empty());
        let around = around.map_or(&[][..], |repo| &repo.around);
        let from: usize = input
            .cursor
            .and_then(|cursor| cursor.parse().ok())
            .unwrap_or(0);
        let looked_at = around.iter().skip(from).take(PAGE_AROUND);
        let people = looked_at
            .filter(|doing| !doing.by_program)
            .filter(|doing| input.parts.contains(&doing.done.part) && doing.done.at >= input.since)
            .map(|doing| doing.done.clone());
        let page = AroundPage {
            people: people.collect(),
            cursor: (from + PAGE_AROUND < around.len()).then(|| (from + PAGE_AROUND).to_string()),
            limit,
        };
        Self::done(&after, page)
    }
}
