// SPDX-License-Identifier: Apache-2.0
//! Map platform records onto the public metrics a marketer can compare.

use std::collections::BTreeSet;

use ever_pinler_core::contract::Answer;
use ever_pinler_social_source_api::{Network, Post, ReadAsk, Reading, Reply};
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;

use super::{count, cursor, described_count, first, id, public_link, text};
use crate::invalid_response;

fn timestamp(value: &Value) -> Option<OffsetDateTime> {
    if let Some(number) = count(value) {
        let seconds = if number > 100_000_000_000 {
            number / 1_000
        } else {
            number
        };
        return OffsetDateTime::from_unix_timestamp(seconds).ok();
    }
    let raw = text(value)?;
    let twitter = format_description!(
        "[weekday repr:short] [month repr:short] [day] [hour]:[minute]:[second] [offset_hour sign:mandatory][offset_minute] [year]"
    );
    OffsetDateTime::parse(raw, &Rfc3339)
        .or_else(|_| OffsetDateTime::parse(raw, twitter))
        .ok()
        .map(|date| date.to_offset(time::UtcOffset::UTC))
}

fn caption(input: &Value) -> String {
    text(input)
        .unwrap_or_default()
        .chars()
        .take(4_000)
        .collect()
}

fn more(input: &Value) -> bool {
    input == true || input == 1 || input == "1"
}

fn next_page(network: Network, body: &Value) -> Option<String> {
    match network {
        Network::X if more(&body["has_more"]) => cursor(&body["next_cursor"]),
        Network::Tiktok if more(&body["has_more"]) => cursor(&body["max_cursor"]),
        Network::Instagram if more(&body["more_available"]) => cursor(&body["next_max_id"]),
        Network::Youtube => cursor(&body["continuationToken"]),
        Network::Facebook => cursor(&body["cursor"]),
        Network::Linkedin => {
            let page = &body["pagination"];
            let number = count(&page["pageNumber"]).unwrap_or(1) + 1;
            let token = text(&page["paginationToken"]).unwrap_or_default();
            Some(format!("{number}/{token}"))
        }
        _ => None,
    }
}

pub(super) fn posts(ask: &ReadAsk, body: &Value) -> Answer<Reading> {
    let list = match ask.network {
        Network::X => &body["tweets"],
        Network::Instagram => &body["items"],
        Network::Tiktok => body
            .get("aweme_list")
            .filter(|v| v.is_array())
            .unwrap_or(&body["videos"]),
        Network::Youtube => &body["videos"],
        Network::Facebook => &body["posts"],
        Network::Linkedin => &body["elements"],
    };
    let items = list.as_array().ok_or_else(invalid_response)?;
    let mut posts = Vec::new();
    let mut skipped = false;
    for row in items {
        if ask.network == Network::X
            && (row["isReply"] == true || row["retweeted_tweet"].is_object())
        {
            continue;
        }
        if ask.network == Network::Linkedin
            && !row["repostedBy"].is_null()
            && row["repostedBy"] != false
        {
            continue;
        }
        let post = match ask.network {
            Network::X => tweet(row, &ask.handle),
            Network::Instagram => instagram(row),
            Network::Tiktok => tiktok(row, &ask.handle),
            Network::Youtube => youtube(row),
            Network::Facebook => facebook(row),
            Network::Linkedin => linkedin(row),
        };
        if let Some(post) = post {
            posts.push(post);
        } else {
            skipped = true;
        }
    }
    // A changed wire format must not look like a quiet week or trigger more paid pages.
    if skipped && posts.is_empty() {
        return Err(invalid_response());
    }
    let next = if items.is_empty() {
        None
    } else {
        next_page(ask.network, body)
    };
    Ok(Reading {
        posts,
        next,
        ..Reading::default()
    })
}

fn tweet(row: &Value, handle: &str) -> Option<Post> {
    let id = id(&row["id"])?;
    let shares = match (count(&row["retweetCount"]), count(&row["quoteCount"])) {
        (Some(a), Some(b)) => Some(a + b),
        (a, b) => a.or(b),
    };
    Some(Post {
        url: format!("https://x.com/{handle}/status/{id}"),
        id,
        published: timestamp(&row["createdAt"])?,
        text: caption(&row["text"]),
        likes: count(&row["likeCount"]),
        comments: count(&row["replyCount"]),
        views: count(&row["viewCount"]),
        shares,
    })
}

pub(super) fn instagram(row: &Value) -> Option<Post> {
    // The preview on the profile and the paged feed share a shortcode but use different field names.
    let id = id(&row["shortcode"]).or_else(|| id(&row["code"]))?;
    let caption_value = row
        .pointer("/edge_media_to_caption/edges/0/node/text")
        .unwrap_or(&row["caption"]["text"]);
    Some(Post {
        url: format!("https://www.instagram.com/p/{id}/"),
        id,
        published: timestamp(&row["taken_at_timestamp"]).or_else(|| timestamp(&row["taken_at"]))?,
        text: caption(caption_value),
        views: [
            "video_play_count",
            "video_view_count",
            "ig_play_count",
            "play_count",
        ]
        .iter()
        .find_map(|k| count(&row[*k])),
        likes: count(&row["like_count"])
            .or_else(|| count(&row["edge_liked_by"]["count"]))
            .or_else(|| count(&row["edge_media_preview_like"]["count"])),
        comments: count(&row["comment_count"])
            .or_else(|| count(&row["edge_media_to_comment"]["count"])),
        shares: None,
    })
}

fn tiktok(row: &Value, handle: &str) -> Option<Post> {
    let id = ["aweme_id", "id_str", "id"]
        .iter()
        .find_map(|key| id(&row[*key]))?;
    let metric = |key: &str, fallback: &str| {
        count(&row["statistics"][key]).or_else(|| count(&row["stats"][fallback]))
    };
    Some(Post {
        url: format!("https://www.tiktok.com/@{handle}/video/{id}"),
        id,
        published: timestamp(&row["create_time"]).or_else(|| timestamp(&row["createTime"]))?,
        text: caption(&row["desc"]),
        views: metric("play_count", "playCount"),
        likes: metric("digg_count", "diggCount"),
        comments: metric("comment_count", "commentCount"),
        shares: metric("share_count", "shareCount"),
    })
}

fn youtube(row: &Value) -> Option<Post> {
    let id = id(&row["id"])?;
    Some(Post {
        url: format!("https://www.youtube.com/watch?v={id}"),
        id,
        published: timestamp(&row["publishedTime"])?,
        text: caption(&row["title"]),
        views: count(&row["viewCountInt"]).or_else(|| described_count(&row["viewCountText"])),
        likes: count(&row["likeCountInt"]).or_else(|| count(&row["likeCount"])),
        comments: count(&row["commentCountInt"]).or_else(|| count(&row["commentCount"])),
        shares: None,
    })
}

fn facebook(row: &Value) -> Option<Post> {
    Some(Post {
        id: id(&row["id"])?,
        url: public_link(first(row, &["/permalink", "/url"])?, Some("facebook.com"))?,
        published: timestamp(&row["publishTime"])?,
        text: caption(&row["text"]),
        views: count(&row["videoViewCount"]),
        likes: count(&row["reactionCount"]),
        comments: count(&row["commentCount"]),
        shares: count(&row["shareCount"]),
    })
}

fn linkedin(row: &Value) -> Option<Post> {
    let stats = &row["engagement"];
    Some(Post {
        id: id(&row["id"])?,
        url: public_link(text(&row["linkedinUrl"])?, Some("linkedin.com"))?,
        published: timestamp(&row["postedAt"]["date"])?,
        text: caption(&row["content"]),
        views: None,
        likes: count(&stats["likes"]),
        comments: count(&stats["comments"]),
        shares: count(&stats["shares"]),
    })
}

pub(super) fn replies(ask: &ReadAsk, body: &Value) -> Answer<Reading> {
    let page = &body["data"];
    let rows = page["timeline"].as_array().ok_or_else(invalid_response)?;
    let mut roots = BTreeSet::new();
    let mut replies = Vec::new();
    for row in rows {
        if !text(&row["author"]["screen_name"]).is_some_and(|s| s.eq_ignore_ascii_case(&ask.handle))
        {
            continue;
        }
        let Some(key) = id(&row["tweet_id"]) else {
            continue;
        };
        if id(&row["in_reply_to_status_id_str"]).is_none() {
            roots.insert(key);
        } else if let (Some(thread), Some(published)) =
            (id(&row["conversation_id"]), timestamp(&row["created_at"]))
        {
            replies.push(Reply {
                id: key,
                thread,
                published,
            });
        }
    }
    replies.retain(|reply| !roots.contains(&reply.thread));
    let next = if rows.is_empty() {
        None
    } else {
        cursor(&page["next_cursor"])
    };
    Ok(Reading {
        replies,
        next,
        ..Reading::default()
    })
}
