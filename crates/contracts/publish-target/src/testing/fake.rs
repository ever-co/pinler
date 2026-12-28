// SPDX-License-Identifier: Apache-2.0
//! A site in memory. A test writes and deletes posts on it as a person would, and says how the next request ends.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};

use super::conformance::SignedIn;
use super::{NO_ROUTE, Posts, SAID, Situation, StoredPost};
use crate::{
    About, Account, Change, Cms, NewPost, Post, PostId, PostStatus, PublishTarget, SITE_FIELD,
    SavedPost, SignIn, Slug, Standing, Step, TakeBack, TakenBack, Updated, VideoForm,
};

/// A site without a network. A copy is the same site.
#[derive(Debug, Clone)]
pub struct FakeSite {
    held: Arc<Mutex<Held>>,
    signed_in: SignedIn,
}

#[derive(Debug)]
struct Held {
    about: About,
    account: Account,
    posts: Posts,
    next: Option<Situation>,
    next_change: Option<Situation>,
    asked: Vec<String>,
}

impl Default for FakeSite {
    fn default() -> Self {
        let about = About {
            name: Self::NAME.to_owned(),
            videos: VideoForm::Address,
            sign_in: "Enter the key of the test site.".to_owned(),
        };
        let account = Account {
            name: "Editor".to_owned(),
            can_publish: true,
        };
        let held = Held {
            about,
            account,
            posts: Posts::default(),
            next: None,
            next_change: None,
            asked: Vec::new(),
        };
        Self {
            held: Arc::new(Mutex::new(held)),
            signed_in: SignedIn::Works,
        }
    }
}

impl FakeSite {
    /// What a person knows it as.
    pub const NAME: &str = "Test site";
    /// Where it stands.
    pub const ORIGIN: &str = "https://blog.example.com";
    /// The key it was connected with. No failure ever holds it.
    pub const KEY: &str = "made-up-key-of-the-test-site";
    const CMS: Cms<'static> = Cms(Self::NAME);

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same site, reached with another account.
    #[must_use]
    pub fn signed_in(&self, signed_in: SignedIn) -> Self {
        Self {
            held: Arc::clone(&self.held),
            signed_in,
        }
    }

    /// The form of videos it takes from now on.
    pub fn takes_videos_as(&self, videos: VideoForm) {
        self.held().about.videos = videos;
    }

    /// What the site says of the account from now on.
    pub fn describe(&self, account: Account) {
        self.held().account = account;
    }

    /// Somebody else writes this post on the site, and it is live.
    #[must_use]
    pub fn write(&self, post: Post) -> SavedPost {
        saved(&self.held().posts.add(post, PostStatus::Publish))
    }

    /// Somebody edits a post on the site by hand, or puts it live. That moves the time of its last edit.
    pub fn edit(&self, id: &str, change: impl FnOnce(&mut StoredPost)) {
        self.held().posts.edit(id, change);
    }

    /// Somebody deletes a post on the site.
    pub fn delete(&self, id: &str) {
        self.held().posts.delete(id);
    }

    /// The posts of the site, live or not, the oldest first.
    #[must_use]
    pub fn posts(&self) -> Vec<StoredPost> {
        self.held().posts.all().to_vec()
    }

    /// How the next request ends.
    pub fn next(&self, situation: Situation) {
        self.held().next = Some(situation);
    }

    /// How the next request ends that makes, writes or takes back a post. Looks before it are answered as usual.
    pub fn next_change(&self, situation: Situation) {
        self.held().next_change = Some(situation);
    }

    /// What it was asked, in order: the operation and its slug or id.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.held().asked.clone()
    }

    /// The manifest of a plugin that a test puts this site behind.
    #[must_use]
    pub fn manifest(id: PluginId) -> Manifest {
        let hosts = vec![HostRule::InSetting(SITE_FIELD.to_owned())];
        let about = "Keeps the posts of a test in memory.";
        Manifest::plugin(id, Self::NAME, about, Version::new(0, 1, 0))
            .provides::<dyn PublishTarget>()
            .credentials(CredentialsSchema::new(vec![
                CredentialField::plain(SITE_FIELD, "Site address"),
                CredentialField::secret("key", "Key"),
            ]))
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec!["key".to_owned()]))
            .fake()
    }

    fn incomplete(&self) -> CallError {
        Self::CMS.sign_in_incomplete(&self.held().about.sign_in)
    }

    /// Whether a request reaches the site, and the situation that changes its answer.
    fn arrive(&self, call: &Call, step: &Step, asked: String) -> Answer<Option<Situation>> {
        if matches!(self.signed_in, SignedIn::Incomplete | SignedIn::Nobody) {
            return Err(self.incomplete());
        }
        if call.deadline <= ever_pinler_test_utils::TEST_NOW {
            return Err(Self::CMS.too_late(Self::ORIGIN));
        }
        let mut held = self.held();
        held.asked.push(asked);
        if self.signed_in == SignedIn::Refused {
            return Err(Self::CMS.refused(401, step, None));
        }
        let is_change = matches!(step, Step::Create | Step::Update | Step::Draft);
        let mut situation = held.next.take();
        if is_change {
            situation = held.next_change.take().or(situation);
        }
        if situation == Some(Situation::StaysLive) {
            held.posts.put_the_next_live();
        }
        match situation {
            Some(Situation::Unreachable) => Err(Self::CMS.not_reached(Self::ORIGIN, "made up")),
            Some(Situation::NotPublic) => Err(Self::CMS.not_public("made up")),
            Some(Situation::Status(status)) => Err(Self::CMS.refused(status, step, Some(SAID))),
            Some(Situation::Page(200)) => Err(Self::CMS.no_post(step)),
            Some(Situation::Gateway) => Err(Self::CMS.refused(404, step, Some(NO_ROUTE))),
            Some(Situation::Repeats(status) | Situation::Page(status)) => {
                Err(Self::CMS.refused(status, step, None))
            }
            other => Ok(other),
        }
    }

    fn answered<T>(situation: Option<Situation>, step: &Step, done: T) -> Answer<T> {
        match situation {
            Some(Situation::NoPost) => Err(Self::CMS.no_post(step)),
            Some(Situation::LoseAnswer) => {
                Err(Self::CMS.answer_lost(Self::ORIGIN, step, "made up"))
            }
            _ => Ok(done),
        }
    }
}

fn saved(stored: &StoredPost) -> SavedPost {
    let slug = &stored.post.slug;
    SavedPost {
        id: stored.id.clone(),
        url: Some(format!("{}/{slug}/", FakeSite::ORIGIN)),
        slug: slug.clone(),
        edited_at: Some(stored.edited_at),
        status: stored.status,
    }
}

impl Held {
    /// The rule of the contract: nothing is written unless the post still is as the caller knows it.
    fn update(&mut self, change: Change) -> Updated {
        let Some(found) = self.posts.with_id(&change.id).map(saved) else {
            return Updated::Gone;
        };
        match change.known.compared_with(&found) {
            Standing::Another => return Updated::AnotherPost(found),
            Standing::Edited => return Updated::ChangedThere(found),
            Standing::AsKnown => {}
        }
        let written = self.posts.edit(&change.id, |stored| {
            let cover = change.post.cover.clone().or(stored.post.cover.take());
            stored.post = Post {
                cover,
                ..change.post
            };
            stored.status = change.status.unwrap_or(stored.status);
        });
        written.map_or(Updated::Gone, |stored| Updated::Saved(saved(&stored)))
    }

    fn draft(&mut self, asked: &TakeBack) -> TakenBack {
        let Some(found) = self.posts.with_id(&asked.id).map(saved) else {
            return TakenBack::Gone;
        };
        if asked.known.compared_with(&found) == Standing::Another {
            return TakenBack::AnotherPost(found);
        }
        let to_draft = |stored: &mut StoredPost| stored.status = PostStatus::Draft;
        let taken = self.posts.edit(&asked.id, to_draft);
        taken.map_or(TakenBack::Gone, |stored| {
            TakenBack::answered(saved(&stored))
        })
    }
}

#[async_trait]
impl PublishTarget for FakeSite {
    async fn about(&self, _: &Call, _: Nothing) -> Answer<About> {
        Ok(self.held().about.clone())
    }

    async fn sign_in(&self, _: &Call, _: Nothing) -> Answer<SignIn> {
        match self.signed_in {
            SignedIn::Works | SignedIn::Refused => Ok(SignIn::default()),
            SignedIn::Incomplete | SignedIn::Nobody => Err(self.incomplete()),
        }
    }

    async fn check(&self, call: &Call, _: Nothing) -> Answer<Account> {
        self.arrive(call, &Step::ReadAccount, "check".to_owned())?;
        Ok(self.held().account.clone())
    }

    async fn find_by_slug(&self, call: &Call, asked: Slug) -> Answer<Option<SavedPost>> {
        let step = Step::FindSlug(asked.slug.clone());
        let situation = self.arrive(call, &step, format!("find-by-slug {}", asked.slug))?;
        let found = self.held().posts.at(&asked.slug).map(saved);
        Self::answered(situation, &step, found)
    }

    async fn find_by_id(&self, call: &Call, asked: PostId) -> Answer<Option<SavedPost>> {
        let step = Step::ReadPost;
        let situation = self.arrive(call, &step, format!("find-by-id {}", asked.id))?;
        let found = self.held().posts.with_id(&asked.id).map(saved);
        Self::answered(situation, &step, found)
    }

    async fn create(&self, call: &Call, new: NewPost) -> Answer<SavedPost> {
        let step = Step::Create;
        let situation = self.arrive(call, &step, format!("create {}", new.post.slug))?;
        let made = saved(&self.held().posts.add(new.post, new.status));
        Self::answered(situation, &step, made)
    }

    async fn update(&self, call: &Call, change: Change) -> Answer<Updated> {
        let step = Step::Update;
        let situation = self.arrive(call, &step, format!("update {}", change.id))?;
        let written = self.held().update(change);
        Self::answered(situation, &step, written)
    }

    async fn draft(&self, call: &Call, asked: TakeBack) -> Answer<TakenBack> {
        let step = Step::Draft;
        let situation = self.arrive(call, &step, format!("draft {}", asked.id))?;
        let taken = self.held().draft(&asked);
        Self::answered(situation, &step, taken)
    }
}
