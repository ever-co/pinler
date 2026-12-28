// SPDX-License-Identifier: Apache-2.0
//! The site in memory passes the suite of its contract, and the suite finds each planted mistake.
#![expect(
    clippy::expect_used,
    reason = "a test stops when the suite finds nothing"
)]

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Contract, Failure, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_publish_target_api::failure::{codes, may_have_been_made};
use ever_pinler_publish_target_api::testing::conformance::{self, Bench, SignedIn};
use ever_pinler_publish_target_api::testing::{FakeSite, Situation, StoredPost, a_post};
use ever_pinler_publish_target_api::{
    About, Account, Change, Kept, Known, NewPost, Place, Post, PostId, PostStatus, PublishClient,
    PublishTarget, SavedPost, SignIn, Slug, TakeBack, TakenBack, Updated,
};
use ever_pinler_test_utils::{call_in, two_workspaces};

/// What a plugin could do wrong.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mistake {
    None,
    RepeatsACreate,
    LostAnswerIsARefusal,
    GoneIsAFailure,
    ForgetsThePicture,
    SaysTheKey,
    AsksWithoutASignIn,
    CannotFindWhatItMade,
    CallsItAnythingElse,
    ReadsAPageAsFree,
    BelievesAnyDone,
    CallsALivePostTakenBack,
    BelievesAnyNotFound,
    SaysABusySiteMadeNothing,
    WritesOverAnEdit,
    WritesOverAnotherPost,
    TakesAnotherPostBack,
    LeavesAnEditedPostLive,
    SetsAStatusNobodyAskedFor,
    CannotFindAnId,
    SaysNoTime,
    CallsEveryPostLive,
}

/// The site in memory, behind a plugin with one mistake.
struct FakeBench {
    site: FakeSite,
    mistake: Mistake,
}

struct Wrong {
    site: FakeSite,
    mistake: Mistake,
}

fn bench(mistake: Mistake) -> FakeBench {
    FakeBench {
        site: FakeSite::default(),
        mistake,
    }
}

impl Bench for FakeBench {
    fn target(&self, signed_in: SignedIn) -> Arc<dyn PublishTarget> {
        let site = match self.mistake {
            Mistake::AsksWithoutASignIn => self.site.signed_in(SignedIn::Works),
            _ => self.site.signed_in(signed_in),
        };
        Arc::new(Wrong {
            site,
            mistake: self.mistake,
        })
    }

    fn manifest(&self) -> Manifest {
        FakeSite::manifest(PluginId::from_static("test.site"))
    }

    fn origin(&self) -> String {
        FakeSite::ORIGIN.to_owned()
    }

    fn secrets(&self) -> Vec<String> {
        vec![FakeSite::KEY.to_owned()]
    }

    fn next(&self, situation: Situation) {
        self.site.next(situation);
    }

    fn next_change(&self, situation: Situation) {
        self.site.next_change(situation);
    }

    fn posts(&self) -> Vec<StoredPost> {
        self.site.posts()
    }

    fn write(&self, post: Post) -> String {
        self.site.write(post).id
    }

    fn edit(&self, id: &str, change: &dyn Fn(&mut StoredPost)) {
        self.site.edit(id, change);
    }

    fn delete(&self, id: &str) {
        self.site.delete(id);
    }

    fn arrived(&self) -> usize {
        self.site.asked().len()
    }
}

impl Wrong {
    fn has(&self, mistake: Mistake) -> bool {
        self.mistake == mistake
    }

    /// What a plugin that believes any 404 calls a post that is gone.
    fn believes_it_is_gone(&self, error: &CallError) -> bool {
        self.has(Mistake::BelievesAnyNotFound) && error.log.contains("answered 404")
    }

    /// The post as the site holds it now, whatever the caller knows of it.
    fn known_now(&self, id: &str) -> Option<Known> {
        let posts = self.site.posts();
        let stored = posts.into_iter().find(|one| one.id == id)?;
        Some(Known {
            slug: stored.post.slug,
            edited_at: Some(stored.edited_at),
        })
    }

    fn described(&self, mut post: SavedPost) -> SavedPost {
        if self.has(Mistake::SaysNoTime) {
            post.edited_at = None;
        }
        if self.has(Mistake::CallsEveryPostLive) {
            post.status = PostStatus::Publish;
        }
        post
    }

    fn worded(&self, mut error: CallError) -> CallError {
        if self.has(Mistake::SaysTheKey) {
            error.log = format!("signed in with {}", FakeSite::KEY);
        }
        if self.has(Mistake::CallsItAnythingElse) {
            error.person = Some("The site did not work.".to_owned());
        }
        error
    }
}

#[async_trait]
impl PublishTarget for Wrong {
    async fn about(&self, call: &Call, input: Nothing) -> Answer<About> {
        self.site.about(call, input).await
    }

    async fn sign_in(&self, call: &Call, input: Nothing) -> Answer<SignIn> {
        self.site.sign_in(call, input).await
    }

    async fn check(&self, call: &Call, input: Nothing) -> Answer<Account> {
        let account = self.site.check(call, input).await;
        account.map_err(|error| self.worded(error))
    }

    async fn find_by_slug(&self, call: &Call, asked: Slug) -> Answer<Option<SavedPost>> {
        let found = self.site.find_by_slug(call, asked).await;
        let is_page = matches!(&found, Err(error) if error.code == codes::NO_POST);
        if is_page && self.has(Mistake::ReadsAPageAsFree) {
            return Ok(None);
        }
        Ok(found?.filter(|_| !self.has(Mistake::CannotFindWhatItMade)))
    }

    async fn find_by_id(&self, call: &Call, asked: PostId) -> Answer<Option<SavedPost>> {
        let found = self.site.find_by_id(call, asked).await?;
        Ok(found.filter(|_| !self.has(Mistake::CannotFindAnId)))
    }

    async fn create(&self, call: &Call, new: NewPost) -> Answer<SavedPost> {
        let error = match self.site.create(call, new.clone()).await {
            Ok(made) => return Ok(self.described(made)),
            Err(error) => error,
        };
        let is_lost = [CallError::ANSWER_LOST, codes::OUTCOME_UNKNOWN].contains(&&*error.code);
        if is_lost && self.has(Mistake::RepeatsACreate) {
            return self.site.create(call, new).await;
        }
        if is_lost && self.has(Mistake::LostAnswerIsARefusal) {
            return Err(CallError {
                kind: Failure::Permanent,
                code: codes::REFUSED.into(),
                ..error
            });
        }
        let is_busy = error.log.contains("answered 503");
        if is_busy && self.has(Mistake::SaysABusySiteMadeNothing) {
            return Err(CallError {
                kind: Failure::Retry,
                code: codes::REFUSED_FOR_NOW.into(),
                ..error
            });
        }
        Err(self.worded(error))
    }

    async fn update(&self, call: &Call, mut change: Change) -> Answer<Updated> {
        let id = change.id.clone();
        let is_bare = change.post.cover.is_none();
        if let Some(now) = self.known_now(&id) {
            let is_ours = now.slug == change.known.slug;
            if is_ours && self.has(Mistake::WritesOverAnEdit)
                || !is_ours && self.has(Mistake::WritesOverAnotherPost)
            {
                change.known = now;
            }
        }
        if self.has(Mistake::SetsAStatusNobodyAskedFor) {
            change.status = change.status.or(Some(PostStatus::Publish));
        }
        let written = match self.site.update(call, change).await {
            Err(error) if self.believes_it_is_gone(&error) => return Ok(Updated::Gone),
            written => written?,
        };
        if written == Updated::Gone && self.has(Mistake::GoneIsAFailure) {
            return Err(CallError::permanent(codes::REFUSED, "it is gone"));
        }
        if let Updated::Saved(saved) = &written
            && is_bare
            && self.has(Mistake::ForgetsThePicture)
        {
            self.site.edit(&id, |stored| stored.post.cover = None);
            let edited_at = self.known_now(&id).and_then(|now| now.edited_at);
            let saved = saved.clone();
            return Ok(Updated::Saved(SavedPost { edited_at, ..saved }));
        }
        Ok(written)
    }

    async fn draft(&self, call: &Call, mut asked: TakeBack) -> Answer<TakenBack> {
        if let Some(now) = self.known_now(&asked.id) {
            if self.has(Mistake::LeavesAnEditedPostLive) && now != asked.known {
                asked.known.slug.clear();
            } else if self.has(Mistake::TakesAnotherPostBack) {
                asked.known = now;
            }
        }
        let known = asked.known.clone();
        let taken = self.site.draft(call, asked).await;
        let is_bare = matches!(&taken, Err(error) if error.code == codes::NO_POST);
        if is_bare && self.has(Mistake::BelievesAnyDone) {
            return Ok(TakenBack::Done(SavedPost {
                id: "1".to_owned(),
                url: None,
                slug: known.slug,
                edited_at: known.edited_at,
                status: PostStatus::Draft,
            }));
        }
        match taken {
            Ok(TakenBack::StillLive(post)) if self.has(Mistake::CallsALivePostTakenBack) => {
                Ok(TakenBack::Done(post))
            }
            taken => taken,
        }
    }
}

#[tokio::test]
async fn the_site_in_memory_keeps_the_rules_of_a_target() {
    conformance::target(&bench(Mistake::None)).await;
}

/// Runs the suite on a mistake and gives the promise that stopped it.
async fn found(mistake: Mistake) -> String {
    let run = tokio::spawn(async move { conformance::target(&bench(mistake)).await });
    let stopped = run.await.expect_err("the suite did not find the mistake");
    let panic = stopped.into_panic();
    let text = panic.downcast_ref::<String>().cloned();
    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()));
    text.expect("a message")
}

#[tokio::test]
async fn a_repeated_create_is_found() {
    let message = found(Mistake::RepeatsACreate).await;
    assert!(message.contains("the answer was lost"), "{message}");
}

#[tokio::test]
async fn a_lost_answer_called_a_refusal_is_found() {
    let message = found(Mistake::LostAnswerIsARefusal).await;
    assert!(message.contains(codes::OUTCOME_UNKNOWN), "{message}");
}

#[tokio::test]
async fn a_post_that_is_gone_and_called_a_failure_is_found() {
    let message = found(Mistake::GoneIsAFailure).await;
    assert!(message.contains("it is gone"), "{message}");
}

#[tokio::test]
async fn a_lost_picture_is_found() {
    let message = found(Mistake::ForgetsThePicture).await;
    assert!(message.contains("An empty salon chair"), "{message}");
}

#[tokio::test]
async fn a_key_in_a_failure_is_found() {
    let message = found(Mistake::SaysTheKey).await;
    assert!(message.contains("a failure holds the sign-in"), "{message}");
}

#[tokio::test]
async fn a_request_without_a_sign_in_is_found() {
    let message = found(Mistake::AsksWithoutASignIn).await;
    assert!(message.contains("no sign-in"), "{message}");
}

#[tokio::test]
async fn a_lookup_that_misses_a_post_is_found() {
    let message = found(Mistake::CannotFindWhatItMade).await;
    assert!(message.contains("found as it was made"), "{message}");
}

#[tokio::test]
async fn a_sentence_of_its_own_is_found() {
    let message = found(Mistake::CallsItAnythingElse).await;
    assert!(message.contains("The site did not work."), "{message}");
}

#[tokio::test]
async fn a_page_read_as_a_free_slug_is_found() {
    let message = found(Mistake::ReadsAPageAsFree).await;
    let promise = "nobody said that the slug is free";
    assert!(message.contains(promise), "{message}");
}

#[tokio::test]
async fn a_take_down_nobody_confirmed_is_found() {
    let message = found(Mistake::BelievesAnyDone).await;
    let promise = "nobody said that the post is taken back";
    assert!(message.contains(promise), "{message}");
}

#[tokio::test]
async fn a_live_post_that_is_called_taken_back_is_found() {
    let message = found(Mistake::CallsALivePostTakenBack).await;
    let promise = "a post that is still live is not taken back";
    assert!(message.contains(promise), "{message}");
}

#[tokio::test]
async fn a_post_called_gone_by_a_server_in_front_is_found() {
    let message = found(Mistake::BelievesAnyNotFound).await;
    let promise = "nobody said that the post is written or gone";
    assert!(message.contains(promise), "{message}");
}

/// The caller would put its note back, and the next attempt would make a second post.
#[tokio::test]
async fn a_busy_site_that_made_nothing_for_sure_is_found() {
    let message = found(Mistake::SaysABusySiteMadeNothing).await;
    assert!(message.contains(codes::OUTCOME_UNKNOWN), "{message}");
}

/// What somebody did at the site by hand is theirs, and the answers say enough to see it.
#[tokio::test]
async fn a_plugin_that_overlooks_an_edit_by_hand_is_found() {
    for (mistake, promise) in [
        (
            Mistake::WritesOverAnEdit,
            "nobody writes over an edit by hand",
        ),
        (
            Mistake::WritesOverAnotherPost,
            "nobody writes over another post",
        ),
        (
            Mistake::TakesAnotherPostBack,
            "nobody takes another post back",
        ),
        (
            Mistake::LeavesAnEditedPostLive,
            "an edited post is taken back too",
        ),
        (
            Mistake::SetsAStatusNobodyAskedFor,
            "the status is as it was",
        ),
        (Mistake::CannotFindAnId, "found by its id as it was made"),
        (Mistake::SaysNoTime, "described as the site holds it"),
        (
            Mistake::CallsEveryPostLive,
            "described as the site holds it",
        ),
    ] {
        let message = found(mistake).await;
        assert!(message.contains(promise), "{message}");
    }
}

fn live(slug: &str) -> NewPost {
    let status = PostStatus::Publish;
    let post = a_post(slug);
    NewPost { post, status }
}

fn change(id: String, known: Known, slug: &str) -> Change {
    let post = a_post(slug);
    let status = None;
    Change {
        id,
        known,
        post,
        status,
    }
}

/// A module meets the rule through the client: after a lost answer it looks, finds its post and writes it again.
#[tokio::test]
async fn a_module_that_looks_first_takes_its_post_up_again() {
    let site = FakeSite::default();
    let held =
        ever_pinler_core::contract::AnyContract::new::<dyn PublishTarget>(Arc::new(site.clone()));
    let client = PublishClient::new(held.get::<dyn PublishTarget>().expect("the site"));
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let place = client.look(&call, "no-shows", &Kept::Nothing).await;
    let Ok(Place::Free(looked)) = place else {
        panic!("a free slug: {place:?}");
    };
    site.next(Situation::LoseAnswer);
    let lost = client.create(&call, looked, live("no-shows")).await;
    let lost = lost.expect_err("lost");
    assert_eq!(lost.code, codes::OUTCOME_UNKNOWN);

    // The note says that a post was being made, and nothing was kept of it.
    let place = client.look(&call, "no-shows", &Kept::Creating).await;
    let Ok(Place::Ours {
        id, known, at_slug, ..
    }) = place
    else {
        panic!("its own post: {place:?}");
    };
    assert_eq!(at_slug.map(|found| found.id), Some(id.clone()));
    let written = client.update(&call, change(id, known, "no-shows")).await;
    assert!(matches!(written, Ok(Updated::Saved(_))), "{written:?}");
    assert_eq!(site.posts().len(), 1);
    let asked = site.asked();
    assert_eq!(
        asked,
        [
            "find-by-slug no-shows",
            "create no-shows",
            "find-by-slug no-shows",
            "update 1"
        ]
    );
}

/// The first attempt ends without an answer and the second one is refused. Then nothing of Pinler is on the site, and a
/// post that a person writes there by hand is that person's.
#[tokio::test]
async fn a_refusal_after_an_unknown_outcome_ends_the_note() {
    let site = FakeSite::default();
    let client = PublishClient::new(Arc::new(site.clone()));
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let mut kept = Kept::Nothing;
    for (status, note) in [(504, Kept::Creating), (403, Kept::Nothing)] {
        let place = client.look(&call, "no-shows", &kept).await;
        let Ok(Place::Free(looked)) = place else {
            panic!("a free slug: {place:?}");
        };
        site.next(Situation::Status(status));
        let refused = client.create(&call, looked, live("no-shows")).await;
        let refused = refused.expect_err("refused");
        kept = if may_have_been_made(&refused) {
            Kept::Creating
        } else {
            kept.before_creating()
        };
        assert_eq!(kept, note, "after {status}");
    }
    let by_hand = site.write(a_post("no-shows"));
    let place = client.look(&call, "no-shows", &kept).await;
    let Ok(Place::Taken(found)) = place else {
        panic!("the post of a person: {place:?}");
    };
    assert_eq!(found.id, by_hand.id);

    let known = Known::of(&by_hand);
    let made = Kept::Post {
        id: found.id,
        known,
    };
    assert_eq!(made.clone().before_creating(), made, "a post that was made");
}

/// The post of an article can have another slug on the site, or be deleted there by hand. Then a person decides. One who
/// publishes right now sends it out after the same look, and one who says yes later starts without the old post.
#[tokio::test]
async fn a_post_deleted_on_the_site_goes_out_again_when_a_person_says_so() {
    let site = FakeSite::default();
    let client = PublishClient::new(Arc::new(site.clone()));
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let older = site.write(a_post("an-older-slug"));
    let kept = Kept::Post {
        id: older.id.clone(),
        known: Known::of(&older),
    };
    let place = client.look(&call, "no-shows", &kept).await;
    let Ok(Place::Ours { at_slug: None, .. }) = place else {
        panic!("its own post at another slug: {place:?}");
    };
    site.delete(&older.id);
    let place = client.look(&call, "no-shows", &kept).await;
    let Ok(Place::Ours {
        id, known, looked, ..
    }) = place
    else {
        panic!("its own post, as far as anybody knows: {place:?}");
    };
    let written = client.update(&call, change(id, known, "no-shows")).await;
    assert_eq!(written, Ok(Updated::Gone));
    assert!(site.posts().is_empty(), "nothing goes out by itself");
    let made = client.create(&call, looked, live("no-shows")).await;
    let made = made.expect("a person publishes right now");
    assert_eq!(site.posts().len(), 1);

    site.delete(&made.id);
    let place = client.look(&call, "no-shows", &Kept::Nothing).await;
    let Ok(Place::Free(looked)) = place else {
        panic!("a new post, after a yes: {place:?}");
    };
    let made = client.create(&call, looked, live("no-shows")).await;
    made.expect("a person said yes later");
    assert_eq!(site.posts().len(), 1);
}

#[test]
fn a_site_shows_no_key_when_it_is_printed() {
    let client = PublishClient::new(Arc::new(FakeSite::default()));
    assert_eq!(format!("{client:?}"), "PublishClient { .. }");
    let name = <dyn PublishTarget as Contract>::CONTRACT.to_string();
    assert_eq!(name, "publish.target@1");
}
