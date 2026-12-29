// SPDX-License-Identifier: Apache-2.0
//! Interpret each source's original response. Unknown values stay absent across the contract.

mod activity;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_social_source_api::{
    Kind, Network, PROFILE_UNAVAILABLE, Profile, ReadAsk, Reading,
};
use serde_json::Value;
use url::Url;

use crate::{invalid_response, request};

pub(super) fn missing(ask: &ReadAsk) -> Answer<Reading> {
    // The X posts endpoint also answers 404 for an account which has never posted.
    if ask.network == Network::X && ask.kind == Kind::Posts {
        return Ok(Reading::default());
    }
    if ask.kind != Kind::Profile {
        return Err(invalid_response());
    }
    Err(
        CallError::permanent(PROFILE_UNAVAILABLE, "no public profile")
            .person("This profile is private or unavailable. Check the handle."),
    )
}

pub(super) fn reading(ask: &ReadAsk, body: &Value) -> Answer<Reading> {
    let status = count(&body["status"]);
    if body["error"] == "not_found"
        || status == Some(404)
        || [
            "/isPrivate",
            "/data/user/is_private",
            "/data/protected",
            "/user/privateAccount",
        ]
        .iter()
        .any(|key| body.pointer(key) == Some(&Value::Bool(true)))
    {
        return missing(ask);
    }
    if body["success"] == false || status.is_some_and(|s| s >= 400) {
        return Err(invalid_response());
    }

    let mut reading = match ask.kind {
        Kind::Profile => profile(ask, body)?,
        Kind::Posts => activity::posts(ask, body)?,
        Kind::Replies => activity::replies(ask, body)?,
    };
    reading.next = reading
        .next
        .filter(|s| Some(s) != ask.cursor.as_ref() && s.len() <= 8192);
    Ok(reading)
}

fn text(input: &Value) -> Option<&str> {
    let value = input.as_str()?.trim();
    (!value.is_empty() && !value.contains('\0')).then_some(value)
}

fn first<'a>(input: &'a Value, paths: &[&str]) -> Option<&'a str> {
    paths.iter().find_map(|s| text(input.pointer(s)?))
}

fn count(value: &Value) -> Option<i64> {
    let n = value.as_i64().or_else(|| text(value)?.parse().ok())?;
    // Keep aggregation safe even with a malformed upstream number.
    (0..=1_000_000_000_000_000).contains(&n).then_some(n)
}

fn id(value: &Value) -> Option<String> {
    if let Some(n) = value.as_u64() {
        return Some(n.to_string());
    }
    let id = text(value)?;
    (id.len() <= 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':')))
    .then(|| id.to_owned())
}

fn cursor(value: &Value) -> Option<String> {
    value
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| text(value).map(str::to_owned))
}

fn public_link(value: &str, domain: Option<&str>) -> Option<String> {
    if value.len() > 4096 {
        return None;
    }
    let url = Url::parse(value).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let host = url.host_str()?;
    if let Some(domain) = domain
        && host != domain
        && !host.ends_with(&format!(".{domain}"))
    {
        return None;
    }
    Some(url.into())
}

fn profile(ask: &ReadAsk, body: &Value) -> Answer<Reading> {
    let mut reading = Reading::default();
    let (name, image, followers, post_count) = match ask.network {
        Network::X => {
            let user = &body["data"];
            (
                text(&user["name"]),
                text(&user["profilePicture"]),
                count(&user["followers"]),
                count(&user["statusesCount"]),
            )
        }
        Network::Facebook => (
            text(&body["name"]),
            first(body, &["/profilePicLarge", "/profilePicMedium"]),
            count(&body["followerCount"]),
            None,
        ),
        Network::Instagram => {
            let user = &body["data"]["user"];
            let media = &user["edge_owner_to_timeline_media"];
            if let Some(rows) = media["edges"].as_array() {
                reading.posts = rows
                    .iter()
                    .filter_map(|row| activity::instagram(&row["node"]))
                    .collect();
            }
            if media["page_info"]["has_next_page"] == true {
                reading.next = Some(request::PREVIEW.to_owned());
            }
            (
                first(user, &["/full_name", "/username"]),
                first(user, &["/profile_pic_url", "/profile_pic_url_hd"]),
                count(&user["edge_followed_by"]["count"]),
                count(&media["count"]),
            )
        }
        Network::Tiktok => {
            let stats = body
                .get("stats")
                .filter(|v| v.is_object())
                .unwrap_or(&body["statsV2"]);
            (
                text(&body["user"]["nickname"]),
                first(body, &["/user/avatarMedium", "/user/avatarThumb"]),
                count(&stats["followerCount"]),
                count(&stats["videoCount"]),
            )
        }
        Network::Youtube => {
            let image = body["avatar"]["image"]["sources"]
                .as_array()
                .and_then(|a| a.last())
                .and_then(|s| text(&s["url"]));
            (
                text(&body["name"]),
                image,
                count(&body["subscriberCount"]),
                described_count(&body["videoCountText"]),
            )
        }
        Network::Linkedin => {
            let user = &body["element"];
            (
                text(&user["name"]),
                first(user, &["/logo", "/photo"]),
                count(&user["followerCount"]),
                None,
            )
        }
    };
    let name = name.map(str::to_owned).or_else(|| {
        if ask.network != Network::Linkedin {
            return None;
        }
        let user = &body["element"];
        let name = [text(&user["firstName"]), text(&user["lastName"])]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        (!name.is_empty()).then_some(name)
    });
    if name.is_none() && followers.is_none() {
        return Err(invalid_response());
    }
    reading.profile = Some(Profile {
        name: name.map(|n| n.chars().take(256).collect()),
        avatar: image.and_then(|url| public_link(url, None)),
        followers,
        post_count,
    });
    Ok(reading)
}

fn described_count(value: &Value) -> Option<i64> {
    let value = text(value)?.split_whitespace().next()?.replace(',', "");
    count(&Value::String(value))
}
