// SPDX-License-Identifier: Apache-2.0
//! What the fake host holds: accounts, repositories with their commits, pull requests and issues.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ever_pinler_source_control_api::{
    Identity, Release, RepositoryCounts, RepositoryFacts, ThreadComment, ThreadReview, TookPart,
};

/// How the next call to the fake host goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Next {
    /// The host cannot be reached.
    Unreachable,
    /// The host answers with this status. A read answered 404 finds nothing.
    Status(u16),
    /// The host limits the requests of this server.
    Limited,
    /// The host sends more than 10 MB.
    TooLarge,
    /// The host answers without what the step needs, and does nothing.
    Incomplete,
    /// The next call that changes something does it, and its answer is lost on the way back.
    LoseAnswer,
}

/// A file's version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Blob {
    pub(crate) sha: String,
    pub(crate) content: String,
}

/// The files of a commit, by path.
pub(crate) type Tree = BTreeMap<String, Blob>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pull {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) head: String,
    pub(crate) base: String,
    pub(crate) open: bool,
    pub(crate) merged: bool,
    pub(crate) author: String,
    pub(crate) reviews: Vec<ThreadReview>,
    pub(crate) comments: Vec<ThreadComment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue {
    pub(crate) number: u64,
    pub(crate) title: String,
    pub(crate) author: String,
    pub(crate) created_at: String,
    pub(crate) open: bool,
    pub(crate) state_reason: Option<String>,
    pub(crate) comments: Vec<ThreadComment>,
}

/// Something done around a repository, by a person or by a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Doing {
    pub(crate) done: TookPart,
    pub(crate) by_program: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Repo {
    pub(crate) default_branch: String,
    pub(crate) private: bool,
    pub(crate) facts: RepositoryFacts,
    pub(crate) counts: RepositoryCounts,
    /// The newest first.
    pub(crate) releases: Vec<Release>,
    pub(crate) branches: BTreeMap<String, String>,
    pub(crate) known: BTreeSet<String>,
    pub(crate) fork_of: Option<String>,
    pub(crate) pulls: Vec<Pull>,
    pub(crate) issues: Vec<Issue>,
    pub(crate) around: Vec<Doing>,
    pub(crate) threads: u64,
}

impl Repo {
    pub(crate) fn owner(name: &str) -> &str {
        name.split('/').next().unwrap_or_default()
    }

    pub(crate) fn next_number(&mut self) -> u64 {
        self.threads += 1;
        self.threads
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub(crate) accounts: BTreeMap<String, Identity>,
    pub(crate) repositories: BTreeMap<String, Repo>,
    pub(crate) commits: BTreeMap<String, Tree>,
    pub(crate) counter: u64,
    pub(crate) next: VecDeque<Next>,
    pub(crate) now: String,
    pub(crate) asked: Vec<&'static str>,
    pub(crate) lose: Option<&'static str>,
}

impl State {
    pub(crate) fn new_sha(&mut self) -> String {
        self.counter += 1;
        format!("{:040x}", 0x00c0_ffee_0000_u64 + self.counter)
    }

    /// Makes a commit with this tree, and gives its id.
    pub(crate) fn commit(&mut self, tree: Tree) -> String {
        let sha = self.new_sha();
        self.commits.insert(sha.clone(), tree);
        sha
    }

    /// The tree at a branch or a commit the repository knows.
    pub(crate) fn tree_at(&self, repository: &str, reference: &str) -> Option<&Tree> {
        let repo = self.repositories.get(repository)?;
        let by_branch = repo.branches.get(reference);
        let by_commit = repo.known.contains(reference).then_some(reference);
        let commit = by_branch.map(String::as_str).or(by_commit)?;
        self.commits.get(commit)
    }

    /// Takes the situation of the next call. A lost answer waits for a call that changes something.
    pub(crate) fn take_next(&mut self, changes: bool) -> Option<Next> {
        let waits = !changes && self.next.front() == Some(&Next::LoseAnswer);
        if waits {
            return None;
        }
        self.next.pop_front()
    }
}
