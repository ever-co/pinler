// SPDX-License-Identifier: Apache-2.0
//! GitHub as the source-control host, stored as `github`.
//!
//! It reads lists for every workspace, with the operator's optional read token, which only raises GitHub's limit on
//! reads and never acts for a person. A workspace that connects its own token gets the fourteen steps of its account:
//! it forks a list, writes the entry to a branch of the fork and opens the pull request or the issue, each as that
//! person's own action. The token stays optional in the manifest, so a workspace that never connected still reads.
//! `PINLER_GITHUB_API_URL` points it at GitHub Enterprise or at a stand-in.

mod account;
mod reading;
mod wire;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_source_control_api::{
    Around, AroundPage, BranchIn, DeleteFile, EnsureBranch, FileAt, FindIssue, FindPull, Head,
    Identity, MentionsOf, OpenIssue, OpenPull, PathIn, Permissions, PullIn, PullRequestMention,
    PullState, Release, ReleasesOf, RenamePull, Repository, RepositoryCounts, RepositoryFacts,
    SourceControl, StoredFile, TargetFile, Thread, ThreadIn, ThreadRef, WriteFile,
};

use crate::wire::{GITHUB, Wire};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.source.github");
/// The id its workspace settings and its connected account are stored under, as before.
pub const STORED_ID: &str = "github";
/// The classic token a person connects.
pub const TOKEN_FIELD: &str = "token";
/// The account of that token, as GitHub named it when it was connected.
pub const LOGIN_FIELD: &str = "login";
/// The address of the API, for GitHub Enterprise or a stand-in.
pub const API_URL: &str = "PINLER_GITHUB_API_URL";
/// The operator's token for reads, which only raises GitHub's limit.
pub const READ_TOKEN: &str = "PINLER_GITHUB_READ_TOKEN";
/// The API of GitHub itself.
pub const DEFAULT_ORIGIN: &str = "https://api.github.com";
const DEFAULT_HOST: &str = "api.github.com";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitHub;

#[async_trait]
impl Plugin for GitHub {
    fn manifest(&self) -> Manifest {
        let hosts = vec![
            HostRule::Named(DEFAULT_HOST.to_owned()),
            HostRule::InSetting(API_URL.to_owned()),
        ];
        Manifest::plugin(
            PLUGIN_ID,
            "GitHub",
            "Reads lists on GitHub, and opens the pull requests and issues a workspace approves with its own account.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .provides::<dyn SourceControl>()
        .credentials(credentials())
        .env(EnvVar::optional(
            API_URL,
            "The address of the GitHub API, for GitHub Enterprise; https://api.github.com when empty.",
        ))
        .env(
            EnvVar::optional(
                READ_TOKEN,
                "A token of the operator that only raises GitHub's limit on reads. It never acts for a person.",
            )
            .secret(),
        )
        .capability(Capability::Http(hosts))
        .capability(Capability::Secrets(vec![
            TOKEN_FIELD.to_owned(),
            READ_TOKEN.to_owned(),
        ]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SourceControl>(|host| Ok(Arc::new(GitHubSource(Wire::new(host)?))));
    }

    /// Set up when the address of the API, if the operator gave one, is an http or https address.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::origin(host.env().get(API_URL)).map(drop)
    }

    /// Asks GitHub whose the saved token is.
    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        match Wire::new(host)?.identify().await {
            Ok(identity) => {
                let note = format!("The token acts as {} on GitHub.", identity.login);
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == "token_refused" => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }
}

/// The token and the account it names. Both stay optional, so a workspace that never connected still reads.
fn credentials() -> CredentialsSchema {
    CredentialsSchema::new(vec![
        CredentialField::secret(TOKEN_FIELD, "Classic token with the public_repo scope").optional(),
        CredentialField::plain(LOGIN_FIELD, "Account").optional(),
    ])
}

/// The host for one use: a workspace, with its token or without.
struct GitHubSource(Wire);

#[async_trait]
impl SourceControl for GitHubSource {
    async fn facts(&self, _: &Call, input: Repository) -> Answer<Option<RepositoryFacts>> {
        self.0.facts(&input.repository).await
    }

    async fn file(&self, _: &Call, input: PathIn) -> Answer<Option<TargetFile>> {
        self.0.file(&input.repository, &input.path).await
    }

    async fn head(&self, _: &Call, input: Repository) -> Answer<Option<Head>> {
        self.0.head(&input.repository).await
    }

    async fn exists(&self, _: &Call, input: PathIn) -> Answer<bool> {
        self.0.exists(&input.repository, &input.path).await
    }

    async fn thread(&self, _: &Call, input: ThreadIn) -> Answer<Option<Thread>> {
        self.0
            .thread(&input.repository, input.kind, input.number)
            .await
    }

    async fn mentions(
        &self,
        _: &Call,
        input: MentionsOf,
    ) -> Answer<Option<Vec<PullRequestMention>>> {
        Ok(self.0.mentions(&input.repository, &input.term).await)
    }

    async fn counts(&self, _: &Call, input: Repository) -> Answer<Option<RepositoryCounts>> {
        self.0.counts(&input.repository).await
    }

    async fn releases(&self, _: &Call, input: ReleasesOf) -> Answer<Option<Vec<Release>>> {
        self.0.releases(&input.repository, input.limit).await
    }

    async fn identify(&self, _: &Call, _: Nothing) -> Answer<Identity> {
        self.0.identify().await
    }

    async fn repository(&self, _: &Call, input: Repository) -> Answer<Option<Permissions>> {
        self.0.permissions(&input.repository).await
    }

    async fn fork(&self, _: &Call, input: Repository) -> Answer<Repository> {
        self.0.fork(&input.repository).await
    }

    async fn branch_head(&self, _: &Call, input: BranchIn) -> Answer<Head> {
        self.0.branch_head(input).await
    }

    async fn ensure_branch(&self, _: &Call, input: EnsureBranch) -> Answer<Nothing> {
        self.0.ensure_branch(input).await
    }

    async fn read_file(&self, _: &Call, input: FileAt) -> Answer<Option<StoredFile>> {
        self.0.read_file(input).await
    }

    async fn write_file(&self, _: &Call, input: WriteFile) -> Answer<Nothing> {
        self.0.write_file(input).await
    }

    async fn delete_file(&self, _: &Call, input: DeleteFile) -> Answer<Nothing> {
        self.0.delete_file(input).await
    }

    async fn find_pull(&self, _: &Call, input: FindPull) -> Answer<Option<ThreadRef>> {
        self.0.find_pull(input).await
    }

    async fn open_pull(&self, _: &Call, input: OpenPull) -> Answer<ThreadRef> {
        self.0.open_pull(input).await
    }

    async fn pull_state(&self, _: &Call, input: PullIn) -> Answer<PullState> {
        self.0.pull_state(input).await
    }

    async fn rename_pull(&self, _: &Call, input: RenamePull) -> Answer<Nothing> {
        self.0.rename_pull(input).await
    }

    async fn find_issue(&self, _: &Call, input: FindIssue) -> Answer<Option<ThreadRef>> {
        self.0.find_issue(input).await
    }

    async fn open_issue(&self, _: &Call, input: OpenIssue) -> Answer<ThreadRef> {
        self.0.open_issue(input).await
    }

    /// Not read yet, and it says so: no module asks for it before the reading is there.
    async fn people_around(&self, _: &Call, _: Around) -> Answer<AroundPage> {
        Err(GITHUB.cannot_say_who())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says_under_the_stored_id() {
        assert_eq!(registration_problems(&GitHub), Vec::<String>::new());
        let manifest = GitHub.manifest();
        assert_eq!(manifest.saved_id(), STORED_ID);
        assert!(!manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }

    #[test]
    fn a_workspace_that_never_connected_still_reads() {
        let manifest = GitHub.manifest();
        let none = std::collections::BTreeSet::new();
        assert!(manifest.credentials.is_complete(&none));
    }
}
