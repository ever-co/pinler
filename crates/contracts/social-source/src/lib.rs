// SPDX-License-Identifier: Apache-2.0
//! Public accounts observed through a connection. A page is one metered request.
//! A missing measurement stays absent. Zero means the source actually reported zero.

use ever_pinler_core::contract;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// The platform reports a private, restricted or missing profile.
pub const PROFILE_UNAVAILABLE: &str = "profile_unavailable";

/// The public network on which a handle is unique.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Network {
    /// X
    X,
    /// Instagram
    Instagram,
    /// TikTok
    Tiktok,
    /// YouTube
    Youtube,
    /// Facebook
    Facebook,
    /// LinkedIn
    Linkedin,
}

impl Network {
    /// Networks for which an observation is available.
    pub const ALL: [Self; 6] = [
        Self::X,
        Self::Instagram,
        Self::Tiktok,
        Self::Youtube,
        Self::Facebook,
        Self::Linkedin,
    ];

    /// Stable network identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Instagram => "instagram",
            Self::Tiktok => "tiktok",
            Self::Youtube => "youtube",
            Self::Facebook => "facebook",
            Self::Linkedin => "linkedin",
        }
    }

    /// Maximum estimated price of one request in millionths of a US dollar.
    /// The connection must refuse a higher price.
    pub const fn micros(self, kind: Kind) -> u32 {
        match (self, kind) {
            (Self::X, Kind::Replies) => 1_000,
            (Self::X, _) => 330,
            (Self::Linkedin, _) => 4_000,
            _ => 1_880,
        }
    }

    /// The public profile of a validated handle. LinkedIn members keep the in/ prefix.
    pub fn url(self, handle: &str) -> String {
        match self {
            Self::X => format!("https://x.com/{handle}"),
            Self::Instagram => format!("https://www.instagram.com/{handle}/"),
            Self::Tiktok => format!("https://www.tiktok.com/@{handle}"),
            Self::Youtube if Self::is_channel(handle) => {
                format!("https://www.youtube.com/channel/{handle}")
            }
            Self::Youtube => format!("https://www.youtube.com/@{handle}"),
            Self::Facebook if handle.bytes().all(|c| c.is_ascii_digit()) => {
                format!("https://www.facebook.com/profile.php?id={handle}")
            }
            Self::Facebook => format!("https://www.facebook.com/{handle}"),
            Self::Linkedin if handle.starts_with("in/") => {
                format!("https://www.linkedin.com/{handle}/")
            }
            Self::Linkedin => format!("https://www.linkedin.com/company/{handle}/"),
        }
    }

    /// Whether a YouTube account is addressed by channel id instead of handle.
    pub fn is_channel(handle: &str) -> bool {
        handle.len() == 24
            && handle.starts_with("UC")
            && handle
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    }
}

/// What the connection should retrieve.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The current profile, including the first posts for Instagram.
    Profile,
    /// One page of original posts.
    Posts,
    /// One page of replies to other accounts' threads on X.
    Replies,
}

/// A single request for public numbers. Credentials travel separately with the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadAsk {
    /// Which platform hosts the account.
    pub network: Network,
    /// Account without a leading @.
    pub handle: String,
    /// One resource at a time.
    pub kind: Kind,
    /// Opaque continuation from an earlier reading.
    pub cursor: Option<String>,
}

/// The public numbers of a single account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Profile {
    /// Public display name.
    pub name: Option<String>,
    /// Public image address.
    pub avatar: Option<String>,
    /// Followers or subscribers.
    pub followers: Option<i64>,
    /// Platform's lifetime post count, when available.
    pub post_count: Option<i64>,
}

/// A published post with the latest counts the source could see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Post {
    /// Stable identifier within the network.
    pub id: String,
    /// Public permalink.
    pub url: String,
    /// Caption, title or excerpt.
    pub text: String,
    /// Publication time in UTC.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub published: OffsetDateTime,
    /// Times viewed.
    pub views: Option<i64>,
    /// Likes or reactions.
    pub likes: Option<i64>,
    /// Replies received.
    pub comments: Option<i64>,
    /// Shares, including quotes on X.
    pub shares: Option<i64>,
}

impl Default for Post {
    fn default() -> Self {
        Self {
            id: String::new(),
            url: String::new(),
            text: String::new(),
            published: OffsetDateTime::UNIX_EPOCH,
            views: None,
            likes: None,
            comments: None,
            shares: None,
        }
    }
}

/// The account replying in someone else's conversation on X.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reply {
    /// Stable id of the reply.
    pub id: String,
    /// Root post id. Also exclude roots matching account posts on other pages.
    pub thread: String,
    /// When the reply was posted.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub published: OffsetDateTime,
}

/// The result of a single call, independent of how much history remains.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reading {
    /// Present on a profile read.
    pub profile: Option<Profile>,
    /// Original posts on this page.
    pub posts: Vec<Post>,
    /// Outgoing replies on this page.
    pub replies: Vec<Reply>,
    /// Next page for this kind, or for posts after an Instagram profile read.
    pub next: Option<String>,
}

contract! {
    /// Public statistics from a workspace connection.
    pub trait SocialSource = "social.source" @ 1, Connection {
        /// Make one paid observation. A lost answer must never be replayed automatically.
        fn read(ReadAsk) -> Reading as "read", resend Never;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ever_pinler_core::contract::{Contract, Resend};

    #[test]
    fn one_metered_read_never_replays() {
        let ops = <dyn SocialSource as Contract>::operations();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].resend, Resend::Never);
        for network in Network::ALL {
            assert_eq!(serde_json::json!(network), network.as_str());
            assert!(network.micros(Kind::Profile) > 0);
        }
    }

    #[test]
    fn profiles_distinguish_people_from_pages_and_handles_from_ids() {
        assert!(Network::Linkedin.url("in/editor").ends_with("/in/editor/"));
        assert!(
            Network::Linkedin
                .url("studio")
                .ends_with("/company/studio/")
        );
        assert!(
            Network::Facebook
                .url("12345")
                .ends_with("/profile.php?id=12345")
        );
        assert!(
            Network::Youtube
                .url("UCabcdefghijklmnopqrstuv")
                .contains("/channel/")
        );
        assert!(Network::Youtube.url("UCabc").ends_with("/@UCabc"));
    }
}
