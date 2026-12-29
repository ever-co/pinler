// SPDX-License-Identifier: Apache-2.0
//! Synthetic provider answers. Every HTTP request goes to a recorded client.

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_api::outbound::{Bytes, HttpAnswer, Redirects};
use ever_pinler_plugin_api::plugin::registration_problems;
use ever_pinler_plugin_api::testing::forms::both_forms;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_social_source_api::{Kind, Network, PROFILE_UNAVAILABLE};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};

use super::*;

fn host(client: Arc<Recorded>) -> HostHandle {
    HostHandle::builder(Treg.manifest().id, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([(TOKEN, "fictional-team")])
        .outbound(client)
        .build()
}

fn ask(network: Network, kind: Kind) -> ReadAsk {
    ReadAsk {
        network,
        kind,
        handle: "studio".into(),
        cursor: None,
    }
}

fn read(network: Network, kind: Kind, body: &Value) -> Reading {
    decode::reading(&ask(network, kind), body).expect("a valid reading")
}

#[tokio::test]
async fn the_registered_plugin_uses_one_guarded_call_in_both_forms() {
    assert_eq!(registration_problems(&Treg), Vec::<String>::new());
    let version = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("platform");
    assert_eq!(Treg.manifest().problems(&version), Vec::<String>::new());
    let restricted = HostHandle::builder(Treg.manifest().id, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([(TOKEN, "fictional-team")])
        .build();
    let denied = Treg.verify(restricted).await.expect_err("requires HTTP");
    assert_eq!(denied.code, "not_granted");
    assert!(denied.log.contains("net.http"));
    let exchanges = json!({"exchanges": [
        {
            "name": "connection",
            "request": {"method":"GET","url":"https://treg.to/usage/me"},
            "answer": {"json":{}}
        },
        {
            "name": "profile",
            "request": {
                "method": "GET",
                "url": "https://treg.to/call/getxapi.x.user.profile",
                "query": {"userName":"studio"},
                "headers": {"x-treg-token":"fictional-team","x-treg-route-max-cost":"0.000330"}
            },
            "answer": {"json":{"data":{"followers":37,"name":"Studio"}}}
        },
        {
            "name": "lost page",
            "request": {"method":"GET","url":"https://treg.to/call/getxapi.x.user.posts"},
            "answer": {"reason":"timed_out"}
        }
    ]});
    let client = Arc::new(Recorded::from_files(&[&exchanges.to_string()]));
    let connected = host(client.clone());
    assert_eq!(
        Treg.verify(connected.clone()).await,
        Ok(Verified::Works { note: None })
    );
    let mut registry = Registrar::default();
    Treg.register(&mut registry);
    let registration = &registry.into_registrations()[0];
    let provided = (registration.factory)(connected).expect("registration");
    let source = provided.get::<dyn SocialSource>().expect("social source");
    let call = call_in(&two_workspaces()[0]);
    for (_, service) in both_forms::<dyn SocialSource>(source) {
        let reading = service
            .read(&call, ask(Network::X, Kind::Profile))
            .await
            .expect("profile");
        assert_eq!(reading.profile.expect("profile").followers, Some(37));
        let lost = service
            .read(&call, ask(Network::X, Kind::Posts))
            .await
            .expect_err("lost answer");
        assert_eq!(lost.code, "outcome_unknown");
    }
    let requests = client.asked();
    assert_eq!(requests.len(), 5);
    for req in requests {
        assert_eq!(req.url.host_str(), Some("treg.to"));
        assert!(!req.url.as_str().contains("fictional-team"));
        assert_eq!(req.options.redirects, Redirects::Refuse);
        assert!(!req.options.private_network);
    }
}

#[test]
fn metered_pages_encode_query_values_without_allowing_a_different_host_or_operation() {
    let host = host(Arc::new(Recorded::default()));
    for network in Network::ALL {
        let mut page = ask(network, Kind::Posts);
        page.cursor = Some("2/a&url=https://other.test".into());
        let request = request::page(&host, &page).expect("request");
        assert_eq!(request.url.host_str(), Some("treg.to"));
        assert!(
            request
                .url
                .query_pairs()
                .any(|(_, v)| v.ends_with("&url=https://other.test"))
        );
        assert!(
            request
                .headers
                .iter()
                .any(|(name, _)| name == "x-treg-route-max-cost")
        );
        let replies = request::page(&host, &ask(network, Kind::Replies));
        assert_eq!(replies.is_ok(), network == Network::X);
        assert!(
            request::page(
                &host,
                &ReadAsk {
                    kind: Kind::Profile,
                    ..page
                }
            )
            .is_err()
        );
    }
}

#[test]
fn missing_and_invalid_profiles_do_not_look_like_zero_followers() {
    let profile = ask(Network::Instagram, Kind::Profile);
    for body in [
        json!({"status":404}),
        json!({"isPrivate":true}),
        json!({"data":{"user":{"is_private":true}}}),
    ] {
        assert_eq!(
            decode::reading(&profile, &body).expect_err("missing").code,
            PROFILE_UNAVAILABLE
        );
    }
    assert!(decode::reading(&profile, &json!({})).is_err());
    let posts = ask(Network::Youtube, Kind::Posts);
    let malformed = json!({"videos":[{"id":"clip"}], "continuationToken":"next"});
    assert!(decode::reading(&posts, &malformed).is_err());
    let reading = read(
        Network::Facebook,
        Kind::Profile,
        &json!({"followerCount":0}),
    );
    assert_eq!(reading.profile.expect("profile").followers, Some(0));
    let reading = read(
        Network::Tiktok,
        Kind::Profile,
        &json!({"user":{"nickname":"Studio"},"statsV2":{"followerCount":"31"}}),
    );
    assert_eq!(reading.profile.expect("profile").followers, Some(31));
}

#[test]
fn failures_expose_fixed_messages_and_only_retry_uncharged_service_errors() {
    let url = request::account(&host(Arc::new(Recorded::default())))
        .expect("usage")
        .url;
    for (status, kind) in [
        (401, Failure::Halt),
        (402, Failure::Halt),
        (403, Failure::Halt),
        (429, Failure::Halt),
        (500, Failure::Retry),
        (400, Failure::Permanent),
    ] {
        let error = request::failure(&HttpAnswer {
            status,
            url: url.clone(),
            body: Bytes(b"sensitive content".to_vec()),
            headers: vec![("retry-after".to_owned(), "120".to_owned())],
        });
        assert_eq!(error.kind, kind);
        assert!(!format!("{error:?}").contains("sensitive content"));
        if status == 429 {
            assert_eq!(error.wait_seconds, Some(120));
        }
    }
}

#[test]
fn x_counts_quotes_and_skips_reposts_and_replies() {
    let result = read(
        Network::X,
        Kind::Posts,
        &json!({
            "has_more":true, "next_cursor":"newer",
            "tweets":[
                {"id":"p1","createdAt":"Sun Mar 01 14:01:02 +0000 2026", "quoteCount":2,"retweetCount":3,"viewCount":"81"},
                {"id":"p2","createdAt":1_700_000_000,"retweeted_tweet":{"id":"a"}},
                {"id":"p3","createdAt":1_700_000_000,"isReply":true}
            ]
        }),
    );
    assert_eq!(result.posts.len(), 1);
    assert_eq!(result.posts[0].views, Some(81));
    assert_eq!(result.posts[0].shares, Some(5));
    assert_eq!(result.next.as_deref(), Some("newer"));
}

#[test]
fn outbound_replies_exclude_others_and_own_threads_even_when_the_root_comes_last() {
    let result = read(
        Network::X,
        Kind::Replies,
        &json!({"data":{"timeline":[
        {"author":{"screen_name":"Studio"},"tweet_id":"q","in_reply_to_status_id_str":"p","created_at":1_700_000_000,"conversation_id":"p"},
        {"author":{"screen_name":"jules"},"tweet_id":"r","in_reply_to_status_id_str":"a","created_at":1_700_000_000,"conversation_id":"a"},
        {"author":{"screen_name":"studio"},"tweet_id":"s","in_reply_to_status_id_str":"b","created_at":1_700_000_000,"conversation_id":"a"},
        {"author":{"screen_name":"studio"},"tweet_id":"p","created_at":1_700_000_000}
    ],"next_cursor":"more"}}),
    );
    assert_eq!(result.replies.len(), 1);
    assert_eq!(result.replies[0].id, "s");
    assert_eq!(result.next.as_deref(), Some("more"));
}

#[test]
fn instagram_preview_and_feed_address_the_same_post_and_keep_absent_counts() {
    let first = read(
        Network::Instagram,
        Kind::Profile,
        &json!({"data":{"user":{"full_name":"Studio",
        "edge_owner_to_timeline_media":{"page_info":{"has_next_page":true},
            "edges":[{"node":{"shortcode":"abc","taken_at_timestamp":1_700_000_000,"edge_liked_by":{"count":0}}}]}}}}),
    );
    let second = read(
        Network::Instagram,
        Kind::Posts,
        &json!({"items":[{"code":"abc","taken_at":1_700_000_000,"like_count":0}],
        "more_available":true,"next_max_id":"second"}),
    );
    assert_eq!(first.posts[0], second.posts[0]);
    assert_eq!(first.posts[0].likes, Some(0));
    assert_eq!(first.posts[0].views, None);
    assert_eq!(first.next.as_deref(), Some(request::PREVIEW));
    assert_eq!(second.next.as_deref(), Some("second"));
}

#[test]
fn video_metrics_keep_large_ids_and_never_treat_views_as_likes() {
    let short = read(
        Network::Tiktok,
        Kind::Posts,
        &json!({
            "aweme_list":[{"aweme_id":"9876543210123456789","statistics":{"play_count":51,"share_count":3},"create_time":1_700_000_000}],
            "has_more":1,"max_cursor":123
        }),
    );
    assert_eq!(short.posts[0].shares, Some(3));
    assert_eq!(short.posts[0].id, "9876543210123456789");
    assert_eq!(short.next.as_deref(), Some("123"));
    let channel = read(
        Network::Youtube,
        Kind::Profile,
        &json!({"subscriberCount":422,"videoCountText":"46 videos"}),
    );
    assert_eq!(channel.profile.expect("channel").post_count, Some(46));
    let video = read(
        Network::Youtube,
        Kind::Posts,
        &json!({
            "videos":[{"id":"demo","publishedTime":"2026-03-01T04:05:06Z","viewCountText":"1,280 views"}],"continuationToken":"next"
        }),
    );
    assert_eq!(video.posts[0].views, Some(1280));
    assert_eq!(video.posts[0].likes, None);
    assert_eq!(video.next.as_deref(), Some("next"));
}

#[test]
fn facebook_post_urls_stay_on_the_network() {
    let result = read(
        Network::Facebook,
        Kind::Posts,
        &json!({"posts":[
        {"id":"post1","permalink":"https://www.facebook.com/studio/posts/post1","reactionCount":21,"publishTime":1_700_000_000},
        {"id":"post2","url":"https://facebook.com.invalid.test/","publishTime":1_700_000_000}
    ],"cursor":"next"}),
    );
    assert_eq!(result.posts.len(), 1);
    assert_eq!(result.posts[0].likes, Some(21));
    assert_eq!(result.next.as_deref(), Some("next"));
}

#[test]
fn linkedin_people_and_pages_use_distinct_queries_and_pagination() {
    let host = host(Arc::new(Recorded::default()));
    let person = ReadAsk {
        handle: "in/editor".into(),
        ..ask(Network::Linkedin, Kind::Profile)
    };
    let get = request::page(&host, &person).expect("person");
    assert!(get.url.path().ends_with(".user.profile.main"));
    assert!(
        get.url
            .query_pairs()
            .any(|(k, v)| k == "main" && v == "true")
    );
    let profile = decode::reading(
        &person,
        &json!({"element":{"firstName":"Sam","lastName":"River"}}),
    )
    .expect("profile");
    assert_eq!(
        profile.profile.expect("person").name.as_deref(),
        Some("Sam River")
    );
    let feed = read(
        Network::Linkedin,
        Kind::Posts,
        &json!({"elements":[
        {"id":"p","linkedinUrl":"https://www.linkedin.com/posts/studio_a","postedAt":{"date":"2026-03-01T04:05:06.001Z"},"engagement":{"likes":5,"comments":1}}
    ], "pagination":{"pageNumber":1,"paginationToken":"ab/c"}}),
    );
    assert_eq!(feed.posts[0].comments, Some(1));
    let posts = ReadAsk {
        cursor: feed.next,
        ..ask(Network::Linkedin, Kind::Posts)
    };
    let get = request::page(&host, &posts).expect("company");
    assert!(get.url.path().ends_with(".company.posts"));
    assert!(
        get.url
            .query_pairs()
            .any(|(k, v)| k == "paginationToken" && v == "ab/c")
    );
    assert!(get.url.query_pairs().any(|(k, v)| k == "page" && v == "2"));
}
