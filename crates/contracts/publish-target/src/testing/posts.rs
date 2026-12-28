// SPDX-License-Identifier: Apache-2.0
//! The posts of a made-up site, whatever content system it plays.

use ever_pinler_test_utils::TEST_NOW;
use time::{Duration, OffsetDateTime};

use crate::{Post, PostStatus};

/// A post as a site holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPost {
    /// Its id at the site.
    pub id: String,
    /// What it holds.
    pub post: Post,
    /// Whether it is live.
    pub status: PostStatus,
    /// When it was last edited.
    pub edited_at: OffsetDateTime,
}

/// Every post of a made-up site, the oldest first. The clock of the site goes on by a second with each edit.
#[derive(Debug, Clone, Default)]
pub struct Posts {
    all: Vec<StoredPost>,
    made: u32,
    edits: u32,
    stays_live: bool,
}

impl Posts {
    fn now(&mut self) -> OffsetDateTime {
        self.edits += 1;
        TEST_NOW - Duration::DAY + Duration::seconds(self.edits.into())
    }

    /// Adds a post. Its id is a number that no post had before.
    pub fn add(&mut self, post: Post, status: PostStatus) -> StoredPost {
        self.made += 1;
        let stored = StoredPost {
            id: self.made.to_string(),
            post,
            status,
            edited_at: self.now(),
        };
        self.all.push(stored.clone());
        stored
    }

    /// A rule of the site puts the next post that is edited live, whatever the edit says.
    pub fn put_the_next_live(&mut self) {
        self.stays_live = true;
    }

    /// Edits a post and gives it back. Nothing when it is not there.
    pub fn edit(&mut self, id: &str, change: impl FnOnce(&mut StoredPost)) -> Option<StoredPost> {
        let now = self.now();
        let stays_live = std::mem::take(&mut self.stays_live);
        let stored = self.all.iter_mut().find(|one| one.id == id)?;
        change(stored);
        if stays_live {
            stored.status = PostStatus::Publish;
        }
        stored.edited_at = now;
        Some(stored.clone())
    }

    /// Deletes a post.
    pub fn delete(&mut self, id: &str) {
        self.all.retain(|one| one.id != id);
    }

    /// The post with this id.
    #[must_use]
    pub fn with_id(&self, id: &str) -> Option<&StoredPost> {
        self.all.iter().find(|one| one.id == id)
    }

    /// The post at this slug.
    #[must_use]
    pub fn at(&self, slug: &str) -> Option<&StoredPost> {
        self.all.iter().find(|one| one.post.slug == slug)
    }

    /// All of them.
    #[must_use]
    pub fn all(&self) -> &[StoredPost] {
        &self.all
    }
}
