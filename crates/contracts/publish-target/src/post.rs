// SPDX-License-Identifier: Apache-2.0
//! What travels between a module and a site.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// How a video stands in the HTML a site gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoForm {
    /// Its address in a paragraph of its own. The site makes a player of it.
    Address,
    /// The player itself.
    Player,
}

/// A content system, as a person knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct About {
    /// Its name.
    pub name: String,
    /// The form of videos it takes.
    pub videos: VideoForm,
    /// What a person reads when the sign-in lacks something: what to enter, and where it comes from.
    pub sign_in: String,
}

/// A sign-in that can be one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct SignIn {
    /// The name a person may see again, such as a user name. Nothing where the whole sign-in is secret.
    pub login: Option<String>,
}

/// The account, as the site describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// The name the site gives.
    pub name: String,
    /// Whether it can make a post live.
    pub can_publish: bool,
}

impl Account {
    /// What a person reads after a check of the connection to `site`. An error is an account that cannot publish.
    pub fn verdict(&self, site: &str) -> Result<String, String> {
        let name = &self.name;
        if self.can_publish {
            return Ok(format!("Pinler can publish to {site} as {name}."));
        }
        Err(format!(
            "The account {name} cannot publish posts on {site}. Give it the Author role or higher, or connect another account."
        ))
    }
}

/// Whether a post is live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    /// Everybody reads it.
    Publish,
    /// Only people who sign in at the site read it.
    Draft,
}

/// The picture on top of a post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cover {
    /// Its address. A site that keeps pictures itself gets a copy.
    pub url: String,
    /// What it shows, for whoever cannot see it.
    pub alt: String,
    /// Who made it and under which licence, as text.
    pub credit: String,
}

/// An article as a site gets it. Whether it is live comes beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Post {
    /// Its title, as text.
    pub title: String,
    /// Its place in the address.
    pub slug: String,
    /// The finished HTML. A site never gets Markdown.
    pub html: String,
    /// Its summary, as text.
    pub excerpt: String,
    /// Its cover. Without one the post keeps the picture it has on the site.
    pub cover: Option<Cover>,
}

/// A post, as the site describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavedPost {
    /// Its id at the site.
    pub id: String,
    /// Its address, where the site says one. Always of the web, `http` or `https`: a person opens it.
    pub url: Option<String>,
    /// Its slug, as the site keeps it. A site changes one that is taken or that holds signs it does not keep.
    pub slug: String,
    /// When it was last edited, by the clock of the site and to the millisecond. Nothing when the site says no time that
    /// can be read.
    #[serde(default, with = "ever_pinler_core::moment::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub edited_at: Option<OffsetDateTime>,
    /// Whether it is live now.
    pub status: PostStatus,
}

/// A place in the addresses of a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Slug {
    /// The slug.
    pub slug: String,
}

/// A post by its id at the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PostId {
    /// The id.
    pub id: String,
}

/// A new post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewPost {
    /// What it holds.
    pub post: Post,
    /// Live or waiting.
    pub status: PostStatus,
}

/// What a caller knows of a post it made: how the site described it after the last writing, or as a person saw it who
/// said yes to writing over it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    /// Its slug at the site.
    pub slug: String,
    /// When it was last edited. Nothing when the caller never learned it.
    #[serde(default, with = "ever_pinler_core::moment::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub edited_at: Option<OffsetDateTime>,
}

/// How a post stands at the site, compared with what the caller knows of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Nobody touched it since.
    AsKnown,
    /// It is the post of the article, and somebody edited it since. So is one whose last edit the caller or the site
    /// cannot name.
    Edited,
    /// It has another slug, so the id may belong to a post of somebody else, for example after a site was rebuilt.
    Another,
}

impl Known {
    /// What is known of a post from now on.
    #[must_use]
    pub fn of(post: &SavedPost) -> Self {
        Self {
            slug: post.slug.clone(),
            edited_at: post.edited_at,
        }
    }

    /// Compares it with the post that has the id now.
    #[must_use]
    pub fn compared_with(&self, found: &SavedPost) -> Standing {
        // A moment travels with three digits of a second's fraction, so a finer one is no edit.
        let kept = |moment: Option<OffsetDateTime>| {
            moment.map(|moment| moment.unix_timestamp_nanos() / 1_000_000)
        };
        if found.slug != self.slug {
            Standing::Another
        } else if self.edited_at.is_some() && kept(self.edited_at) == kept(found.edited_at) {
            Standing::AsKnown
        } else {
            Standing::Edited
        }
    }
}

/// A post of the caller, with everything it shall hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Change {
    /// Its id at the site.
    pub id: String,
    /// What the caller knows of it. Only a post that is still as known is written.
    pub known: Known,
    /// What it shall hold.
    pub post: Post,
    /// Live or waiting. Nothing leaves it as it is on the site, so a draft somebody published there stays public. To put
    /// a post live, or to take it down, is a wish of a person of its own.
    pub status: Option<PostStatus>,
}

/// What became of a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", content = "post", rename_all = "kebab-case")]
pub enum Updated {
    /// The site wrote it. This is the post now, and what is known of it from now on.
    Saved(SavedPost),
    /// The post is gone from the site. A person decides whether the article goes out again: the caller makes no new post
    /// by itself.
    Gone,
    /// Somebody edited the post at the site since the caller last wrote it. Nothing was written.
    ChangedThere(SavedPost),
    /// The id belongs to a post with another slug. Nothing was written.
    AnotherPost(SavedPost),
}

/// A post of the caller that shall go back to a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TakeBack {
    /// Its id at the site.
    pub id: String,
    /// What the caller knows of it. A post that was edited since is taken back too: nothing of it is lost.
    pub known: Known,
}

/// What became of a post that shall go back to a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", content = "post", rename_all = "kebab-case")]
pub enum TakenBack {
    /// The site took it back. This is the post now.
    Done(SavedPost),
    /// The site answered with the post, and it is still live. A rule of the site can do that. Another try changes nothing:
    /// the caller tells the person, and keeps what it knows of the post from now on.
    StillLive(SavedPost),
    /// The post is gone from the site.
    Gone,
    /// The id belongs to a post with another slug. It is as it was.
    AnotherPost(SavedPost),
}

impl TakenBack {
    /// What it means that a site answered a take-back with this post. Only the status in the answer says whether it was
    /// done.
    #[must_use]
    pub fn answered(post: SavedPost) -> Self {
        match post.status {
            PostStatus::Draft => Self::Done(post),
            PostStatus::Publish => Self::StillLive(post),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::Duration;
    use time::macros::{datetime, offset};

    use super::*;

    #[test]
    fn a_person_reads_whether_the_account_can_publish() {
        let site = "https://example.com/blog";
        let mut account = Account {
            name: "Editor".to_owned(),
            can_publish: true,
        };
        let can = "Pinler can publish to https://example.com/blog as Editor.";
        assert_eq!(account.verdict(site), Ok(can.to_owned()));
        account.can_publish = false;
        let cannot = "The account Editor cannot publish posts on https://example.com/blog. Give it the Author role or higher, or connect another account.";
        assert_eq!(account.verdict(site), Err(cannot.to_owned()));
    }

    #[test]
    fn a_post_is_as_known_with_the_same_slug_and_the_same_time() {
        let written = datetime!(2026-03-01 10:00 UTC);
        let post = |slug: &str, edited_at| SavedPost {
            id: "7".to_owned(),
            url: None,
            slug: slug.to_owned(),
            edited_at,
            status: PostStatus::Publish,
        };
        let known = Known::of(&post("no-shows", Some(written)));
        let compared = |slug, edited_at| known.compared_with(&post(slug, edited_at));
        assert_eq!(compared("no-shows", Some(written)), Standing::AsKnown);
        for same in [
            written.to_offset(offset!(+2)),
            written + Duration::MICROSECOND,
        ] {
            assert_eq!(compared("no-shows", Some(same)), Standing::AsKnown);
        }
        for edited_at in [written + Duration::SECOND, written - Duration::SECOND] {
            assert_eq!(compared("no-shows", Some(edited_at)), Standing::Edited);
        }
        assert_eq!(compared("no-shows", None), Standing::Edited);
        assert_eq!(compared("no-shows-2", Some(written)), Standing::Another);
        let never_heard = Known::of(&post("no-shows", None));
        let found = post("no-shows", None);
        assert_eq!(never_heard.compared_with(&found), Standing::Edited);
    }

    #[test]
    fn an_outcome_travels_with_its_post() {
        let gone = serde_json::to_value(Updated::Gone).expect("JSON");
        assert_eq!(gone, json!({ "outcome": "gone" }));
        let post = SavedPost {
            id: "7".to_owned(),
            url: None,
            slug: "no-shows".to_owned(),
            edited_at: Some(datetime!(2026-03-01 10:00 UTC)),
            status: PostStatus::Draft,
        };
        let written = json!({ "outcome": "changed-there", "post": {
            "id": "7", "url": null, "slug": "no-shows",
            "editedAt": "2026-03-01T10:00:00.000Z", "status": "draft",
        } });
        let changed = Updated::ChangedThere(post);
        assert_eq!(serde_json::to_value(&changed).expect("JSON"), written);
        let read: Updated = serde_json::from_value(written).expect("an outcome");
        assert_eq!(read, changed);
        let known = json!({ "slug": "no-shows" });
        let known: Known = serde_json::from_value(known).expect("a post without a time");
        assert_eq!(known.edited_at, None);
    }
}
