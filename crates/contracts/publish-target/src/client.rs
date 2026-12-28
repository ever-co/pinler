// SPDX-License-Identifier: Apache-2.0
//! What a module calls a site through. It holds the rule that keeps one article at one post.
//!
//! ```ignore
//! let site = PublishClient::new(target);
//! let looked = match site.look(&call, &post.slug, &kept).await? {
//!     Place::Taken(_) => return refuse_the_slug(),
//!     Place::Free(looked) => looked,
//!     Place::Ours { id, known, .. } => {
//!         let status = None; // as it is on the site
//!         let change = Change { id, known, post, status };
//!         return match site.update(&call, change).await? {
//!             Updated::Saved(saved) => keep(saved, Known::of(&saved)),
//!             Updated::ChangedThere(now) | Updated::AnotherPost(now) => ask_a_person(now),
//!             // Somebody deleted it on the site. It never goes out again by itself.
//!             Updated::Gone => ask_whether_to_publish_it_again(),
//!         };
//!     }
//! };
//! note(Kept::Creating).await?;
//! match site.create(&call, looked, NewPost { post, status }).await {
//!     Ok(saved) => keep(saved, Known::of(&saved)),
//!     Err(error) if may_have_been_made(&error) => try_again_later(error), // the note stays
//!     Err(error) => {
//!         note(kept.before_creating()).await?;
//!         Err(error)
//!     }
//! }
//! ```

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError};

use crate::failure::codes;
use crate::{
    Change, Known, NewPost, PostId, PublishTarget, SavedPost, Slug, TakeBack, TakenBack, Updated,
};

/// What the caller kept of the post of an article on this site.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Kept {
    /// It never made one here.
    #[default]
    Nothing,
    /// It was about to make one and never learned how that ended. A post at the slug is that one. Only a failure that
    /// [may have made the post](crate::failure::may_have_been_made) leaves this note. After any other it is
    /// [`before_creating`](Self::before_creating) again.
    Creating,
    /// It made one.
    Post {
        /// Its id.
        id: String,
        /// What the site said of it after the last writing.
        known: Known,
    },
}

impl Kept {
    /// The note after a `create` that made nothing, from the one this attempt started with.
    ///
    /// An older [`Creating`](Self::Creating) does not come back. This attempt looked, and there was no post of the earlier
    /// one. With the old note, a post that somebody writes at the slug from now on would count as the own one and be
    /// written over. The id of a post that was made stays.
    #[must_use]
    pub fn before_creating(self) -> Self {
        match self {
            Self::Nothing | Self::Creating => Self::Nothing,
            Self::Post { .. } => self,
        }
    }
}

/// The proof that a slug was looked up in this attempt. Only [`PublishClient::look`] makes one, and one new post uses
/// it up.
#[derive(Debug)]
#[must_use = "a new post needs it"]
pub struct Looked {
    slug: String,
}

/// What stands at the slug of an article.
#[derive(Debug)]
pub enum Place {
    /// Nobody has the slug, and the article has no post here.
    Free(Looked),
    /// The article has a post here.
    Ours {
        /// Its id.
        id: String,
        /// What is known of it, for a change. After [`Kept::Creating`] it is the post that was found.
        known: Known,
        /// The post at the slug. Nothing when the kept post has another slug on the site.
        at_slug: Option<SavedPost>,
        /// For a new post in the same step, when this one is gone and the person who publishes right now was told so. No
        /// schedule and no program uses it.
        looked: Looked,
    },
    /// Somebody else wrote a post at this slug. It is left alone.
    Taken(SavedPost),
}

/// A site a module may call.
#[derive(Clone)]
pub struct PublishClient {
    target: Arc<dyn PublishTarget>,
}

impl std::fmt::Debug for PublishClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PublishClient")
            .finish_non_exhaustive()
    }
}

impl PublishClient {
    /// The client of a site.
    #[must_use]
    pub fn new(target: Arc<dyn PublishTarget>) -> Self {
        Self { target }
    }

    /// The site, for the operations this client adds no rule to.
    #[must_use]
    pub fn target(&self) -> &dyn PublishTarget {
        &*self.target
    }

    /// Looks the slug up and says whose post stands there. Every attempt starts with this.
    pub async fn look(&self, call: &Call, slug: &str, kept: &Kept) -> Answer<Place> {
        let slug = slug.to_owned();
        let looked = Looked { slug: slug.clone() };
        let at_slug = self.target.find_by_slug(call, Slug { slug }).await?;
        let own = match kept {
            Kept::Nothing => None,
            Kept::Creating => at_slug
                .as_ref()
                .map(|found| (found.id.clone(), Known::of(found))),
            Kept::Post { id, known } => Some((id.clone(), known.clone())),
        };
        let is_own = |found: &SavedPost| own.as_ref().is_some_and(|(id, _)| *id == found.id);
        if let Some(other) = at_slug.as_ref().filter(|found| !is_own(found)) {
            return Ok(Place::Taken(other.clone()));
        }
        Ok(match own {
            Some((id, known)) => Place::Ours {
                id,
                known,
                at_slug,
                looked,
            },
            None => Place::Free(looked),
        })
    }

    /// Makes the post. Note before that one is being made: when the answer is lost the outcome is unknown, and
    /// [`Kept::Creating`] finds the post at the next attempt. After a failure that
    /// [made none](crate::failure::may_have_been_made) the note is [`Kept::before_creating`].
    pub async fn create(&self, call: &Call, looked: Looked, new: NewPost) -> Answer<SavedPost> {
        if looked.slug != new.post.slug {
            let log = "the slug of the new post is not the one that was looked up";
            return Err(CallError::permanent(codes::NOT_LOOKED_UP, log));
        }
        self.target.create(call, new).await
    }

    /// The post with this id, for a person who decides what becomes of it. Nothing when it is gone from the site.
    pub async fn find(&self, call: &Call, id: String) -> Answer<Option<SavedPost>> {
        self.target.find_by_id(call, PostId { id }).await
    }

    /// Writes the post again, if it still is as the caller knows it.
    pub async fn update(&self, call: &Call, change: Change) -> Answer<Updated> {
        self.target.update(call, change).await
    }

    /// Takes the post back to a draft, if it still has the slug the caller knows.
    pub async fn draft(&self, call: &Call, post: TakeBack) -> Answer<TakenBack> {
        self.target.draft(call, post).await
    }
}
