// SPDX-License-Identifier: Apache-2.0
//! What helps the tests of a plugin and of a module that publishes. Only tests turn it on.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "a suite stops at the first promise a plugin does not keep"
)]

pub mod conformance;
mod fake;
mod posts;

pub use fake::FakeSite;
pub use posts::{Posts, StoredPost};

use crate::{Cover, Post};

/// How a request to a made-up site ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    /// No connection is made.
    Unreachable,
    /// The address of the site leads into a private network.
    NotPublic,
    /// The site answers with this status and says [`SAID`].
    Status(u16),
    /// The site answers with this status and says the sign-in back that it was sent.
    Repeats(u16),
    /// The site does it and answers without the post.
    NoPost,
    /// Something in front of the site answers with this status and a page. The site hears nothing.
    Page(u16),
    /// Something in front of the site answers 404 in JSON and says [`NO_ROUTE`]. The site hears nothing.
    Gateway,
    /// The site does it, and its answer is lost on the way.
    LoseAnswer,
    /// The site does it, and a rule of its own puts the post live at once. Its answer says so.
    StaysLive,
}

/// What a made-up site says when it answers with a [`Situation::Status`].
pub const SAID: &str = "Not now.";

/// What a server in front of a made-up site says when it answers with [`Situation::Gateway`].
pub const NO_ROUTE: &str = "no Route matched with those values";

/// The address of a picture that a made-up site can copy. It answers with a JPEG.
pub const COVER_URL: &str = "https://pictures.example.com/salon-chair.jpg";

/// An article at this slug, without a cover.
#[must_use]
pub fn a_post(slug: &str) -> Post {
    Post {
        title: "How to cut no-shows at a salon".to_owned(),
        slug: slug.to_owned(),
        html: "<p>Salon no-shows cost a chair a full slot.</p>".to_owned(),
        excerpt: "Why salon clients miss appointments.".to_owned(),
        cover: None,
    }
}

/// The cover at [`COVER_URL`] with this description.
#[must_use]
pub fn a_cover(alt: &str) -> Cover {
    Cover {
        url: COVER_URL.to_owned(),
        alt: alt.to_owned(),
        credit: "Photo: Lena, CC BY-SA 4.0, via the test library".to_owned(),
    }
}
