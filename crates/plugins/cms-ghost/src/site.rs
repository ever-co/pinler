// SPDX-License-Identifier: Apache-2.0
//! The Admin API of one site, below `ghost/api/admin/`.

use ever_pinler_article_output::escape_html;
use ever_pinler_cms_wire::{
    Site, id, json, moment, name, part, slug, text, web_address, without_sign_in,
};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_publish_target_api::{
    Account, Change, NewPost, Post, PostStatus, SavedPost, Standing, Step, TakeBack, TakenBack,
    Updated, start_of,
};
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;

use crate::key::AdminKey;
use crate::{CMS, KEY_FIELD, SIGN_IN};

const JSON: &str = "application/json";
/// The version of the interface these requests are written for.
const VERSION: &str = "v5.0";
/// What is read of a post.
const MEMBERS: &str = "id,url,slug,status,updated_at";
/// The type of a 404 about a post that is not there.
const NO_SUCH_POST: &str = "NotFoundError";
/// The longest texts Ghost keeps, in UTF-16 units. It refuses a post with a longer one.
const EXCERPT_LENGTH: usize = 300;
const DESCRIPTION_LENGTH: usize = 500;
const ALT_LENGTH: usize = 191;

/// A site with its key.
pub(crate) struct GhostSite {
    pub(crate) site: Site,
    host: HostHandle,
    key: AdminKey,
}

/// What the site answered to one request.
struct Answered {
    status: u16,
    body: Value,
    /// What it said about it, never with the sign-in.
    said: Option<String>,
}

impl Answered {
    /// The refusal of a step.
    fn refused(&self, step: &Step) -> CallError {
        CMS.refused(self.status, step, self.said.as_deref())
    }

    /// Whether the post of a step is there, which `status` 200 says. False when Ghost itself says that it is gone, with the
    /// type it has for that. A server in front of the site can answer 404 too, in JSON as well, for example during a
    /// restart, and that says nothing of the post.
    fn finds_the_post(&self, step: &Step) -> Answer<bool> {
        match self.status {
            200 => Ok(true),
            404 if self.body["errors"][0]["type"] == NO_SUCH_POST => Ok(false),
            _ => Err(self.refused(step)),
        }
    }

    /// The post in it, or nothing.
    fn post(&self) -> &Value {
        &self.body["posts"][0]
    }

    /// The post in it, as the contract tells it. One that went out as a letter alone is public too.
    fn saved(&self, step: &Step) -> Answer<SavedPost> {
        let row = self.post();
        let is_live = row["status"] == "published" || row["status"] == "sent";
        Ok(SavedPost {
            id: id(CMS, step, row)?,
            url: web_address(row, "url"),
            slug: slug(CMS, step, row)?,
            edited_at: moment(row, "updated_at"),
            status: if is_live {
                PostStatus::Publish
            } else {
                PostStatus::Draft
            },
        })
    }
}

/// A post that is there, with the time of its last edit in the words of the site. A change says it back.
pub(crate) struct Found {
    pub(crate) post: SavedPost,
    updated_at: String,
}

#[derive(Serialize)]
struct Posts<T> {
    posts: [T; 1],
}

/// A post as Ghost takes it, in the order of the old requests.
#[derive(Serialize)]
struct Fields<'a> {
    title: &'a str,
    html: &'a str,
    slug: &'a str,
    custom_excerpt: &'a str,
    meta_description: &'a str,
    /// Left out when it stays as it is on the site.
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    /// Left out for a post without a cover, so the site keeps the picture it has.
    #[serde(flatten)]
    cover: Option<CoverFields<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
}

#[derive(Serialize)]
struct CoverFields<'a> {
    #[serde(rename = "feature_image")]
    address: &'a str,
    #[serde(rename = "feature_image_alt")]
    alt: &'a str,
    /// HTML there.
    #[serde(rename = "feature_image_caption")]
    caption: String,
}

#[derive(Serialize)]
struct Status {
    status: &'static str,
    updated_at: String,
}

const fn status(status: PostStatus) -> &'static str {
    match status {
        PostStatus::Publish => "published",
        PostStatus::Draft => "draft",
    }
}

fn fields(post: &Post, to: Option<PostStatus>, updated_at: Option<String>) -> Posts<Fields<'_>> {
    let cover = post.cover.as_ref().map(|cover| CoverFields {
        address: &cover.url,
        alt: start_of(&cover.alt, ALT_LENGTH),
        caption: escape_html(&cover.credit),
    });
    let fields = Fields {
        title: &post.title,
        html: &post.html,
        slug: &post.slug,
        custom_excerpt: start_of(&post.excerpt, EXCERPT_LENGTH),
        meta_description: start_of(&post.excerpt, DESCRIPTION_LENGTH),
        status: to.map(status),
        cover,
        updated_at,
    };
    Posts { posts: [fields] }
}

impl GhostSite {
    /// The site of the account, with a key that can be one.
    pub(crate) fn new(host: &HostHandle) -> Answer<Self> {
        let key = host.secret(KEY_FIELD).ok();
        let key = key.and_then(|key| AdminKey::parse(key.reveal()));
        let key = key.ok_or_else(|| CMS.sign_in_incomplete(SIGN_IN))?;
        Ok(Self {
            site: Site::new(host, CMS, SIGN_IN)?,
            host: host.clone(),
            key,
        })
    }

    /// Sends one request with a token of its own. The path follows `ghost/api/admin/`.
    async fn send(
        &self,
        deadline: OffsetDateTime,
        step: &Step,
        method: Method,
        path: &str,
        body: Option<&(impl Serialize + Sync)>,
    ) -> Answer<Answered> {
        let address = self.site.route(&format!("ghost/api/admin/{path}"))?;
        let token = self.key.token(self.host.now());
        let mut request = HttpRequest::new(method, address)
            .header("authorization", format!("Ghost {token}"))
            .header("accept-version", VERSION)
            .header("accept", JSON)
            .header("content-type", JSON);
        if let Some(body) = body {
            request.body = json(body);
        }
        let answer = self.site.ask(deadline, step, request).await?;
        let said = text(&answer.body["errors"][0], "message");
        Ok(Answered {
            status: answer.status,
            said: without_sign_in(said, &[self.key.secret(), &token]),
            body: answer.body,
        })
    }

    async fn read(&self, deadline: OffsetDateTime, step: &Step, path: &str) -> Answer<Answered> {
        let nothing = None::<&Value>;
        self.send(deadline, step, Method::Get, path, nothing).await
    }

    pub(crate) async fn check(&self, deadline: OffsetDateTime) -> Answer<Account> {
        let step = Step::ReadSite;
        let site = self.read(deadline, &step, "site/").await?;
        // A site without the interface says 404, or shows a page of its own for every address.
        let is_page = site.status == 200 && !site.body.is_object();
        if site.status == 404 || is_page {
            return Err(CMS.no_interface("Pinler found no Ghost Admin API at this address."));
        }
        if site.status != 200 {
            return Err(site.refused(&step));
        }
        // The site answers that to anybody. Only its posts show whether the key works.
        let step = Step::ReadPosts;
        let posts = self
            .read(deadline, &step, "posts/?limit=1&fields=id")
            .await?;
        if posts.status != 200 {
            return Err(posts.refused(&step));
        }
        let name = name(&site.body["site"], "title").unwrap_or_else(|| CMS.0.to_owned());
        Ok(Account {
            name,
            can_publish: true,
        })
    }

    pub(crate) async fn find(
        &self,
        deadline: OffsetDateTime,
        slug: &str,
    ) -> Answer<Option<SavedPost>> {
        let step = Step::FindSlug(slug.to_owned());
        let path = format!("posts/slug/{}/?fields={MEMBERS}", part(slug));
        let answer = self.read(deadline, &step, &path).await?;
        if !answer.finds_the_post(&step)? {
            return Ok(None);
        }
        answer.saved(&step).map(Some)
    }

    pub(crate) async fn create(
        &self,
        deadline: OffsetDateTime,
        new: &NewPost,
    ) -> Answer<SavedPost> {
        let step = Step::Create;
        let body = fields(&new.post, Some(new.status), None);
        let path = "posts/?source=html";
        let answer = self.send(deadline, &step, Method::Post, path, Some(&body));
        let answer = answer.await?;
        match answer.status {
            200 | 201 => answer.saved(&step),
            _ => Err(answer.refused(&step)),
        }
    }

    /// The post with this id. Nothing when it is gone. Ghost refuses an edit that does not name the version it changes,
    /// so a post without the time of its last edit is no whole answer.
    pub(crate) async fn post(&self, deadline: OffsetDateTime, id: &str) -> Answer<Option<Found>> {
        let step = Step::ReadPost;
        let path = format!("posts/{}/?fields={MEMBERS}", part(id));
        let answer = self.read(deadline, &step, &path).await?;
        if !answer.finds_the_post(&step)? {
            return Ok(None);
        }
        let updated_at = text(answer.post(), "updated_at").filter(|time| !time.is_empty());
        let updated_at = updated_at.ok_or_else(|| CMS.no_post(&step))?;
        let post = answer.saved(&step)?;
        Ok(Some(Found { post, updated_at }))
    }

    pub(crate) async fn update(&self, deadline: OffsetDateTime, change: Change) -> Answer<Updated> {
        let Some(found) = self.post(deadline, &change.id).await? else {
            return Ok(Updated::Gone);
        };
        match change.known.compared_with(&found.post) {
            Standing::Another => return Ok(Updated::AnotherPost(found.post)),
            Standing::Edited => return Ok(Updated::ChangedThere(found.post)),
            Standing::AsKnown => {}
        }
        let step = Step::Update;
        let body = fields(&change.post, change.status, Some(found.updated_at));
        let path = format!("posts/{}/?source=html", part(&change.id));
        let answer = self.send(deadline, &step, Method::Put, &path, Some(&body));
        let answer = answer.await?;
        if !answer.finds_the_post(&step)? {
            return Ok(Updated::Gone);
        }
        answer.saved(&step).map(Updated::Saved)
    }

    pub(crate) async fn draft(
        &self,
        deadline: OffsetDateTime,
        asked: &TakeBack,
    ) -> Answer<TakenBack> {
        let Some(Found { post, updated_at }) = self.post(deadline, &asked.id).await? else {
            return Ok(TakenBack::Gone);
        };
        if asked.known.compared_with(&post) == Standing::Another {
            return Ok(TakenBack::AnotherPost(post));
        }
        let step = Step::Draft;
        let status = status(PostStatus::Draft);
        let body = Posts {
            posts: [Status { status, updated_at }],
        };
        let path = format!("posts/{}/", part(&asked.id));
        let answer = self.send(deadline, &step, Method::Put, &path, Some(&body));
        let answer = answer.await?;
        if !answer.finds_the_post(&step)? {
            return Ok(TakenBack::Gone);
        }
        answer.saved(&step).map(TakenBack::answered)
    }
}
