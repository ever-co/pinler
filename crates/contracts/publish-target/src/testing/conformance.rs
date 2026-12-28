// SPDX-License-Identifier: Apache-2.0
//! The suite every plugin of [`PublishTarget`] passes.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_target() {
//!     conformance::target(&MadeUpSite::new()).await;
//! }
//! ```
//!
//! A plugin's test builds a [`Bench`]: the plugin on the clock of [`TEST_NOW`] and a made-up site that keeps posts as
//! the real one does. [`target`] runs every promise below on it, in this program and through the JSON form.

use std::sync::Arc;

use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{
    Answer, Call, CallError, Contract, ContractRef, Failure, Nothing,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};

use super::{Situation, StoredPost, a_cover, a_post};
use crate::failure::{codes, is_worth_another_try, may_have_been_made, nothing_was_sent};
use crate::{
    Change, Kept, Known, Looked, NOT_PUBLIC, NewPost, Place, Post, PostId, PostStatus,
    PublishClient, PublishTarget, SITE_FIELD, SavedPost, Slug, TakeBack, TakenBack, Updated,
    start_of,
};

/// The account a plugin is built with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignedIn {
    /// The site takes it.
    Works,
    /// It looks right, and the site refuses it.
    Refused,
    /// The address is there, and the rest cannot be a sign-in.
    Incomplete,
    /// There is no account at all.
    Nobody,
}

/// So much of a sign-in is enough to know it by.
const SECRET_START: usize = 16;

/// What a suite needs of the plugin it tests.
pub trait Bench: Send + Sync {
    /// The plugin under test, on the clock of [`TEST_NOW`], with this account.
    fn target(&self, signed_in: SignedIn) -> Arc<dyn PublishTarget>;

    /// Its manifest.
    fn manifest(&self) -> Manifest;

    /// The origin of the made-up site, as a sentence names it.
    fn origin(&self) -> String;

    /// Every form of the sign-in that must stay out of a failure.
    fn secrets(&self) -> Vec<String>;

    /// How the next request to the site ends.
    fn next(&self, situation: Situation);

    /// How the next request ends that changes something on the site. Those that read before it are answered as usual.
    fn next_change(&self, situation: Situation);

    /// The posts of the site. A cover needs only its description.
    fn posts(&self) -> Vec<StoredPost>;

    /// Somebody else writes this post on the site, and it is live. Gives its id.
    fn write(&self, post: Post) -> String;

    /// Somebody edits a post on the site by hand. That moves the time of its last edit.
    fn edit(&self, id: &str, change: &dyn Fn(&mut StoredPost));

    /// Somebody deletes a post on the site.
    fn delete(&self, id: &str);

    /// How many requests arrived.
    fn arrived(&self) -> usize;
}

fn call() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

/// The look that found nobody at the slug.
fn free(place: Answer<Place>) -> Looked {
    let said = format!("a free slug: {place:?}");
    let looked = match place {
        Ok(Place::Free(looked)) => Some(looked),
        _ => None,
    };
    looked.expect(&said)
}

/// The post of the article: its id, what is known of it and what stands at its slug.
fn ours(place: Answer<Place>) -> (String, Known, Option<SavedPost>) {
    let said = format!("the post of the article: {place:?}");
    let ours = match place {
        Ok(Place::Ours {
            id, known, at_slug, ..
        }) => Some((id, known, at_slug)),
        _ => None,
    };
    ours.expect(&said)
}

/// The post a change wrote.
fn written(updated: Answer<Updated>) -> SavedPost {
    let said = format!("the site wrote it: {updated:?}");
    let saved = match updated {
        Ok(Updated::Saved(saved)) => Some(saved),
        _ => None,
    };
    saved.expect(&said)
}

/// The post that somebody edited, and that nobody wrote over.
fn edited_there(updated: Answer<Updated>) -> SavedPost {
    let said = format!("nobody writes over an edit by hand: {updated:?}");
    let found = match updated {
        Ok(Updated::ChangedThere(found)) => Some(found),
        _ => None,
    };
    found.expect(&said)
}

fn live(post: Post) -> NewPost {
    let status = PostStatus::Publish;
    NewPost { post, status }
}

/// A change of a post, as the caller knows it from the last answer. It leaves the status as it is.
fn a_change(saved: &SavedPost, post: Post) -> Change {
    Change {
        id: saved.id.clone(),
        known: Known::of(saved),
        post,
        status: None,
    }
}

fn take_back(saved: &SavedPost) -> TakeBack {
    TakeBack {
        id: saved.id.clone(),
        known: Known::of(saved),
    }
}

/// One form of the plugin on its bench.
struct Run<'a> {
    bench: &'a dyn Bench,
    name: String,
    form: Form,
}

impl Run<'_> {
    fn target(&self, signed_in: SignedIn) -> Arc<dyn PublishTarget> {
        let forms = both_forms::<dyn PublishTarget>(self.bench.target(signed_in));
        let mut forms = forms.into_iter();
        let found = forms.find(|(form, _)| *form == self.form);
        found.expect("both forms").1
    }

    fn client(&self) -> PublishClient {
        PublishClient::new(self.target(SignedIn::Works))
    }

    /// A slug nobody used on this bench yet.
    fn slug(&self, about: &str) -> String {
        format!("{about}-{:?}", self.form).to_lowercase()
    }

    fn at(&self, slug: &str) -> Vec<StoredPost> {
        let posts = self.bench.posts().into_iter();
        posts.filter(|one| one.post.slug == slug).collect()
    }

    /// The only post at this slug.
    fn only(&self, slug: &str) -> StoredPost {
        let mut posts = self.at(slug);
        assert_eq!(posts.len(), 1, "one post at {slug}");
        posts.remove(0)
    }

    /// A live post that this plugin made.
    async fn made(&self, slug: &str) -> SavedPost {
        let target = self.target(SignedIn::Works);
        let made = target.create(&call(), live(a_post(slug))).await;
        made.expect("a new post")
    }

    /// A failure says enough to a person and nothing of the sign-in.
    fn is(&self, error: &CallError, kind: Failure, code: &str, sentence: &str) {
        assert_eq!(
            (error.kind, &*error.code),
            (kind, code),
            "{:?}: {error:?}",
            self.form
        );
        let person = error.person.as_deref().expect("a sentence");
        assert!(
            person.starts_with(sentence),
            "{person:?} is not {sentence:?}"
        );
        let printed = format!("{error:?} {error}");
        for secret in self.bench.secrets() {
            // A sentence can hold a long one cut short, so its start counts.
            let start = start_of(&secret, SECRET_START);
            assert!(!printed.contains(start), "a failure holds the sign-in");
        }
    }

    fn not_reached(&self) -> String {
        format!(
            "{} at {} could not be reached.",
            self.name,
            self.bench.origin()
        )
    }
}

/// Everything below, in both forms, on one bench.
pub async fn target(bench: &dyn Bench) {
    the_account_names_the_site(&bench.manifest());
    for form in [Form::InProcess, Form::Json] {
        let nobody = bench.target(SignedIn::Nobody);
        let about = nobody.about(&call(), Nothing {}).await;
        let name = about.expect("it says what it is without an account").name;
        let run = Run { bench, name, form };
        a_sign_in_is_looked_at_without_the_site(&run).await;
        the_site_says_whose_the_account_is(&run).await;
        a_post_is_made_kept_current_and_taken_back(&run).await;
        a_post_that_stays_live_is_not_taken_back(&run).await;
        a_post_without_a_cover_keeps_its_picture(&run).await;
        a_post_that_is_gone_is_an_answer(&run).await;
        an_edit_by_hand_is_never_written_over(&run).await;
        an_id_with_another_slug_is_another_post(&run).await;
        a_status_stays_as_it_is_on_the_site(&run).await;
        a_post_of_somebody_else_is_left_alone(&run).await;
        a_lost_answer_never_makes_a_second_post(&run).await;
        only_the_site_is_believed(&run).await;
        every_failure_keeps_its_sentence_and_its_kind(&run).await;
        nothing_leaves_after_the_deadline(&run).await;
    }
}

/// The module gives the address in one field, whatever the plugin is, and the sign-in goes nowhere else.
pub fn the_account_names_the_site(manifest: &Manifest) {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    let wanted: ContractRef = <dyn PublishTarget as Contract>::CONTRACT;
    let mut provided = manifest.provides.iter();
    assert!(provided.any(|one| one.contract == wanted));
    let fields = &manifest.credentials.fields;
    let site = fields.iter().find(|field| field.name == SITE_FIELD);
    let site = site.expect("a field for the address of the site");
    assert!(site.required && !site.secret, "{SITE_FIELD}");
    let secrets = fields.iter().filter(|field| field.secret).count();
    assert!(secrets > 0, "a sign-in is a secret");
    let own_site = HostRule::InSetting(SITE_FIELD.to_owned());
    let mut capabilities = manifest.capabilities.iter();
    let calls = capabilities.find_map(|one| match one {
        Capability::Http(hosts) => Some(hosts),
        _ => None,
    });
    assert!(calls.expect("it calls the site").contains(&own_site));
}

async fn a_sign_in_is_looked_at_without_the_site(run: &Run<'_>) {
    let before = run.bench.arrived();
    let about = run
        .target(SignedIn::Nobody)
        .about(&call(), Nothing {})
        .await;
    let wanted = about.expect("an answer").sign_in;
    assert_ne!(wanted, "", "it says what to enter");
    let whole = run
        .target(SignedIn::Works)
        .sign_in(&call(), Nothing {})
        .await;
    let login = whole.expect("a sign-in").login.unwrap_or_default();
    assert!(
        !run.bench.secrets().contains(&login),
        "a login is shown again"
    );
    let kind = Failure::Halt;
    for lacking in [SignedIn::Incomplete, SignedIn::Nobody] {
        let target = run.target(lacking);
        let error = target.sign_in(&call(), Nothing {}).await;
        let error = error.expect_err("no sign-in");
        run.is(&error, kind, codes::SIGN_IN_INCOMPLETE, &wanted);
        let error = target.check(&call(), Nothing {}).await;
        let error = error.expect_err("no sign-in");
        run.is(&error, kind, codes::SIGN_IN_INCOMPLETE, &wanted);
        let error = target.create(&call(), live(a_post("never-sent"))).await;
        let error = error.expect_err("no sign-in");
        run.is(&error, kind, codes::SIGN_IN_INCOMPLETE, &wanted);
    }
    assert_eq!(run.bench.arrived(), before, "no request left");
}

async fn the_site_says_whose_the_account_is(run: &Run<'_>) {
    let target = run.target(SignedIn::Works);
    let account = target.check(&call(), Nothing {}).await.expect("an account");
    assert_ne!(account.name, "");
    assert!(account.can_publish);
    let refused = run.target(SignedIn::Refused);
    let sentence = format!(
        "{} refused the saved credentials. Replace them on the connection, then send this again.",
        run.name
    );
    let error = refused.check(&call(), Nothing {}).await;
    let error = error.expect_err("refused");
    run.is(&error, Failure::Halt, codes::SIGN_IN_REFUSED, &sentence);
    let error = refused.create(&call(), live(a_post("refused"))).await;
    let error = error.expect_err("refused");
    run.is(&error, Failure::Halt, codes::SIGN_IN_REFUSED, &sentence);
    assert_eq!(run.at("refused").len(), 0);
}

async fn a_post_is_made_kept_current_and_taken_back(run: &Run<'_>) {
    let slug = run.slug("kept-current");
    let client = run.client();
    let looked = free(client.look(&call(), &slug, &Kept::Nothing).await);
    let mut post = a_post(&slug);
    let status = PostStatus::Draft;
    let new = NewPost {
        post: post.clone(),
        status,
    };
    let made = client.create(&call(), looked, new).await;
    let made = made.expect("a new post");
    let stored = run.only(&slug);
    assert_eq!(stored.status, PostStatus::Draft);
    described(&made, &stored);

    let kept = Kept::Post {
        id: made.id.clone(),
        known: Known::of(&made),
    };
    let (id, known, at_slug) = ours(client.look(&call(), &slug, &kept).await);
    assert_eq!((&id, &known), (&made.id, &Known::of(&made)));
    assert_eq!(at_slug.as_ref(), Some(&made), "found as it was made");
    let found = client.find(&call(), id.clone()).await;
    assert_eq!(found, Ok(Some(made)), "found by its id as it was made");

    "<p>Edited.</p>".clone_into(&mut post.html);
    let status = Some(PostStatus::Publish);
    let change = Change {
        id,
        known,
        post,
        status,
    };
    let saved = written(client.update(&call(), change).await);
    let stored = run.only(&slug);
    assert_eq!(stored.post.html, "<p>Edited.</p>");
    assert_eq!(stored.status, PostStatus::Publish);
    described(&saved, &stored);

    let taken = client.draft(&call(), take_back(&saved)).await;
    let stored = run.only(&slug);
    assert_eq!(stored.status, PostStatus::Draft);
    assert_eq!(stored.post.html, "<p>Edited.</p>", "nothing is deleted");
    let said = format!("the site took it back: {taken:?}");
    let taken = match taken {
        Ok(TakenBack::Done(taken)) => Some(taken),
        _ => None,
    };
    described(&taken.expect(&said), &stored);
}

/// The person who took the post down learns that people still read it. The answer is what the caller knows from now on.
async fn a_post_that_stays_live_is_not_taken_back(run: &Run<'_>) {
    let slug = run.slug("stays-live");
    let target = run.target(SignedIn::Works);
    let made = run.made(&slug).await;
    run.bench.next_change(Situation::StaysLive);
    let taken = target.draft(&call(), take_back(&made)).await;
    let said = format!("a post that is still live is not taken back: {taken:?}");
    let found = match taken {
        Ok(TakenBack::StillLive(found)) => Some(found),
        _ => None,
    };
    let found = found.expect(&said);
    let stored = run.only(&slug);
    assert_eq!(stored.status, PostStatus::Publish);
    described(&found, &stored);
    written(
        target
            .update(&call(), a_change(&found, a_post(&slug)))
            .await,
    );
}

/// The answer describes the post as the site holds it: the caller decides by its slug, its last edit and its status.
fn described(saved: &SavedPost, stored: &StoredPost) {
    let edited_at = Some(stored.edited_at);
    let said = (&saved.id, &saved.slug, saved.edited_at, saved.status);
    let wanted = (&stored.id, &stored.post.slug, edited_at, stored.status);
    assert_eq!(said, wanted, "described as the site holds it");
}

async fn a_post_without_a_cover_keeps_its_picture(run: &Run<'_>) {
    let slug = run.slug("with-a-cover");
    let target = run.target(SignedIn::Works);
    let shown = || {
        let cover = run.only(&slug).post.cover;
        cover.map_or_default(|cover| cover.alt)
    };
    let mut post = a_post(&slug);
    post.cover = Some(a_cover("An empty salon chair"));
    let made = target.create(&call(), live(post.clone())).await;
    let mut saved = made.expect("a new post");
    assert_eq!(shown(), "An empty salon chair");
    for (cover, shows) in [
        (None, "An empty salon chair"),
        (
            Some(a_cover("A chair by the window")),
            "A chair by the window",
        ),
    ] {
        post.cover = cover;
        let change = a_change(&saved, post.clone());
        saved = written(target.update(&call(), change).await);
        assert_eq!(shown(), shows);
    }
}

async fn a_post_that_is_gone_is_an_answer(run: &Run<'_>) {
    let slug = run.slug("gone");
    let target = run.target(SignedIn::Works);
    let made = run.made(&slug).await;
    run.bench.delete(&made.id);
    let find = Slug { slug: slug.clone() };
    assert_eq!(target.find_by_slug(&call(), find).await, Ok(None));
    let id = made.id.clone();
    assert_eq!(target.find_by_id(&call(), PostId { id }).await, Ok(None));
    let change = a_change(&made, a_post(&slug));
    assert_eq!(target.update(&call(), change).await, Ok(Updated::Gone));
    let taken = target.draft(&call(), take_back(&made)).await;
    assert_eq!(taken, Ok(TakenBack::Gone));
    assert_eq!(run.at(&slug).len(), 0, "nothing came back");
}

/// A person decides over an edit by hand, and the yes covers what that person saw. A post that goes back to a draft loses
/// nothing, so there the edit does not matter.
async fn an_edit_by_hand_is_never_written_over(run: &Run<'_>) {
    let slug = run.slug("edited-by-hand");
    let target = run.target(SignedIn::Works);
    let made = run.made(&slug).await;
    let mut known = made.clone();
    for title in ["A title of the editor", "Another title of the editor"] {
        let by_hand = |stored: &mut StoredPost| title.clone_into(&mut stored.post.title);
        run.bench.edit(&made.id, &by_hand);
        let change = a_change(&known, a_post(&slug));
        let found = edited_there(target.update(&call(), change).await);
        let stored = run.only(&slug);
        assert_eq!(stored.post.title, title, "the edit is still there");
        described(&found, &stored);
        known = found;
    }
    let mut unheard = a_change(&known, a_post(&slug));
    unheard.known.edited_at = None;
    edited_there(target.update(&call(), unheard).await);

    let post = a_post(&slug);
    let saved = written(target.update(&call(), a_change(&known, post.clone())).await);
    assert_eq!(run.only(&slug).post, post, "after a yes it is written");

    let title = "A last title";
    let by_hand = |stored: &mut StoredPost| title.clone_into(&mut stored.post.title);
    run.bench.edit(&made.id, &by_hand);
    let taken = target.draft(&call(), take_back(&saved)).await;
    let is_done = matches!(taken, Ok(TakenBack::Done(_)));
    assert!(is_done, "an edited post is taken back too: {taken:?}");
    let stored = run.only(&slug);
    assert_eq!(stored.status, PostStatus::Draft);
    assert_eq!(stored.post.title, title);
}

/// After a site was rebuilt the id of a post can belong to somebody else's.
async fn an_id_with_another_slug_is_another_post(run: &Run<'_>) {
    let slug = run.slug("before-it-was-rebuilt");
    let other = run.slug("somebody-elses-now");
    let target = run.target(SignedIn::Works);
    let made = run.made(&slug).await;
    let rebuilt = |stored: &mut StoredPost| stored.post.slug.clone_from(&other);
    run.bench.edit(&made.id, &rebuilt);
    let before = run.only(&other);
    let updated = target.update(&call(), a_change(&made, a_post(&slug))).await;
    let said = format!("nobody writes over another post: {updated:?}");
    let found = match updated {
        Ok(Updated::AnotherPost(found)) => Some(found),
        _ => None,
    };
    described(&found.expect(&said), &before);
    let taken = target.draft(&call(), take_back(&made)).await;
    let is_left = matches!(taken, Ok(TakenBack::AnotherPost(_)));
    assert!(is_left, "nobody takes another post back: {taken:?}");
    assert_eq!(run.only(&other), before, "it is as it was");
}

/// A person at the site can put a draft live, and an update of its text says nothing about that.
async fn a_status_stays_as_it_is_on_the_site(run: &Run<'_>) {
    let slug = run.slug("status");
    let target = run.target(SignedIn::Works);
    let mut saved = run.made(&slug).await;
    for status in [PostStatus::Draft, PostStatus::Publish] {
        run.bench.edit(&saved.id, &|stored| stored.status = status);
        let id = saved.id.clone();
        let found = target.find_by_id(&call(), PostId { id }).await;
        let found = found.expect("an answer").expect("a post");
        described(&found, &run.only(&slug));
        let change = a_change(&found, a_post(&slug));
        saved = written(target.update(&call(), change).await);
        let stored = run.only(&slug);
        assert_eq!(stored.status, status, "the status is as it was");
        described(&saved, &stored);
    }
    for status in [PostStatus::Draft, PostStatus::Publish] {
        let mut change = a_change(&saved, a_post(&slug));
        change.status = Some(status);
        saved = written(target.update(&call(), change).await);
        assert_eq!(run.only(&slug).status, status, "a person asked for it");
    }
}

async fn a_post_of_somebody_else_is_left_alone(run: &Run<'_>) {
    let slug = run.slug("somebody-elses");
    let theirs = run.bench.write(a_post(&slug));
    let client = run.client();
    let other = Kept::Post {
        id: "no-post-has-this-id".to_owned(),
        known: Known {
            slug: slug.clone(),
            edited_at: Some(TEST_NOW),
        },
    };
    for kept in [Kept::Nothing, other] {
        let place = client.look(&call(), &slug, &kept).await;
        let said = format!("a taken slug: {place:?}");
        let found = match place {
            Ok(Place::Taken(found)) => Some(found.id),
            _ => None,
        };
        assert_eq!(found, Some(theirs.clone()), "{said}");
    }
}

/// The rule of the contract: note, look, create. A post whose answer was lost is found again.
async fn a_lost_answer_never_makes_a_second_post(run: &Run<'_>) {
    let slug = run.slug("lost-answer");
    let client = run.client();
    let looked = free(client.look(&call(), &slug, &Kept::Nothing).await);
    run.bench.next_change(Situation::LoseAnswer);
    let lost = client.create(&call(), looked, live(a_post(&slug))).await;
    let lost = lost.expect_err("the answer was lost");
    let sentence = run.not_reached();
    run.is(&lost, Failure::Permanent, codes::OUTCOME_UNKNOWN, &sentence);
    assert!(is_worth_another_try(&lost) && !nothing_was_sent(&lost));
    assert!(may_have_been_made(&lost), "the note stays");
    assert_eq!(run.at(&slug).len(), 1, "the site made it");

    let (_, known, found) = ours(client.look(&call(), &slug, &Kept::Creating).await);
    let found = found.expect("the post that was made");
    assert_eq!(known, Known::of(&found), "known as it was found");
    run.bench.next_change(Situation::LoseAnswer);
    let again = a_change(&found, a_post(&slug));
    let lost = client.update(&call(), again.clone()).await;
    let lost = lost.expect_err("the answer was lost");
    run.is(&lost, Failure::Retry, codes::NO_ANSWER, &sentence);
    // The site wrote it, and the caller never heard the new time. A plugin that knows its own writing again may say so.
    let now = match client.update(&call(), again).await {
        Ok(Updated::Saved(now)) => now,
        updated => edited_there(updated),
    };
    written(client.update(&call(), a_change(&now, a_post(&slug))).await);
    assert_eq!(run.at(&slug).len(), 1, "one post");

    let other = client.look(&call(), "another-slug", &Kept::Creating).await;
    let new = live(a_post(&slug));
    let error = client.create(&call(), free(other), new).await;
    let error = error.expect_err("another slug was looked up");
    assert_eq!(error.code, codes::NOT_LOOKED_UP);
    assert_eq!(run.at(&slug).len(), 1, "one post");
}

/// How a status ends: its kind, its code, its code for a new post, and the start of its sentence.
fn meaning(run: &Run<'_>, status: u16, what: &str) -> (Failure, &'static str, String) {
    let name = &run.name;
    let is_new = what == "create the post";
    match status {
        401 => (
            Failure::Halt,
            codes::SIGN_IN_REFUSED,
            format!("{name} refused the saved credentials."),
        ),
        403 => (
            Failure::Permanent,
            codes::NOT_ALLOWED,
            format!("{name} did not let this account {what}."),
        ),
        300..=399 => (
            Failure::Permanent,
            codes::OTHER_ADDRESS,
            format!("{name} answered from another address."),
        ),
        _ => {
            let sentence = format!("{name} answered {status} while trying to {what}.");
            let (kind, code) = match status {
                500 | 503 if is_new => (Failure::Permanent, codes::OUTCOME_UNKNOWN),
                409 | 429 | 500 | 503 => (Failure::Retry, codes::REFUSED_FOR_NOW),
                _ => (Failure::Permanent, codes::REFUSED),
            };
            (kind, code, sentence)
        }
    }
}

async fn every_failure_keeps_its_sentence_and_its_kind(run: &Run<'_>) {
    let slug = run.slug("failing");
    let target = run.target(SignedIn::Works);
    let find = || Slug { slug: slug.clone() };
    let looking = format!("look up the slug {slug}");
    for status in [301, 400, 401, 403, 409, 429, 500, 503] {
        for situation in [Situation::Status(status), Situation::Repeats(status)] {
            run.bench.next(situation);
            let error = target.find_by_slug(&call(), find()).await;
            let (kind, code, sentence) = meaning(run, status, &looking);
            run.is(&error.expect_err("refused"), kind, code, &sentence);
            run.bench.next(situation);
            let error = target.create(&call(), live(a_post(&slug))).await;
            let (kind, code, sentence) = meaning(run, status, "create the post");
            let error = error.expect_err("refused");
            run.is(&error, kind, code, &sentence);
            let is_unknown = code == codes::OUTCOME_UNKNOWN;
            assert_eq!(may_have_been_made(&error), is_unknown, "{status}");
        }
    }
    run.bench.next(Situation::Status(400));
    let error = target.create(&call(), live(a_post(&slug))).await;
    let person = error.expect_err("refused").person.unwrap_or_default();
    let said = format!(" It said: {}", super::SAID);
    assert!(person.ends_with(&said), "{person}");

    let sentence = run.not_reached();
    run.bench.next(Situation::Unreachable);
    let error = target.create(&call(), live(a_post(&slug))).await;
    let error = error.expect_err("nobody there");
    run.is(&error, Failure::Retry, codes::NOT_REACHED, &sentence);
    assert!(nothing_was_sent(&error));
    run.bench.next(Situation::NotPublic);
    let error = target.create(&call(), live(a_post(&slug))).await;
    let error = error.expect_err("a private address");
    run.is(&error, Failure::Permanent, codes::NOT_PUBLIC, NOT_PUBLIC);
    assert_eq!(run.at(&slug).len(), 0, "none of these made a post");
}

/// How a request ends that did not bring the post, and what is wrong then: its kind, its code and its sentence.
fn unbelievable(run: &Run<'_>) -> [(Situation, &'static str, String); 4] {
    let no_post = format!("{} did not return the post.", run.name);
    let not_found = format!("{} answered 404 while trying to ", run.name);
    [
        (Situation::NoPost, codes::NO_POST, no_post.clone()),
        (Situation::Page(200), codes::NO_POST, no_post),
        (
            Situation::Page(404),
            codes::REFUSED_FOR_NOW,
            not_found.clone(),
        ),
        (Situation::Gateway, codes::REFUSED_FOR_NOW, not_found),
    ]
}

/// A slug is free, a post is gone and a post is taken back when the site itself says so. A server in front of it says
/// nothing, with a page or in JSON, and neither does an answer without the post. Whoever believed them would make a second post, or
/// leave one live that a person took down.
async fn only_the_site_is_believed(run: &Run<'_>) {
    let slug = run.slug("believed");
    let target = run.target(SignedIn::Works);
    let mut saved = run.made(&slug).await;
    let id = saved.id.clone();
    let find = || Slug { slug: slug.clone() };
    let find_id = || PostId { id: id.clone() };
    let retry = Failure::Retry;
    for (situation, code, sentence) in unbelievable(run) {
        run.bench.next(situation);
        let found = target.find_by_slug(&call(), find()).await;
        let error = found.expect_err("nobody said that the slug is free");
        run.is(&error, retry, code, &sentence);
        run.bench.next(situation);
        let found = target.find_by_id(&call(), find_id()).await;
        let error = found.expect_err("nobody said that the post is gone");
        run.is(&error, retry, code, &sentence);
        for is_the_change in [false, true] {
            let next = |situation| {
                if is_the_change {
                    run.bench.next_change(situation);
                } else {
                    run.bench.next(situation);
                }
            };
            next(situation);
            let change = a_change(&saved, a_post(&slug));
            let written = target.update(&call(), change).await;
            let error = written.expect_err("nobody said that the post is written or gone");
            run.is(&error, retry, code, &sentence);
            next(situation);
            let taken = target.draft(&call(), take_back(&saved)).await;
            let error = taken.expect_err("nobody said that the post is taken back or gone");
            run.is(&error, retry, code, &sentence);
            // One that did it without saying so has moved the time of the last edit.
            let found = target.find_by_id(&call(), find_id()).await;
            saved = found.expect("an answer").expect("the post");
        }
    }
    let new = run.slug("believed-new");
    for (situation, code, sentence) in unbelievable(run) {
        run.bench.next_change(situation);
        let made = target.create(&call(), live(a_post(&new))).await;
        let error = made.expect_err("nobody said that the post is made");
        // A site that calls it done may have made it. One that does not know the route has not.
        let is_unknown = code == codes::NO_POST;
        let (kind, code) = if is_unknown {
            (Failure::Permanent, codes::OUTCOME_UNKNOWN)
        } else {
            (retry, code)
        };
        run.is(&error, kind, code, &sentence);
        assert_eq!(may_have_been_made(&error), is_unknown, "{situation:?}");
    }
}

/// A caller who stopped waiting starts nothing.
async fn nothing_leaves_after_the_deadline(run: &Run<'_>) {
    let before = run.bench.arrived();
    let mut late = call();
    late.deadline = TEST_NOW;
    let target = run.target(SignedIn::Works);
    let error = target.create(&late, live(a_post("too-late"))).await;
    let error = error.expect_err("too late");
    let sentence = run.not_reached();
    run.is(&error, Failure::Retry, codes::DEADLINE_PASSED, &sentence);
    assert!(nothing_was_sent(&error));
    assert_eq!(run.bench.arrived(), before);
}
