// SPDX-License-Identifier: Apache-2.0
//! The plugin over a made-up Ghost site: the suite of its contract, and the requests of the first release.
#![expect(
    clippy::expect_used,
    reason = "a test stops at a request it does not know"
)]

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_cms_wire::testing::{MadeUpSite, SITE, SiteBench, host, replay, target};
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_plugin_api::host::Credentials;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_cms_ghost::Ghost;
use ever_pinler_publish_target_api::testing::conformance::{self, SignedIn};
use ever_pinler_publish_target_api::testing::{COVER_URL, Posts, StoredPost, a_cover, a_post};
use ever_pinler_publish_target_api::{NewPost, Post, PostId, PostStatus, SignIn, VideoForm};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};

const RECORDING: &str = include_str!("../../../../tests/golden/content-cms/ghost.json");
const ID: &str = "0123456789abcdef01234567";
const OTHER_ID: &str = "76543210fedcba9876543210";
const SECRET: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn account(signed_in: SignedIn) -> Option<Credentials> {
    let key = match signed_in {
        SignedIn::Works => format!("{ID}:{SECRET}"),
        SignedIn::Refused => format!("{OTHER_ID}:{SECRET}"),
        SignedIn::Incomplete => format!("{ID}-{SECRET}"),
        SignedIn::Nobody => return None,
    };
    Some(Credentials::from([("site", SITE), ("key", key.as_str())]))
}

/// A Ghost site in memory.
#[derive(Default)]
struct MadeUp(Posts);

fn edited_at(stored: &StoredPost) -> String {
    ever_pinler_core::moment::text(stored.edited_at).expect("a moment")
}

/// The post as Ghost answers it.
fn one(stored: &StoredPost) -> Value {
    let slug = &stored.post.slug;
    let status = match stored.status {
        PostStatus::Publish => "published",
        PostStatus::Draft => "draft",
    };
    json!({ "posts": [{
        "id": stored.id,
        "url": format!("{SITE}/{slug}/"),
        "slug": slug,
        "status": status,
        "updated_at": edited_at(stored),
    }] })
}

fn put(stored: &mut StoredPost, sent: &Value) {
    for (member, value) in sent.as_object().expect("an object") {
        let value = value.as_str().expect("a text").to_owned();
        match member.as_str() {
            "title" => stored.post.title = value,
            "html" => stored.post.html = value,
            "slug" => stored.post.slug = value,
            "custom_excerpt" => stored.post.excerpt = value,
            "status" if value == "draft" => stored.status = PostStatus::Draft,
            "status" => {
                assert_eq!(value, "published");
                stored.status = PostStatus::Publish;
            }
            "feature_image" => assert_eq!(value, COVER_URL),
            "feature_image_alt" => stored.post.cover = Some(a_cover(&value)),
            "meta_description" | "feature_image_caption" => assert_ne!(value, ""),
            other => assert_eq!(other, "updated_at", "Ghost knows no such member"),
        }
    }
}

/// What Ghost says of a post that is not there.
fn no_such_post() -> Value {
    json!({ "errors": [{ "message": "Post not found.", "type": "NotFoundError" }] })
}

fn saying(message: &str) -> Value {
    json!({ "errors": [{ "message": message, "type": "MadeUp" }] })
}

/// The post, or that there is none.
fn found(stored: Option<&StoredPost>) -> (u16, Value) {
    match stored {
        Some(stored) => (200, one(stored)),
        None => (404, no_such_post()),
    }
}

impl MadeUp {
    fn change(&mut self, id: &str, sent: &Value) -> (u16, Value) {
        let known = self.0.with_id(id).map(edited_at);
        if known.is_some_and(|known| sent["updated_at"] != known) {
            return (409, saying("Somebody else edited it."));
        }
        found(self.0.edit(id, |stored| put(stored, sent)).as_ref())
    }
}

impl MadeUpSite for MadeUp {
    fn knows(&self, request: &HttpRequest) -> bool {
        let mut headers = request.headers.iter();
        let signed = headers.find(|(name, _)| name == "authorization");
        let token = signed.and_then(|(_, value)| value.strip_prefix("Ghost "));
        let parts: Vec<&str> = token.expect("a token").split('.').collect();
        let read = |part: &str| -> Value {
            let bytes = URL_SAFE_NO_PAD.decode(part).expect("base64");
            serde_json::from_slice(&bytes).expect("JSON")
        };
        let now = TEST_NOW.unix_timestamp();
        let wanted = json!({ "iat": now, "exp": now + 300, "aud": "/admin/" });
        assert_eq!(read(parts[1]), wanted, "a token for five minutes");
        assert_eq!(parts.len(), 3);
        read(parts[0])["kid"] == ID
    }

    fn sign_in(&self) -> Vec<String> {
        vec![SECRET.to_owned(), format!("{ID}:{SECRET}")]
    }

    fn answer(&mut self, request: &HttpRequest, path: &str) -> (u16, Value) {
        let path = path
            .strip_prefix("/ghost/api/admin/")
            .expect("the Admin API");
        let sent = || -> Value {
            assert_eq!(request.method == Method::Get, request.body.0.is_empty());
            let body: Value = serde_json::from_slice(&request.body.0).expect("JSON");
            body["posts"][0].clone()
        };
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let members = Some("fields=id,url,slug,status,updated_at");
        match (request.method, parts.as_slice()) {
            (Method::Get, ["site"]) => (200, json!({ "site": { "title": "Salon notes" } })),
            (Method::Get, ["posts"]) => (200, json!({ "posts": [] })),
            (Method::Get, ["posts", "slug", slug]) => {
                assert_eq!(request.url.query(), members);
                found(self.0.at(slug))
            }
            (Method::Get, ["posts", id]) => {
                assert_eq!(request.url.query(), members);
                found(self.0.with_id(id))
            }
            (Method::Post, ["posts"]) => {
                assert_eq!(request.url.query(), Some("source=html"));
                let post = Post {
                    cover: None,
                    ..a_post("")
                };
                let id = self.0.add(post, PostStatus::Draft).id;
                let made = self.0.edit(&id, |stored| put(stored, &sent()));
                (201, one(&made.expect("the new post")))
            }
            (Method::Put, ["posts", id]) => self.change(id, &sent()),
            _ => (404, saying("Resource not found.")),
        }
    }

    fn saying(&self, message: &str) -> Value {
        saying(message)
    }

    fn posts(&mut self) -> &mut Posts {
        &mut self.0
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_target() {
    let bench = SiteBench::new(Ghost, MadeUp::default(), account, &[SECRET]);
    conformance::target(&bench).await;
}

/// Each call of the old client gets the same answers here: the same requests follow, byte for byte, each with the
/// token it had, and the same sentence with the same retry flag.
#[tokio::test]
async fn it_asks_and_says_what_the_first_release_did() {
    assert_eq!(replay(&Ghost, RECORDING).await, 117);
}

fn context() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

#[test]
fn its_manifest_registers_what_it_provides() {
    assert_eq!(registration_problems(&Ghost), Vec::<String>::new());
    assert_eq!(Ghost.manifest().saved_id(), "ghost");
}

#[tokio::test]
async fn it_shows_nothing_of_the_key_and_takes_video_players() {
    let nothing = Arc::new(Recorded::default());
    let host = host(&Ghost, account(SignedIn::Works), false, nothing);
    let target = target(&Ghost, host);
    let login = target.sign_in(&context(), Nothing {}).await;
    assert_eq!(login, Ok(SignIn::default()));
    let about = target.about(&context(), Nothing {}).await.expect("about");
    assert_eq!(about.name, "Ghost");
    assert_eq!(about.videos, VideoForm::Player);
    assert_eq!(
        about.sign_in,
        "Paste the Admin API key of a Ghost custom integration: two parts joined by a colon."
    );
}

/// The site tells its title to anybody. Only the posts show whether the key works.
#[tokio::test]
async fn a_check_of_the_account_asks_for_what_only_the_key_opens() {
    let check = |site: Value, posts: Value| async move {
        let exchanges = json!({ "exchanges": [
            { "name": "site", "request": { "url": "/news/ghost/api/admin/site/" }, "answer": site },
            { "name": "posts", "request": { "url": "/news/ghost/api/admin/posts/" }, "answer": posts },
        ] });
        let web = Arc::new(Recorded::from_files(&[&exchanges.to_string()]));
        Ghost
            .verify(host(&Ghost, account(SignedIn::Works), false, web))
            .await
    };
    let title = || json!({ "json": { "site": { "title": "Salon notes" } } });
    let posts = json!({ "json": { "posts": [] } });
    let note = format!("Pinler can publish to {SITE} as Salon notes.");
    let works = Verified::Works { note: Some(note) };
    assert_eq!(check(title(), posts.clone()).await, Ok(works));
    let refused = |sentence: &str| {
        let sentence = sentence.to_owned();
        Ok(Verified::Refused { sentence })
    };
    let sentence = "Ghost refused the saved credentials. Replace them on the connection, then send this again.";
    let unknown = json!({ "status": 401, "json": {} });
    assert_eq!(check(title(), unknown).await, refused(sentence));
    let sentence = "Pinler found no Ghost Admin API at this address.";
    let page = json!({ "text": "<h1>Welcome</h1>" });
    assert_eq!(check(page, posts.clone()).await, refused(sentence));
    let busy = json!({ "status": 503, "json": {} });
    assert!(check(busy, posts).await.is_err(), "ask again later");
}

/// A post that went out as a letter was read by people. One that waits for its day was not.
#[tokio::test]
async fn a_post_that_was_sent_is_live() {
    for (status, is) in [
        ("published", PostStatus::Publish),
        ("sent", PostStatus::Publish),
        ("scheduled", PostStatus::Draft),
        ("draft", PostStatus::Draft),
    ] {
        let row = json!({
            "id": "id0", "slug": "no-shows", "status": status, "updated_at": "2026-03-01T10:00:00.000Z",
        });
        let exchange = json!({
            "name": "the post",
            "request": { "method": "GET", "url": "/news/ghost/api/admin/posts/id0/" },
            "answer": { "json": { "posts": [row] } },
        });
        let file = json!({ "exchanges": [exchange] }).to_string();
        let web = Arc::new(Recorded::from_files(&[&file]));
        let host = host(&Ghost, account(SignedIn::Works), false, web);
        let id = "id0".to_owned();
        let target = target(&Ghost, host);
        let found = target.find_by_id(&context(), PostId { id }).await;
        let found = found.expect("an answer").expect("a post");
        assert_eq!(found.status, is, "{status}");
    }
}

/// Ghost refuses longer texts. A cut never leaves half a character, which no JSON can hold.
#[tokio::test]
async fn long_texts_are_cut_between_characters() {
    let exchange = json!({
        "name": "a new post",
        "request": { "method": "POST", "url": "/news/ghost/api/admin/posts/" },
        "answer": { "status": 201, "json": { "posts": [{ "id": "id0", "slug": "no-shows" }] } },
    });
    let file = json!({ "exchanges": [exchange] }).to_string();
    let web = Arc::new(Recorded::from_files(&[&file]));
    let host = host(
        &Ghost,
        account(SignedIn::Works),
        false,
        Arc::clone(&web) as _,
    );
    let mut post = a_post("no-shows");
    post.excerpt = format!("{}😀{}", "e".repeat(299), "f".repeat(300));
    post.cover = Some(a_cover(&format!("{}😀", "b".repeat(190))));
    let status = PostStatus::Publish;
    let new = NewPost { post, status };
    let made = target(&Ghost, host).create(&context(), new).await;
    assert_eq!(made.expect("a post").id, "id0");
    let body = web.asked()[0].body.0.clone();
    let sent: Value = serde_json::from_slice(&body).expect("JSON");
    let sent = &sent["posts"][0];
    assert_eq!(sent["custom_excerpt"], "e".repeat(299));
    let description = format!("{}😀{}", "e".repeat(299), "f".repeat(199));
    assert_eq!(sent["meta_description"], description);
    assert_eq!(sent["feature_image_alt"], "b".repeat(190));
}
