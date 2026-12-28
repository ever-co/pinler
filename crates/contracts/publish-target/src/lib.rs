// SPDX-License-Identifier: Apache-2.0
//! The seam to the sites a workspace publishes its articles on, `publish.target@1`.
//!
//! A plugin fills it for one content system. The module that asks keeps which sites a project has and which post is
//! whose. It never learns what is behind a site: the name, the sentence about the sign-in and the form of videos come
//! from [`PublishTarget::about`].
//!
//! **What it is for.** A site that is reached over HTTP with a sign-in, and that keeps posts of its own. A folder of
//! files, such as the content of a static site, is none of these: articles reach it through the sync with a repository.
//!
//! **The account.** A plugin is built for one site. It reads the address from the field [`SITE_FIELD`] of its account
//! and the sign-in from fields of its own, so no message of this contract has a place for a password or a key.
//!
//! **Failures.** Every failure is a [`CallError`](ever_pinler_core::contract::CallError) with a sentence for the
//! person. [`Cms`] words them, so each plugin says the same. [`failure::is_worth_another_try`],
//! [`failure::nothing_was_sent`] and [`failure::may_have_been_made`] read what one means. A post that is gone from the site
//! is an answer, not a failure.
//!
//! **One post for one article.** A site can keep a new post and lose the answer on the way, and a second `create` would
//! make a second post. So `create` is never repeated blindly: the caller notes that it is about to create, and every
//! attempt looks the slug up first. [`PublishClient`] holds that rule. It hands out [`Looked`] when it has looked, and
//! creates nothing without one. The note stays only after a failure that [may have made the
//! post](failure::may_have_been_made). After any other the caller keeps [`Kept::before_creating`], or the next attempt
//! would take a post somebody else wrote at that slug for its own.
//!
//! **Nobody's work is written over.** People edit posts at the site by hand, and a site can be rebuilt so that an id
//! belongs to another post. So the caller keeps what the site said of a post after each writing, [`Known`], and gives it
//! with every change. The plugin reads the post first. A post that was edited since is
//! [`ChangedThere`](Updated::ChangedThere), one with another slug is [`AnotherPost`](Updated::AnotherPost), and nothing is
//! written in either case: a person decides, never an assistant or a schedule. There is no switch to write anyway. The yes
//! of a person covers what they saw, so the caller sends the [`Known`] of the answer the person read. When somebody edits
//! the post once more in between, it is `ChangedThere` again.
//!
//! An update whose answer was lost can have moved the time of the last edit itself, and the slug too when the change had a
//! new one. Nobody can tell that from an edit by hand. So the next call can say `ChangedThere` or `AnotherPost` of the
//! caller's own writing, and the caller tells the person that its last attempt had no answer.
//!
//! **A post that is gone stays gone.** Whoever deleted a post on the site, or put it in the bin, meant it. So a caller never
//! answers [`Gone`](Updated::Gone) with a `create` of its own, neither from a schedule nor in a sync. It stops and asks a
//! person: publish the article again as a new post, which starts from [`Kept::Nothing`], or leave it and call the article
//! taken down. Only a person who publishes at that moment, and reads that the post is gone, may send it out in the same
//! step.
//!
//! **Give a slow site time.** An outcome is unknown when the site had no answer after [`REQUEST_SECONDS`], and it can
//! still be at work then. So a caller waits [`SETTLE_SECONDS`] after `outcome_unknown` before it looks again. A look that
//! comes too early finds a free slug and leads to the second post.
//!
//! **And do not wait for long.** The look follows by itself soon after that minute. When the note is old, the caller asks a
//! person in place of looking: a post that somebody wrote by hand in the meantime would be taken for its own.

mod address;
mod client;
pub mod failure;
mod post;
mod refusal;
#[cfg(feature = "testing")]
pub mod testing;

pub use address::{PRIVATE_HOSTS, site_address};
pub use client::{Kept, Looked, Place, PublishClient};
pub use post::{
    About, Change, Cover, Known, NewPost, Post, PostId, PostStatus, SavedPost, SignIn, Slug,
    Standing, TakeBack, TakenBack, Updated, VideoForm,
};
pub use refusal::{Cms, NOT_PUBLIC, Step, start_of};

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;

pub use post::Account;

/// The field of the account that holds the address of the site, with its folder for a site installed in one. It is no
/// secret, and every plugin of this contract has it.
pub const SITE_FIELD: &str = "site";

/// The longest one call takes, in seconds: a change of a post with a new cover is seven requests, and each may take
/// [`REQUEST_SECONDS`]. A caller that gives less time can cut a step short.
pub const CALL_SECONDS: u64 = 7 * REQUEST_SECONDS;

/// The longest a site has for one answer.
pub const REQUEST_SECONDS: u64 = 20;

/// How long a caller waits after a new post with an unknown outcome before it looks at the slug again, in seconds.
pub const SETTLE_SECONDS: u64 = 60;

contract! {
    /// One site of a workspace, with the account it was connected with.
    pub trait PublishTarget = "publish.target" @ 1, Connection {
        /// What the content system is called and how it takes an article. It needs no account.
        fn about(Nothing) -> About as "about", resend Safe;

        /// Looks at the sign-in without asking the site: whether it can be one, and whose it is. One that cannot be is
        /// refused for good with the sentence of [`About::sign_in`].
        fn sign_in(Nothing) -> SignIn as "sign-in", resend Safe;

        /// Asks the site whose the account is and whether it can publish.
        fn check(Nothing) -> Account as "check", resend Safe;

        /// The post at a slug, whoever wrote it and whether it is live or not. Nothing when the slug is free, and only
        /// the word of the site makes it free: an answer that cannot be read is a failure, because a caller who believed
        /// it would make the post a second time. A post the account may not see is a refusal.
        fn find_by_slug(Slug) -> Option<SavedPost> as "find-by-slug", resend Safe;

        /// The post with this id, live or not. Nothing when it is gone from the site.
        fn find_by_id(PostId) -> Option<SavedPost> as "find-by-id", resend Safe;

        /// Makes a post. When the answer is lost the outcome is unknown: the next attempt looks the slug up before it
        /// makes one. Call it through [`PublishClient::create`].
        fn create(NewPost) -> SavedPost as "create", resend Never;

        /// Writes a post again, if it still is as the caller knows it. The plugin reads it first, and with nothing between
        /// that and the writing: one that copies a cover before it writes reads the post once more after that. It is gone
        /// only when the site itself says that: a 404 of a server in front of it is a failure worth another try.
        ///
        /// A content system that guards its own posts also refuses a change when somebody edits the post between the
        /// reading and the writing. One without such a guard loses an edit of those seconds, and its plugin says so.
        fn update(Change) -> Updated as "update", resend Safe;

        /// Takes a post back to a draft, if it still has the slug the caller knows. Nothing is deleted. It is done once
        /// the site answered with the post as a draft. One that the site answers as live is
        /// [`StillLive`](TakenBack::StillLive), and no failure: a person takes it down at the site.
        fn draft(TakeBack) -> TakenBack as "draft", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend, SeamKind};

    use super::*;

    #[test]
    fn only_a_new_post_is_never_asked_for_twice() {
        let operations = <dyn PublishTarget as Contract>::operations();
        assert_eq!(operations.len(), 8);
        let never = operations.iter().filter(|one| one.resend == Resend::Never);
        let never: Vec<&str> = never.map(|one| one.name.as_str()).collect();
        assert_eq!(never, ["create"]);
        assert_eq!(<dyn PublishTarget as Contract>::SEAM, SeamKind::Connection);
        let name = <dyn PublishTarget as Contract>::CONTRACT.to_string();
        assert_eq!(name, "publish.target@1");
    }

    /// Which site it is and how one signs in come with the account. A message that held a key could end in a log.
    #[test]
    fn no_message_has_a_place_for_a_sign_in() {
        for one in <dyn PublishTarget as Contract>::operations() {
            let input = one.input.to_value()["properties"].to_string();
            for word in ["password", "\"key\"", "token", "secret", "\"site\""] {
                assert!(!input.contains(word), "{} takes {word}", one.name);
            }
        }
    }
}
