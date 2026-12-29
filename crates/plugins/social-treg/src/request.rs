// SPDX-License-Identifier: Apache-2.0
//! Only fixed GET endpoints can receive the team token. Cursors and handles are query values.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method, Redirects};
use ever_pinler_social_source_api::{Kind, Network, ReadAsk};
use url::Url;

use crate::{HOST, REJECTED, TOKEN};

pub(super) fn token(host: &HostHandle) -> Answer<&str> {
    let value = host.secret(TOKEN)?.reveal().trim();
    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(CallError::halt("invalid_token", "invalid token format").person(REJECTED));
    }
    Ok(value)
}

fn address(path: &str) -> Answer<Url> {
    Url::parse(&format!("https://{HOST}/{path}"))
        .map_err(|_| CallError::halt("invalid_endpoint", "invalid social endpoint"))
}

fn get(host: &HostHandle, url: Url) -> Answer<HttpRequest> {
    let options = CallOptions {
        timeout_ms: 45_000,
        max_bytes: 12 * 1024 * 1024,
        redirects: Redirects::Refuse,
        web_ports_only: true,
        ..CallOptions::default()
    };
    Ok(HttpRequest::new(Method::Get, url)
        .header("x-treg-token", token(host)?)
        .header("accept", "application/json")
        .options(options))
}

pub(super) fn account(host: &HostHandle) -> Answer<HttpRequest> {
    get(host, address("usage/me")?)
}

fn invalid() -> CallError {
    CallError::permanent("invalid_social_request", "unsupported account or cursor")
}

fn endpoint(ask: &ReadAsk) -> Answer<&'static str> {
    let person = ask.handle.starts_with("in/");
    Ok(match (ask.network, ask.kind) {
        (Network::X, Kind::Profile) => "getxapi.x.user.profile",
        (Network::X, Kind::Posts) => "getxapi.x.user.posts",
        (Network::X, Kind::Replies) => "tikhub.twitter-web-fetch-user-tweet-replies",
        (_, Kind::Replies) => return Err(invalid()),
        (Network::Instagram, Kind::Profile) => "scrapecreators/v1/instagram/profile",
        (Network::Instagram, Kind::Posts) => "scrapecreators/v2/instagram/user/posts",
        (Network::Tiktok, Kind::Profile) => "scrapecreators/v1/tiktok/profile",
        (Network::Tiktok, Kind::Posts) => "scrapecreators/v3/tiktok/profile/videos",
        (Network::Youtube, Kind::Profile) => "scrapecreators/v1/youtube/channel",
        (Network::Youtube, Kind::Posts) => "scrapecreators/v1/youtube/channel-videos",
        (Network::Facebook, Kind::Profile) => "scrapecreators/v1/facebook/profile",
        (Network::Facebook, Kind::Posts) => "scrapecreators/v1/facebook/profile/posts",
        (Network::Linkedin, Kind::Profile) if person => "harvestapi.linkedin.user.profile.main",
        (Network::Linkedin, Kind::Profile) => "harvestapi.linkedin.company.profile",
        (Network::Linkedin, Kind::Posts) if person => "harvestapi.linkedin.user.posts",
        (Network::Linkedin, Kind::Posts) => "harvestapi.linkedin.company.posts",
    })
}

pub(super) fn page(host: &HostHandle, ask: &ReadAsk) -> Answer<HttpRequest> {
    if ask.handle.is_empty() || ask.handle.len() > 512 || ask.handle.chars().any(char::is_control) {
        return Err(invalid());
    }
    let mut url = address(&format!("call/{}", endpoint(ask)?))?;
    let profile = ask.network.url(&ask.handle);
    let account = if ask.handle.starts_with("in/") {
        "profile"
    } else {
        "company"
    };
    let (param, value) = match ask.network {
        Network::X if ask.kind == Kind::Replies => ("screen_name", ask.handle.as_str()),
        Network::X => ("userName", ask.handle.as_str()),
        Network::Youtube if Network::is_channel(&ask.handle) => ("channelId", ask.handle.as_str()),
        Network::Youtube | Network::Tiktok | Network::Instagram => ("handle", ask.handle.as_str()),
        Network::Linkedin if ask.kind == Kind::Posts => (account, profile.as_str()),
        Network::Facebook | Network::Linkedin => ("url", profile.as_str()),
    };
    url.query_pairs_mut().append_pair(param, value);
    let option = match (ask.network, ask.kind) {
        (Network::Tiktok, Kind::Posts) => Some(("trim", "true")),
        (Network::Youtube, Kind::Posts) => Some(("sort", "latest")),
        (Network::Linkedin, Kind::Profile) if account == "profile" => Some(("main", "true")),
        _ => None,
    };
    if let Some((key, value)) = option {
        url.query_pairs_mut().append_pair(key, value);
    }
    if let Some(cursor) = &ask.cursor {
        if ask.kind == Kind::Profile || cursor.len() > 8192 || cursor.is_empty() {
            return Err(invalid());
        }
        continuation(&mut url, ask.network, cursor)?;
    }
    let ceiling = format!("0.{:06}", ask.network.micros(ask.kind));
    Ok(get(host, url)?.header("x-treg-route-max-cost", ceiling))
}

/// An Instagram profile includes a preview. Its separate posts endpoint starts at page one.
pub(super) const PREVIEW: &str = "preview";

fn continuation(url: &mut Url, network: Network, cursor: &str) -> Answer<()> {
    let mut query = url.query_pairs_mut();
    let param = match network {
        Network::X | Network::Facebook => "cursor",
        Network::Tiktok => "max_cursor",
        Network::Instagram if cursor == PREVIEW => return Ok(()),
        Network::Instagram => "next_max_id",
        Network::Youtube => "continuationToken",
        Network::Linkedin => {
            let (page, token) = cursor.split_once('/').ok_or_else(invalid)?;
            if page.parse::<u32>().ok().is_none_or(|n| n < 2) {
                return Err(invalid());
            }
            query.append_pair("page", page);
            if !token.is_empty() {
                query.append_pair("paginationToken", token);
            }
            return Ok(());
        }
    };
    query.append_pair(param, cursor);
    Ok(())
}

pub(super) fn failure(answer: &HttpAnswer) -> CallError {
    // Refusals can echo request data. Only the status and fixed messages may leave the plugin.
    let log = format!("social endpoint answered {}", answer.status);
    match answer.status {
        401 | 403 => CallError::halt("account_refused", log).person(REJECTED),
        402 if answer.header("x-treg-error-code") == Some("route_max_cost") => {
            CallError::halt("price_changed", log).person("This request exceeds the price limit.")
        }
        402 => CallError::halt("no_balance", log).person("Check the balance of your Treg account."),
        404 => CallError::halt("route_missing", log).person("This data source is unavailable."),
        429 => {
            let wait = answer
                .header("retry-after")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(60);
            CallError::halt("rate_limited", log)
                .wait(wait.clamp(1, 86_400))
                .person("The service has reached its request limit. Try again later.")
        }
        500..=599 => CallError::retry("social_source_busy", log),
        _ => CallError::permanent("request_refused", log)
            .person("The service could not read this account."),
    }
}
