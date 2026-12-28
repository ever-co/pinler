// SPDX-License-Identifier: Apache-2.0
//! The plugin over a made-up WordPress site: the suite of its contract, and the requests of the first release.
#![expect(
    clippy::expect_used,
    reason = "a test stops at a request it does not know"
)]

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_cms_wire::testing::{MadeUpSite, PICTURE, SITE, SiteBench, host, replay, target};
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_plugin_api::host::Credentials;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method, Reason};
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_cms_wordpress::WordPress;
use ever_pinler_publish_target_api::testing::conformance::{self, Bench as _, SignedIn};
use ever_pinler_publish_target_api::testing::{COVER_URL, Posts, StoredPost, a_cover, a_post};
use ever_pinler_publish_target_api::{
    Change, Cover, Known, NewPost, Post, PostId, PostStatus, PublishTarget, TakeBack, TakenBack,
    Updated, VideoForm,
};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Value, json};

const RECORDING: &str = include_str!("../../../../tests/golden/content-cms/wordpress.json");
const PASSWORD: &str = "abcd EFGH 1234";
const REFUSED: &str = "wxyz EFGH 5678";

fn packed(password: &str) -> String {
    STANDARD.encode(format!("editor:{password}"))
}

fn account(signed_in: SignedIn) -> Option<Credentials> {
    let password = match signed_in {
        SignedIn::Works => PASSWORD,
        SignedIn::Refused => REFUSED,
        SignedIn::Incomplete => "  ",
        SignedIn::Nobody => return None,
    };
    let fields = [("site", SITE), ("user", "editor"), ("password", password)];
    Some(Credentials::from(fields))
}

/// A picture in the library of the site.
struct Media {
    name: String,
    alt: String,
}

/// A WordPress site in memory. The id of a picture is its place in the list, from one on.
#[derive(Default)]
struct MadeUp {
    posts: Posts,
    media: Vec<Media>,
    /// The title that somebody gives to every post while a picture arrives.
    edits_meanwhile: Option<&'static str>,
}

fn text(value: &Value, member: &str) -> String {
    let text = value[member].as_str();
    text.expect("a text").to_owned()
}

/// The members of a post that are read.
const MEMBERS: &str = "id,link,slug,modified_gmt,status";

fn position(id: &str) -> usize {
    let id: Option<usize> = id.parse().ok();
    id.and_then(|id| id.checked_sub(1)).unwrap_or(usize::MAX)
}

fn query(request: &HttpRequest, name: &str) -> String {
    let mut pairs = request.url.query_pairs();
    let found = pairs.find(|(member, _)| member == name);
    found
        .map(|(_, value)| value.into_owned())
        .expect("a member of the query")
}

/// A post as WordPress answers it: its id is a number, and its time has no zone.
fn row(stored: &StoredPost) -> Value {
    let id: u64 = stored.id.parse().expect("a number");
    let slug = &stored.post.slug;
    let edited_at = ever_pinler_core::moment::text(stored.edited_at).expect("a moment");
    json!({
        "id": id,
        "link": format!("{SITE}/{slug}/"),
        "slug": slug,
        "modified_gmt": edited_at.trim_end_matches(".000Z"),
        "status": stored.status,
    })
}

/// Writes what was sent into a post. A picture that is not named stays.
fn put(stored: &mut StoredPost, media: &[Media], sent: &Value) {
    for (member, value) in sent.as_object().expect("an object") {
        let value = value.as_str().unwrap_or_default().to_owned();
        match member.as_str() {
            "title" => stored.post.title = value,
            "content" => stored.post.html = value,
            "excerpt" => stored.post.excerpt = value,
            "slug" => stored.post.slug = value,
            "status" if value == "draft" => stored.status = PostStatus::Draft,
            "status" => {
                assert_eq!(value, "publish");
                stored.status = PostStatus::Publish;
            }
            "featured_media" => {
                let id = sent[member].as_u64().expect("a number");
                let media = &media[usize::try_from(id).expect("an id") - 1];
                stored.post.cover = Some(a_cover(&media.alt));
            }
            other => assert_eq!(other, "", "WordPress knows no such member"),
        }
    }
}

impl MadeUp {
    /// A new post is a draft until its status says something else.
    fn create(&mut self, sent: &Value) -> Value {
        let empty = Post {
            html: String::new(),
            ..a_post("")
        };
        let id = self.posts.add(empty, PostStatus::Draft).id;
        self.change(&id, sent).expect("the new post")
    }

    fn change(&mut self, id: &str, sent: &Value) -> Option<Value> {
        let media = &self.media;
        let stored = self.posts.edit(id, |stored| put(stored, media, sent))?;
        Some(row(&stored))
    }

    fn upload(&mut self, request: &HttpRequest) -> (u16, Value) {
        let mut headers = request.headers.iter();
        let file = headers.find(|(name, _)| name == "content-disposition");
        let file = file.map_or("", |(_, value)| value.as_str());
        let name = file.strip_prefix("attachment; filename=\"");
        let name = name.and_then(|name| name.strip_suffix(".jpg\""));
        assert_eq!(request.body.0, PICTURE);
        if let Some(title) = self.edits_meanwhile {
            let ids: Vec<String> = self.posts.all().iter().map(|one| one.id.clone()).collect();
            for id in ids {
                let by_hand = |stored: &mut StoredPost| title.clone_into(&mut stored.post.title);
                self.posts.edit(&id, by_hand).expect("a post");
            }
        }
        self.media.push(Media {
            name: name.expect("a name").to_owned(),
            alt: String::new(),
        });
        (
            201,
            json!({ "id": self.media.len(), "source_url": COVER_URL }),
        )
    }
}

impl MadeUpSite for MadeUp {
    fn knows(&self, request: &HttpRequest) -> bool {
        let wanted = format!("Basic {}", packed(PASSWORD));
        let mut headers = request.headers.iter();
        headers.any(|(name, value)| name == "authorization" && *value == wanted)
    }

    fn sign_in(&self) -> Vec<String> {
        vec![PASSWORD.to_owned(), PASSWORD.replace(' ', "")]
    }

    fn answer(&mut self, request: &HttpRequest, path: &str) -> (u16, Value) {
        let path = path.strip_prefix("/wp-json/wp/v2/").expect("the REST API");
        let sent = || serde_json::from_slice::<Value>(&request.body.0).expect("JSON");
        let found = |post: Option<Value>| match post {
            Some(row) => (200, row),
            None => (404, no_such_post()),
        };
        match (request.method, path) {
            (Method::Get, "users/me") => {
                let capabilities = json!({ "publish_posts": true });
                (
                    200,
                    json!({ "name": "Editor", "capabilities": capabilities }),
                )
            }
            (Method::Get, "posts") => {
                assert_eq!(query(request, "_fields"), MEMBERS);
                let stored = self.posts.at(&query(request, "slug"));
                (200, stored.map(row).into_iter().collect())
            }
            (Method::Post, "posts") => (201, self.create(&sent())),
            (Method::Get, "media") => {
                let name = query(request, "slug");
                let media = self.media.iter().position(|one| one.name == name);
                let found = media.map(|at| json!({ "id": at + 1 }));
                (200, found.into_iter().collect())
            }
            (Method::Post, "media") => self.upload(request),
            (method, path) => {
                let (kind, id) = path.split_once('/').expect("a thing with an id");
                match (method, kind) {
                    (Method::Post, "media") => {
                        let media = &mut self.media[position(id)];
                        media.alt = text(&sent(), "alt_text");
                        (200, json!({ "id": position(id) + 1 }))
                    }
                    (Method::Post, "posts") => found(self.change(id, &sent())),
                    (Method::Get, "posts") => {
                        assert_eq!(query(request, "_fields"), MEMBERS);
                        assert_eq!(query(request, "context"), "edit");
                        found(self.posts.with_id(id).map(row))
                    }
                    _ => (404, saying("No route was found.")),
                }
            }
        }
    }

    fn saying(&self, message: &str) -> Value {
        saying(message)
    }

    fn posts(&mut self) -> &mut Posts {
        &mut self.posts
    }
}

/// What WordPress says of a post that is not there.
fn no_such_post() -> Value {
    json!({ "code": "rest_post_invalid_id", "message": "Invalid post ID." })
}

fn saying(message: &str) -> Value {
    json!({ "code": "made_up", "message": message })
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_target() {
    let packed = [packed(PASSWORD), packed(REFUSED)];
    let secrets = [PASSWORD, REFUSED, &packed[0], &packed[1]];
    let bench = SiteBench::new(WordPress, MadeUp::default(), account, &secrets);
    conformance::target(&bench).await;
}

/// A picture takes its time. What somebody writes at the site meanwhile is not lost, and a post that cannot be written
/// brings no picture into the library.
#[tokio::test]
async fn an_edit_while_the_cover_is_copied_is_never_written_over() {
    let title = "A title of the editor";
    let site = MadeUp {
        edits_meanwhile: Some(title),
        ..MadeUp::default()
    };
    let bench = SiteBench::new(WordPress, site, account, &[PASSWORD]);
    let target = bench.target(SignedIn::Works);
    let status = PostStatus::Publish;
    let post = a_post("no-shows");
    let new = NewPost { post, status };
    let made = target.create(&context(), new).await.expect("a post");
    let mut post = a_post("no-shows");
    post.cover = Some(a_cover("An empty salon chair"));
    let change = Change {
        id: made.id.clone(),
        known: Known::of(&made),
        post,
        status: None,
    };
    let changed = target.update(&context(), change.clone()).await;
    let is_seen = matches!(changed, Ok(Updated::ChangedThere(_)));
    assert!(is_seen, "nobody writes over that edit: {changed:?}");
    let stored = bench.posts().remove(0);
    assert_eq!((&*stored.post.title, stored.post.cover), (title, None));

    let before = bench.arrived();
    let changed = target.update(&context(), change.clone()).await;
    assert!(matches!(changed, Ok(Updated::ChangedThere(_))));
    bench.delete(&made.id);
    let gone = target.update(&context(), change).await;
    assert_eq!(gone, Ok(Updated::Gone));
    assert_eq!(bench.arrived(), before + 2, "one look each, and no picture");
}

/// Each call of the old client gets the same answers here: the same requests follow, byte for byte, and the same
/// sentence with the same retry flag.
#[tokio::test]
async fn it_asks_and_says_what_the_first_release_did() {
    assert_eq!(replay(&WordPress, RECORDING).await, 120);
}

fn context() -> Call {
    let [acme, _] = two_workspaces();
    call_in(&acme)
}

#[test]
fn its_manifest_registers_what_it_provides() {
    assert_eq!(registration_problems(&WordPress), Vec::<String>::new());
    let manifest = WordPress.manifest();
    assert_eq!(manifest.saved_id(), "wordpress");
}

#[tokio::test]
async fn it_shows_the_user_again_and_takes_videos_as_addresses() {
    let nothing = Arc::new(Recorded::default());
    let host = host(&WordPress, account(SignedIn::Works), false, nothing);
    let target = target(&WordPress, host);
    let login = target.sign_in(&context(), Nothing {}).await;
    assert_eq!(login.expect("a sign-in").login.as_deref(), Some("editor"));
    let about = target.about(&context(), Nothing {}).await.expect("about");
    assert_eq!(about.name, "WordPress");
    assert_eq!(about.videos, VideoForm::Address);
    assert_eq!(
        about.sign_in,
        "Enter the WordPress user name and an application password made for Pinler."
    );
}

fn answering(status: u16, body: &Value) -> Arc<Recorded> {
    let exchange = json!({
        "name": "the site",
        "request": { "url": "/news/wp-json/wp/v2/users/me" },
        "answer": { "status": status, "json": body },
    });
    let file = json!({ "exchanges": [exchange] }).to_string();
    Arc::new(Recorded::from_files(&[&file]))
}

#[tokio::test]
async fn a_check_of_the_account_says_what_a_person_can_do() {
    let check = |status, body: Value| async move {
        let web = answering(status, &body);
        let host = host(&WordPress, account(SignedIn::Works), false, web);
        WordPress.verify(host).await
    };
    let can = json!({ "name": "Editor", "capabilities": { "publish_posts": true } });
    let note = format!("Pinler can publish to {SITE} as Editor.");
    let works = Verified::Works { note: Some(note) };
    assert_eq!(check(200, can).await, Ok(works));
    let refused = |sentence: &str| {
        let sentence = sentence.to_owned();
        Ok(Verified::Refused { sentence })
    };
    let sentence = format!(
        "The account Reader cannot publish posts on {SITE}. Give it the Author role or higher, or connect another account."
    );
    assert_eq!(
        check(200, json!({ "name": "Reader" })).await,
        refused(&sentence)
    );
    let sentence = format!("Pinler found no WordPress REST API at {SITE}/wp-json/.");
    assert_eq!(check(404, json!({})).await, refused(&sentence));
    assert_eq!(check(200, json!("a page")).await, refused(&sentence));
    assert!(check(503, json!({})).await.is_err(), "ask again later");
}

/// A site that answers every read of post 7 with this.
fn holding(body: &Value) -> (Arc<Recorded>, Arc<dyn PublishTarget>) {
    let exchange = json!({
        "name": "the post",
        "request": { "method": "GET", "url": "/news/wp-json/wp/v2/posts/7" },
        "answer": { "json": body },
    });
    let file = json!({ "exchanges": [exchange] }).to_string();
    let web = Arc::new(Recorded::from_files(&[&file]));
    let account = account(SignedIn::Works);
    let host = host(&WordPress, account, false, Arc::clone(&web) as _);
    (web, target(&WordPress, host))
}

fn seventh(slug: &str, status: &str) -> Value {
    json!({ "id": 7, "slug": slug, "status": status, "modified_gmt": "2026-03-01T10:00:00" })
}

/// A post that waits for its day, for a second reader or for its owner alone is shown to nobody.
#[tokio::test]
async fn only_a_published_post_is_live() {
    for (status, is) in [
        ("publish", PostStatus::Publish),
        ("future", PostStatus::Draft),
        ("draft", PostStatus::Draft),
        ("pending", PostStatus::Draft),
        ("private", PostStatus::Draft),
    ] {
        let (_, target) = holding(&seventh("no-shows", status));
        let id = "7".to_owned();
        let found = target.find_by_id(&context(), PostId { id }).await;
        let found = found.expect("an answer").expect("a post");
        assert_eq!(found.status, is, "{status}");
    }
}

/// Whoever deletes a post in WordPress moves it to the bin. An update would put it live again.
#[tokio::test]
async fn a_post_in_the_bin_is_gone_and_stays_there() {
    let (web, target) = holding(&seventh("no-shows__trashed", "trash"));
    let id = || "7".to_owned();
    let known = Known {
        slug: "no-shows".to_owned(),
        edited_at: None,
    };
    let found = target.find_by_id(&context(), PostId { id: id() }).await;
    assert_eq!(found, Ok(None));
    let change = Change {
        id: id(),
        known: known.clone(),
        post: a_post("no-shows"),
        status: Some(PostStatus::Publish),
    };
    assert_eq!(target.update(&context(), change).await, Ok(Updated::Gone));
    let back = TakeBack { id: id(), known };
    assert_eq!(target.draft(&context(), back).await, Ok(TakenBack::Gone));
    let asked = web.asked();
    let mut methods = asked.iter().map(|request| request.method);
    assert!(methods.all(|method| method == Method::Get), "only read");
}

/// The site can be public and the picture not, or the other way round. Neither is an address a stranger may open.
#[tokio::test]
async fn a_cover_in_a_private_network_is_not_read() {
    let exchanges = json!({ "exchanges": [
        { "name": "no copy", "request": { "url": "/news/wp-json/wp/v2/media" }, "answer": { "json": [] } },
        { "name": "private", "request": { "url": "http://10.0.0.7/*" }, "answer": { "reason": Reason::AddressNotPublic } },
    ] });
    let web = Arc::new(Recorded::from_files(&[&exchanges.to_string()]));
    let host = host(
        &WordPress,
        account(SignedIn::Works),
        false,
        Arc::clone(&web) as _,
    );
    let target = target(&WordPress, host);
    let mut post = a_post("no-shows");
    post.cover = Some(Cover {
        url: "http://10.0.0.7/chair.jpg".to_owned(),
        ..a_cover("A chair")
    });
    let status = PostStatus::Publish;
    let new = NewPost { post, status };
    let error = target.create(&context(), new).await.expect_err("private");
    assert_eq!(
        error.person.as_deref(),
        Some("Pinler could not download the cover image.")
    );
    let asked = web.asked();
    assert_eq!(asked.len(), 2);
    let names: Vec<&str> = asked[1].headers.iter().map(|(name, _)| &**name).collect();
    assert_eq!(names, ["user-agent", "accept"], "no sign-in goes there");
}
