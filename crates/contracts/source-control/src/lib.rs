// SPDX-License-Identifier: Apache-2.0
//! The seam for a source-control host, `source.control@1`.
//!
//! Reading never acts for a person: it uses the operator's optional read token, which only raises the host's limit.
//! Writing uses the token the workspace connected, so each action shows on the host as that person's own. The two are
//! separate operations: the eight reads are `facts`, `file`, `head`, `exists`, `thread`, `mentions`, `counts` and
//! `releases`; the others use the connected account and start with `identify`.
//!
//! A failure carries the old sentence for a person and the old retry flag: [`Host`] words every one of them, so each
//! plugin says the same. [`SourceClient`] keeps the rules around a call, and sends a pull request or an issue so that
//! a repeated send finds what an interrupted one opened.

mod client;
mod effect;
mod refusal;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

pub use client::{SourceClient, checked_path};
pub use effect::{Effect, effect_of};
pub use refusal::{
    FILE_TOO_LARGE, Host, INVALID_PATH, LARGEST_ANSWER, LARGEST_FILE, LIMIT_WAIT, Missing,
    READ_SECONDS, Step, WRITE_SECONDS, file_too_large, invalid_path,
};

/// What the host says of a repository, each where it says it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryFacts {
    /// When it was made.
    pub created_at: Option<String>,
    /// How many people starred it.
    pub stars: Option<u64>,
    /// How many forks it has.
    pub forks: Option<u64>,
    /// Its licence, by its short id where it has one, else by its name.
    pub license: Option<String>,
    /// Whether it is archived.
    pub archived: Option<bool>,
    /// How many releases it has.
    pub release_count: Option<u64>,
    /// When its first release came out.
    pub first_release_at: Option<String>,
    /// When it last changed.
    pub pushed_at: Option<String>,
}

/// A repository by its full name, `owner/name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Repository {
    /// `owner/name`.
    pub repository: String,
}

/// A file of a repository, on its default branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PathIn {
    /// `owner/name`.
    pub repository: String,
    /// Its path, segments joined by `/`.
    pub path: String,
}

/// A file with the commit of the branch it was read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TargetFile {
    /// The default branch.
    pub branch: String,
    /// The id of the file's version.
    pub sha: String,
    /// Its text.
    pub content: String,
}

/// The commit at the end of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Head {
    /// The branch.
    pub branch: String,
    /// The commit.
    pub sha: String,
}

/// A pull request or an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadKind {
    /// A pull request.
    PullRequest,
    /// An issue.
    Issue,
}

/// A thread by its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadIn {
    /// `owner/name`.
    pub repository: String,
    /// A pull request or an issue.
    pub kind: ThreadKind,
    /// Its number.
    pub number: u64,
}

/// A review of a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThreadReview {
    /// Who reviewed.
    pub login: String,
    /// Such as `APPROVED` or `CHANGES_REQUESTED`.
    pub state: String,
    /// When.
    pub submitted_at: String,
}

/// A comment on a thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThreadComment {
    /// Who wrote it.
    pub login: String,
    /// Whether a program wrote it.
    pub bot: bool,
    /// When.
    pub created_at: String,
    /// Its address.
    pub url: String,
}

/// A pull request or an issue as the host shows it, reduced to what decides where a submission stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    /// Its address.
    pub url: String,
    /// Whether it is open.
    pub open: bool,
    /// Whether it was merged.
    pub merged: bool,
    /// Why it was closed, as the host words it.
    pub state_reason: Option<String>,
    /// Who opened it.
    pub author: String,
    /// The reviews of a pull request, empty for an issue.
    pub reviews: Vec<ThreadReview>,
    /// The latest comments, oldest first.
    pub comments: Vec<ThreadComment>,
}

/// Earlier pull requests of a repository that name a term.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MentionsOf {
    /// `owner/name`.
    pub repository: String,
    /// The term, such as the name of a product.
    pub term: String,
}

/// Whether a pull request is open or closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MentionState {
    /// Still open.
    Open,
    /// Closed, merged or not.
    Closed,
}

/// An earlier pull request that names the term.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestMention {
    /// Its address.
    pub url: String,
    /// Open or closed.
    pub state: MentionState,
    /// Whether it was merged.
    pub merged: bool,
    /// Its title.
    pub title: String,
}

/// The account of the connected token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Identity {
    /// Its login.
    pub login: String,
    /// What the token may do, as the host names it.
    pub scopes: Vec<String>,
}

/// What the connected account may do with a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    /// Its default branch.
    pub default_branch: String,
    /// Whether the account may push to it.
    pub can_push: bool,
    /// Whether it is private.
    pub private: bool,
}

/// A branch of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BranchIn {
    /// `owner/name`.
    pub repository: String,
    /// The branch.
    pub branch: String,
}

/// A branch to make at a commit, kept as it is when it is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnsureBranch {
    /// The fork, `owner/name`.
    pub repository: String,
    /// The branch.
    pub branch: String,
    /// The commit it starts at.
    pub sha: String,
    /// The branch of the original a fork made long ago is brought up to date from, when it lacks the commit.
    pub default_branch: String,
}

/// A file at a branch or a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileAt {
    /// `owner/name`.
    pub repository: String,
    /// Its path.
    pub path: String,
    /// The branch or the commit.
    pub reference: String,
}

/// A file as the connected account reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredFile {
    /// The id of the file's version, which a write or a removal names.
    pub sha: String,
    /// Its text, when the host sent it.
    pub content: Option<String>,
}

/// A file to write on a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WriteFile {
    /// `owner/name`.
    pub repository: String,
    /// Its path.
    pub path: String,
    /// The branch.
    pub branch: String,
    /// The text.
    pub content: String,
    /// The message of the commit.
    pub message: String,
    /// The version it replaces. Without one the file is new.
    pub sha: Option<String>,
}

/// A file to remove from a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteFile {
    /// `owner/name`.
    pub repository: String,
    /// Its path.
    pub path: String,
    /// The branch.
    pub branch: String,
    /// The message of the commit.
    pub message: String,
    /// The version it removes.
    pub sha: String,
}

/// A pull request or an issue the account opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadRef {
    /// Its address.
    pub url: String,
    /// Its number.
    pub number: u64,
    /// Its title, where the host sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// The pull request of a branch, open or closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindPull {
    /// The repository it was opened on.
    pub repository: String,
    /// Its head, `owner:branch`.
    pub head: String,
}

/// A pull request to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenPull {
    /// The repository to open it on.
    pub repository: String,
    /// Its title.
    pub title: String,
    /// Its text.
    pub body: String,
    /// The branch with the change, `owner:branch`.
    pub head: String,
    /// The branch it goes into.
    pub base: String,
    /// Whether the head is on a fork, which lets the maintainers of the original fix it up.
    pub from_fork: bool,
}

/// A pull request by its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullIn {
    /// `owner/name`.
    pub repository: String,
    /// Its number.
    pub number: u64,
}

/// Where a pull request stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullState {
    /// Whether it is open.
    pub open: bool,
    /// Its branch.
    pub branch: Option<String>,
    /// The branch it goes into.
    pub base: Option<String>,
}

/// A new title for a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RenamePull {
    /// `owner/name`.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// The title.
    pub title: String,
}

/// The issue an account opened since a moment, by its title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindIssue {
    /// `owner/name`.
    pub repository: String,
    /// The account that opened it.
    pub login: String,
    /// Its title.
    pub title: String,
    /// The moment, in RFC 3339, from which it counts.
    pub since: String,
}

/// An issue to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenIssue {
    /// `owner/name`.
    pub repository: String,
    /// Its title.
    pub title: String,
    /// Its text.
    pub body: String,
}

/// What somebody did with a repository. Whoever only starred or watches one took no part, so there is no word for it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    /// Sent a change, such as a pull request.
    Change,
    /// Reviewed a change.
    Review,
    /// Opened an issue.
    Issue,
    /// Opened a discussion.
    Discussion,
    /// Made a fork.
    Fork,
}

/// The people around a repository to look for, a page at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Around {
    /// `owner/name`.
    pub repository: String,
    /// What they did. Nothing asked is nobody found.
    pub parts: Vec<Part>,
    /// Only what they did at this moment or later.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub since: OffsetDateTime,
    /// Where the page starts: the `cursor` of the page before, or nothing for the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// One thing a person did with a repository. It has no place for an address, a photo, a place or a text they wrote, so
/// no host can pass one on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TookPart {
    /// Their login.
    pub login: String,
    /// Their name, where the host sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Their page on the host.
    pub link: String,
    /// What they did.
    pub part: Part,
    /// The page of what they did, such as the issue. Whoever answers them answers there.
    pub record: String,
    /// When they did it.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// How many requests the host still takes from the connected account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Limit {
    /// How many are left.
    pub left: u64,
    /// How many there are.
    pub of: u64,
    /// When the count starts again.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
}

/// What a host counts of a repository, each where it says it. These are numbers only: nobody who is counted has a place
/// here, so no host can pass one on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryCounts {
    /// How many people starred it.
    pub stars: Option<u64>,
    /// How many forks it has.
    pub forks: Option<u64>,
    /// How many issues are open. A host that counts open pull requests among them does so here as well.
    pub open_issues: Option<u64>,
    /// How many people have sent a change that was taken in.
    pub contributors: Option<u64>,
}

/// The newest releases of a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReleasesOf {
    /// `owner/name`.
    pub repository: String,
    /// At most so many. No answer has more than [`MOST_RELEASES`].
    pub limit: u32,
}

/// The most releases one answer has.
pub const MOST_RELEASES: u32 = 100;

/// A release that is out. It has no place for whoever made it, and none for its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Release {
    /// The version, as its tag names it.
    pub version: String,
    /// Its title, where it has one of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its page on the host.
    pub url: String,
    /// When it came out.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// A page of the people around a repository, in an order of the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AroundPage {
    /// What they did, one entry for each thing.
    pub people: Vec<TookPart>,
    /// Where the next page starts, or nothing after the last. A page may be empty and still have a next one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The limit of the host after this page, where it says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Limit>,
}

contract! {
    /// A source-control host, connected by a workspace with a person's token, and read with the operator's.
    ///
    /// Every failure is a [`CallError`](ever_pinler_core::contract::CallError) with the sentence [`Host`] words for a
    /// person: retry later (a rate limit included), permanent, or halt when the host refused the connected token.
    /// Something that is not there is a normal answer.
    pub trait SourceControl = "source.control" @ 1, Connection {
        /// What the host says of a repository, with its releases counted. Nothing when there is none.
        fn facts(Repository) -> Option<RepositoryFacts> as "facts", resend Safe;
        /// A file on the default branch, at most 5 MB. Nothing when there is none.
        fn file(PathIn) -> Option<TargetFile> as "file", resend Safe;
        /// The commit at the end of the default branch, which a new file would branch from.
        fn head(Repository) -> Option<Head> as "head", resend Safe;
        /// Whether a path is there on the default branch.
        fn exists(PathIn) -> bool as "exists", resend Safe;
        /// A pull request or an issue with its reviews and its latest comments. Nothing when there is none.
        fn thread(ThreadIn) -> Option<Thread> as "thread", resend Safe;
        /// At most five earlier pull requests that name the term. Nothing when the host could not say.
        fn mentions(MentionsOf) -> Option<Vec<PullRequestMention>> as "mentions", resend Safe;
        /// What the host counts of a repository. It is apart from `facts`, because counting who sent a change is one
        /// request more. Nothing when there is no such repository.
        fn counts(Repository) -> Option<RepositoryCounts> as "counts", resend Safe;
        /// The newest releases, the newest first. Nothing when there is no such repository.
        fn releases(ReleasesOf) -> Option<Vec<Release>> as "releases", resend Safe;

        /// The account of the connected token, with its scopes.
        fn identify(Nothing) -> Identity as "identify", resend Safe;
        /// What the account may do with a repository. Nothing when it does not exist or the account cannot see it.
        fn repository(Repository) -> Option<Permissions> as "repository", resend Safe;
        /// A fork of the repository with its default branch only. The fork the account has already comes back.
        fn fork(Repository) -> Repository as "fork", resend Safe;
        /// The commit at the end of a branch.
        fn branch_head(BranchIn) -> Head as "branch-head", resend Safe;
        /// Makes a branch, or keeps it as it is when it is there.
        fn ensure_branch(EnsureBranch) -> Nothing as "ensure-branch", resend Safe;
        /// A file at a branch or a commit. Nothing when there is none.
        fn read_file(FileAt) -> Option<StoredFile> as "read-file", resend Safe;
        /// Writes a file. A lost answer is not asked again: the next attempt reads the file first.
        fn write_file(WriteFile) -> Nothing as "write-file", resend Never;
        /// Removes a file. A lost answer is not asked again: the next attempt reads the file first.
        fn delete_file(DeleteFile) -> Nothing as "delete-file", resend Never;
        /// The latest pull request of a head, open or closed.
        fn find_pull(FindPull) -> Option<ThreadRef> as "find-pull", resend Safe;
        /// Opens a pull request. A lost answer is not asked again: the next attempt looks for it first.
        fn open_pull(OpenPull) -> ThreadRef as "open-pull", resend Never;
        /// Where a pull request stands.
        fn pull_state(PullIn) -> PullState as "pull-state", resend Safe;
        /// Gives a pull request a new title.
        fn rename_pull(RenamePull) -> Nothing as "rename-pull", resend Safe;
        /// The newest issue with this title that the account opened since the moment, among its last hundred.
        fn find_issue(FindIssue) -> Option<ThreadRef> as "find-issue", resend Safe;
        /// Opens an issue. A lost answer is not asked again: the next attempt looks for it first.
        fn open_issue(OpenIssue) -> ThreadRef as "open-issue", resend Never;
        /// The people who took part in a repository since a moment, a page at a time: never who starred it, never an
        /// address, never a program. Nobody when the repository is not there. A module asks through
        /// [`SourceClient::people_around`], which first makes sure the account may write to the repository.
        fn people_around(Around) -> AroundPage as "people-around", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn what_could_be_done_twice_is_never_asked_again() {
        let operations = <dyn SourceControl as Contract>::operations();
        assert_eq!(operations.len(), 23);
        let never: Vec<&str> = operations
            .iter()
            .filter(|one| one.resend == Resend::Never)
            .map(|one| one.name.as_str())
            .collect();
        assert_eq!(
            never,
            ["write-file", "delete-file", "open-pull", "open-issue"]
        );
        let name = <dyn SourceControl as Contract>::CONTRACT.to_string();
        assert_eq!(name, "source.control@1");
    }

    /// The names of the members of a type in the JSON form.
    fn members<T: JsonSchema>() -> Vec<String> {
        let schema = schemars::schema_for!(T).to_value();
        let members = schema["properties"].as_object().expect("an object").keys();
        let mut names: Vec<String> = members.cloned().collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn whoever_took_part_has_no_field_for_an_address_and_a_star_is_no_part() {
        let who = ["at", "link", "login", "name", "part", "record"];
        assert_eq!(
            members::<TookPart>(),
            who,
            "a new member needs the owner's yes"
        );
        assert_eq!(members::<AroundPage>(), ["cursor", "limit", "people"]);
        assert_eq!(
            members::<Around>(),
            ["cursor", "parts", "repository", "since"]
        );
        let parts = schemars::schema_for!(Part).to_value().to_string();
        let words = ["change", "review", "issue", "discussion", "fork"];
        for word in words {
            let part = serde_json::from_value::<Part>(serde_json::json!(word));
            assert!(part.is_ok(), "{word}");
            assert!(parts.contains(&format!("\"{word}\"")), "{parts}");
        }
        for word in ["star", "stargazer", "watch", "follow", "sponsor", "commit"] {
            let part = serde_json::from_value::<Part>(serde_json::json!(word));
            assert!(part.is_err(), "{word}");
        }
    }

    #[test]
    fn a_count_and_a_release_have_no_place_for_a_person() {
        let counted = ["contributors", "forks", "openIssues", "stars"];
        assert_eq!(members::<RepositoryCounts>(), counted);
        assert_eq!(members::<Release>(), ["at", "title", "url", "version"]);
        assert_eq!(members::<ReleasesOf>(), ["limit", "repository"]);
        let counts = schemars::schema_for!(RepositoryCounts).to_value();
        assert!(!counts.to_string().contains("\"string\""), "{counts}");
    }

    #[test]
    fn a_thread_keeps_the_names_the_old_one_had() {
        let thread: Thread = serde_json::from_value(serde_json::json!({
            "url": "https://github.test/lists/awesome-salons/pull/7",
            "open": false,
            "merged": true,
            "stateReason": null,
            "author": "ada-example",
            "reviews": [{ "login": "maintainer", "state": "APPROVED", "submittedAt": "2026-12-01T10:00:00Z" }],
            "comments": [{ "login": "ci[bot]", "bot": true, "createdAt": "2026-12-01T09:00:00Z", "url": "https://github.test/c/1" }],
        }))
        .expect("a thread");
        assert!(thread.merged);
        let kind = serde_json::to_value(ThreadKind::PullRequest).expect("JSON");
        assert_eq!(kind, "pull-request");
        let facts = serde_json::to_value(RepositoryFacts::default()).expect("JSON");
        let mut names: Vec<&String> = facts.as_object().expect("an object").keys().collect();
        names.sort();
        let old = [
            "archived",
            "createdAt",
            "firstReleaseAt",
            "forks",
            "license",
            "pushedAt",
            "releaseCount",
            "stars",
        ];
        assert_eq!(names, old);
    }
}
