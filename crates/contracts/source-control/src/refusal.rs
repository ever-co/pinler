// SPDX-License-Identifier: Apache-2.0
//! Every failure of a source-control host, worded as the old client worded it, with its old retry flag.
//!
//! A step the old client could retry is [`Failure::Retry`]; one it could not is [`Failure::Permanent`], except a
//! refused token, which is [`Failure::Halt`]: nothing with that account works until a person connects it again.
//!
//! [`Failure::Retry`]: ever_pinler_core::contract::Failure::Retry
//! [`Failure::Permanent`]: ever_pinler_core::contract::Failure::Permanent
//! [`Failure::Halt`]: ever_pinler_core::contract::Failure::Halt

use ever_pinler_core::contract::CallError;

/// What a person reads when a path has an empty segment, `.` or `..`.
pub const INVALID_PATH: &str = "The file path is not valid.";

/// What a person reads when a file to read is larger than [`LARGEST_FILE`].
pub const FILE_TOO_LARGE: &str = "The list file is larger than 5 MB.";

/// The most a host may send in one answer.
pub const LARGEST_ANSWER: u64 = 10_000_000;

/// The largest file a read gives.
pub const LARGEST_FILE: u64 = 5_000_000;

/// How long a read may take, in seconds.
pub const READ_SECONDS: u64 = 15;

/// How long a write may take, in seconds. A write that is redirected is refused, so it never turns into a read.
pub const WRITE_SECONDS: u64 = 20;

/// How long to wait when the host limits requests: an hour, as the old sentence says.
pub const LIMIT_WAIT: u64 = 3_600;

/// A step of a write, in the words of the old sentences: the host "did not let this account ...", or "answered 409
/// while trying to ...".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Fork the repository.
    Fork(String),
    /// Read the repository, or a branch of it.
    Read(String),
    /// Bring a fork up to date with the original.
    UpdateFork(String),
    /// Make a branch.
    CreateBranch(String),
    /// Read a file, by its path.
    ReadFile(String),
    /// Write a file, by its path.
    WriteFile(String),
    /// Remove a file, by its path.
    RemoveFile(String),
    /// Read a pull request of a repository.
    ReadPull(String, u64),
    /// Read the pull requests of a repository.
    ReadPulls(String),
    /// Open a pull request on a repository.
    OpenPull(String),
    /// Give a pull request of a repository a new title.
    RenamePull(String, u64),
    /// Read the issues of a repository.
    ReadIssues(String),
    /// Open an issue on a repository.
    OpenIssue(String),
    /// Read who took part in a repository.
    ReadPeople(String),
}

impl Step {
    /// The step in the old words.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Fork(repository) => format!("fork {repository}"),
            Self::Read(what) | Self::ReadFile(what) => format!("read {what}"),
            Self::UpdateFork(fork) => format!("update the fork {fork}"),
            Self::CreateBranch(branch) => format!("create the branch {branch}"),
            Self::WriteFile(path) => format!("write {path}"),
            Self::RemoveFile(path) => format!("remove {path}"),
            Self::ReadPull(repository, number) => {
                format!("read the pull request {repository}#{number}")
            }
            Self::ReadPulls(repository) => format!("read the pull requests of {repository}"),
            Self::OpenPull(repository) => format!("open a pull request on {repository}"),
            Self::RenamePull(repository, number) => {
                format!("rename the pull request {repository}#{number}")
            }
            Self::ReadIssues(repository) => format!("read the issues of {repository}"),
            Self::OpenIssue(repository) => format!("open an issue on {repository}"),
            Self::ReadPeople(repository) => format!("read who took part in {repository}"),
        }
    }
}

impl crate::BranchIn {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::Read(self.repository.clone())
    }
}

impl crate::EnsureBranch {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::CreateBranch(self.branch.clone())
    }
}

impl crate::FileAt {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::ReadFile(self.path.clone())
    }
}

impl crate::WriteFile {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::WriteFile(self.path.clone())
    }
}

impl crate::DeleteFile {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::RemoveFile(self.path.clone())
    }
}

impl crate::FindPull {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::ReadPulls(self.repository.clone())
    }
}

impl crate::OpenPull {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::OpenPull(self.repository.clone())
    }
}

impl crate::PullIn {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::ReadPull(self.repository.clone(), self.number)
    }
}

impl crate::RenamePull {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::RenamePull(self.repository.clone(), self.number)
    }
}

impl crate::FindIssue {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::ReadIssues(self.repository.clone())
    }
}

impl crate::OpenIssue {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::OpenIssue(self.repository.clone())
    }
}

impl crate::Around {
    /// Its step, for a refusal.
    #[must_use]
    pub fn step(&self) -> Step {
        Step::ReadPeople(self.repository.clone())
    }
}

/// What a write answer lacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Missing {
    /// The address and number of a pull request or an issue.
    Address,
    /// The name of the fork.
    Fork,
    /// The commit at the end of a branch.
    BranchHead,
    /// The version of a file.
    File,
    /// The default branch of a repository.
    DefaultBranch,
}

impl Missing {
    fn words(self) -> &'static str {
        match self {
            Self::Address => "did not return the address",
            Self::Fork => "did not name the fork",
            Self::BranchHead => "did not return the branch head",
            Self::File => "did not return the file",
            Self::DefaultBranch => "did not name the default branch",
        }
    }
}

/// The failures of one host, named as a person knows it, such as `GitHub`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Host<'a>(pub &'a str);

impl Host<'_> {
    /// A read, or the check of a token, could not reach the host.
    #[must_use]
    pub fn unreachable_for_now(self) -> CallError {
        let sentence = format!("{} could not be reached. Try again later.", self.0);
        CallError::retry("unreachable", "the host could not be reached").person(sentence)
    }

    /// The host limits the reads of this server.
    #[must_use]
    pub fn limiting(self) -> CallError {
        let sentence = format!(
            "{} is limiting requests from this server. Try again in an hour.",
            self.0
        );
        let limited = CallError::retry("rate_limited", "the host limits requests");
        limited.person(sentence).wait(LIMIT_WAIT)
    }

    /// A read failed on the host. `what` names what was read, without its query.
    #[must_use]
    pub fn read_failed(self, what: &str) -> CallError {
        let sentence = format!("{} returned an error for {what}.", self.0);
        CallError::retry("read_failed", format!("reading {what} failed")).person(sentence)
    }

    /// The check whether a path is there failed on the host.
    #[must_use]
    pub fn check_failed(self, path: &str) -> CallError {
        let sentence = format!("{} returned an error while checking {path}.", self.0);
        CallError::retry("read_failed", format!("checking {path} failed")).person(sentence)
    }

    /// The host sent more than [`LARGEST_ANSWER`] in one answer.
    #[must_use]
    pub fn too_much(self) -> CallError {
        let sentence = format!("{} sent more than 10 MB in one answer.", self.0);
        CallError::retry("too_large", "the answer passed 10 MB").person(sentence)
    }

    /// The host refused a token a person is connecting.
    #[must_use]
    pub fn token_refused(self) -> CallError {
        let sentence = format!(
            "{} refused this token. Check that it was copied whole and has not expired.",
            self.0
        );
        CallError::halt("token_refused", "the host refused the token").person(sentence)
    }

    /// The check of a token failed on the host.
    #[must_use]
    pub fn token_check_failed(self) -> CallError {
        let sentence = format!("{} returned an error while checking the token.", self.0);
        CallError::retry("check_failed", "checking the token failed").person(sentence)
    }

    /// The host checked the token without naming its account.
    #[must_use]
    pub fn no_account(self) -> CallError {
        let sentence = format!("{} did not name the account of this token.", self.0);
        CallError::retry("incomplete", "the answer named no account").person(sentence)
    }

    /// A write could not reach the host.
    #[must_use]
    pub fn unreachable(self) -> CallError {
        let sentence = format!("{} could not be reached.", self.0);
        CallError::retry("unreachable", "the host could not be reached").person(sentence)
    }

    /// A write answer lacked what the step needs. Nothing was left half done, so it can be tried again.
    #[must_use]
    pub fn incomplete(self, missing: Missing) -> CallError {
        let words = missing.words();
        let sentence = format!("{} {words}.", self.0);
        CallError::retry("incomplete", format!("the answer {words}")).person(sentence)
    }

    /// The host answered a write step with this status. A step that can be retried leaves nothing half done.
    #[must_use]
    pub fn refused(self, status: u16, step: &Step) -> CallError {
        let host = self.0;
        let what = step.words();
        if status == 401 {
            let sentence = format!(
                "{host} refused the connected token. Connect {host} again under Workspace providers."
            );
            return CallError::halt("token_refused", "the host refused the connected token")
                .person(sentence);
        }
        if status == 403 {
            let sentence = format!(
                "{host} did not let this account {what}. The list's organization may block outside apps, or the token lost the public_repo scope."
            );
            let log = format!("the host did not let the account {what}");
            return CallError::permanent("not_allowed", log).person(sentence);
        }
        let sentence = format!("{host} answered {status} while trying to {what}.");
        let log = format!("{status} while trying to {what}");
        let retried = matches!(status, 404 | 409 | 429) || status >= 500;
        if retried {
            return CallError::retry("refused", log).person(sentence);
        }
        CallError::permanent("refused", log).person(sentence)
    }

    /// The host has no way yet to say who took part in a repository.
    #[must_use]
    pub fn cannot_say_who(self) -> CallError {
        let sentence = format!(
            "Pinler cannot read who took part in a repository on {} yet.",
            self.0
        );
        CallError::permanent("not_supported", "the plugin does not read who took part")
            .person(sentence)
    }
}

/// A path the client refuses.
#[must_use]
pub fn invalid_path() -> CallError {
    CallError::permanent("invalid_path", "a path segment is empty, . or ..").person(INVALID_PATH)
}

/// A file larger than [`LARGEST_FILE`].
#[must_use]
pub fn file_too_large() -> CallError {
    CallError::permanent("file_too_large", "the file passed 5 MB").person(FILE_TOO_LARGE)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    const GITHUB: Host<'static> = Host("GitHub");

    fn said(error: &CallError) -> (Failure, &str) {
        (error.kind, error.person.as_deref().unwrap_or_default())
    }

    #[test]
    fn the_reads_say_what_the_old_reader_said() {
        let sentences = [
            (
                GITHUB.unreachable_for_now(),
                Failure::Retry,
                "GitHub could not be reached. Try again later.",
            ),
            (
                GITHUB.limiting(),
                Failure::Retry,
                "GitHub is limiting requests from this server. Try again in an hour.",
            ),
            (
                GITHUB.read_failed("/repos/lists/awesome-salons"),
                Failure::Retry,
                "GitHub returned an error for /repos/lists/awesome-salons.",
            ),
            (
                GITHUB.check_failed("data/salons.json"),
                Failure::Retry,
                "GitHub returned an error while checking data/salons.json.",
            ),
            (
                GITHUB.too_much(),
                Failure::Retry,
                "GitHub sent more than 10 MB in one answer.",
            ),
            (
                invalid_path(),
                Failure::Permanent,
                "The file path is not valid.",
            ),
            (
                file_too_large(),
                Failure::Permanent,
                "The list file is larger than 5 MB.",
            ),
        ];
        for (error, kind, sentence) in &sentences {
            assert_eq!(said(error), (*kind, *sentence));
        }
        assert_eq!(GITHUB.limiting().wait_seconds, Some(3_600));
    }

    #[test]
    fn the_check_of_a_token_separates_a_refused_token_from_an_unreachable_host() {
        let refused = GITHUB.token_refused();
        let sentence =
            "GitHub refused this token. Check that it was copied whole and has not expired.";
        assert_eq!(said(&refused), (Failure::Halt, sentence));
        let unreachable = GITHUB.unreachable_for_now();
        assert_eq!(unreachable.kind, Failure::Retry);
        assert_ne!(refused.code, unreachable.code);
        let failed = "GitHub returned an error while checking the token.";
        assert_eq!(said(&GITHUB.token_check_failed()), (Failure::Retry, failed));
        let unnamed = "GitHub did not name the account of this token.";
        assert_eq!(said(&GITHUB.no_account()), (Failure::Retry, unnamed));
    }

    #[test]
    fn a_refused_write_says_what_the_old_account_said_with_its_retry_flag() {
        let fork = Step::Fork("lists/awesome-salons".to_owned());
        let token =
            "GitHub refused the connected token. Connect GitHub again under Workspace providers.";
        assert_eq!(said(&GITHUB.refused(401, &fork)), (Failure::Halt, token));
        let blocked = "GitHub did not let this account fork lists/awesome-salons. The list's organization may block \
                       outside apps, or the token lost the public_repo scope.";
        assert_eq!(
            said(&GITHUB.refused(403, &fork)),
            (Failure::Permanent, blocked)
        );
        for status in [404, 409, 429, 500, 502] {
            let sentence =
                format!("GitHub answered {status} while trying to fork lists/awesome-salons.");
            assert_eq!(
                said(&GITHUB.refused(status, &fork)),
                (Failure::Retry, sentence.as_str())
            );
        }
        for status in [400, 410, 422] {
            assert_eq!(
                GITHUB.refused(status, &fork).kind,
                Failure::Permanent,
                "{status}"
            );
        }
        assert_eq!(
            said(&GITHUB.unreachable()),
            (Failure::Retry, "GitHub could not be reached.")
        );
    }

    #[test]
    fn every_step_and_every_missing_part_keeps_its_old_words() {
        let steps = [
            (Step::Fork("lists/a".into()), "fork lists/a"),
            (Step::Read("ada/a".into()), "read ada/a"),
            (Step::UpdateFork("ada/a".into()), "update the fork ada/a"),
            (
                Step::CreateBranch("pinler/add-1".into()),
                "create the branch pinler/add-1",
            ),
            (Step::ReadFile("README.md".into()), "read README.md"),
            (Step::WriteFile("README.md".into()), "write README.md"),
            (Step::RemoveFile("README.md".into()), "remove README.md"),
            (
                Step::ReadPull("lists/a".into(), 7),
                "read the pull request lists/a#7",
            ),
            (
                Step::ReadPulls("lists/a".into()),
                "read the pull requests of lists/a",
            ),
            (
                Step::OpenPull("lists/a".into()),
                "open a pull request on lists/a",
            ),
            (
                Step::RenamePull("lists/a".into(), 7),
                "rename the pull request lists/a#7",
            ),
            (
                Step::ReadIssues("lists/a".into()),
                "read the issues of lists/a",
            ),
            (
                Step::OpenIssue("lists/a".into()),
                "open an issue on lists/a",
            ),
        ];
        for (step, words) in steps {
            assert_eq!(step.words(), words);
        }
        let missing = [
            (Missing::Address, "GitHub did not return the address."),
            (Missing::Fork, "GitHub did not name the fork."),
            (
                Missing::BranchHead,
                "GitHub did not return the branch head.",
            ),
            (Missing::File, "GitHub did not return the file."),
            (
                Missing::DefaultBranch,
                "GitHub did not name the default branch.",
            ),
        ];
        for (part, sentence) in missing {
            assert_eq!(said(&GITHUB.incomplete(part)), (Failure::Retry, sentence));
        }
    }
}
