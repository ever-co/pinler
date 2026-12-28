// SPDX-License-Identifier: Apache-2.0
//! The REST API of one site, below `wp-json/wp/v2/`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_article_output::escape_html;
use ever_pinler_cms_wire::{
    Site, id, json, moment, name, part, slug, text, web_address, without_sign_in,
};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_publish_target_api::{
    Account, Change, NewPost, Post, PostStatus, SavedPost, Standing, Step, TakeBack, TakenBack,
    Updated,
};
use serde::Serialize;
use serde_json::{Number, Value};
use time::OffsetDateTime;

use crate::{CMS, PASSWORD_FIELD, SIGN_IN, USER_FIELD};

const JSON: &str = "application/json";
/// Every status but the bin: a post in the bin keeps no slug.
const STATUSES: &str = "publish,future,draft,pending,private";
/// The status of a post in the bin.
const BIN: &str = "trash";
/// The code of a 404 about a post that is not there.
const NO_SUCH_POST: &str = "rest_post_invalid_id";
/// What is read of a post.
const MEMBERS: &str = "id,link,slug,modified_gmt,status";

/// The header with how many things fit a question.
const TOTAL: &str = "x-wp-total";

/// A site with its sign-in.
pub(crate) struct WordPressSite {
    pub(crate) site: Site,
    user: String,
    password: Secret,
}

/// What the site answered to one request.
pub(crate) struct Answered {
    pub(crate) status: u16,
    pub(crate) body: Value,
    /// How many things fit the question, also those the account does not see.
    total: Option<u64>,
    /// What it said about it, never with the sign-in.
    said: Option<String>,
}

impl Answered {
    /// The refusal of a step.
    pub(crate) fn refused(&self, step: &Step) -> CallError {
        CMS.refused(self.status, step, self.said.as_deref())
    }

    /// Whether the post, or the picture, was made. A site says so with either status.
    pub(crate) const fn is_made(&self) -> bool {
        self.status == 201 || self.status == 200
    }

    /// Whether the post of a step is there, which `status` 200 says. False when WordPress itself says that it is gone, with
    /// the code it has for that. A server in front of the site can answer 404 too, in JSON as well, for example during a
    /// restart, and so does a site that lost its route for a while. Neither says anything of the post, and nor does a 410:
    /// WordPress never answers these requests with one.
    fn finds_the_post(&self, step: &Step) -> Answer<bool> {
        match self.status {
            200 => Ok(true),
            404 if self.body["code"] == NO_SUCH_POST => Ok(false),
            410 => Err(CMS.no_post(step)),
            _ => Err(self.refused(step)),
        }
    }
}

/// The post in an answer. One that waits for its day or for a second reader is not live, and neither is a private one.
fn saved(step: &Step, row: &Value) -> Answer<SavedPost> {
    let status = if row["status"] == "publish" {
        PostStatus::Publish
    } else {
        PostStatus::Draft
    };
    Ok(SavedPost {
        id: id(CMS, step, row)?,
        url: web_address(row, "link"),
        slug: slug(CMS, step, row)?,
        edited_at: moment(row, "modified_gmt"),
        status,
    })
}

/// Words of an article that no site runs as a shortcode. An HTML entity stands for each opening bracket. An article holds
/// no script and no style of its own, where an entity would stay visible.
pub(crate) fn quoted(html: &str) -> String {
    html.replace('[', "&#91;")
}

/// A post as WordPress takes it, in the order of the old requests. Title and excerpt are HTML there.
#[derive(Serialize)]
struct Fields<'a> {
    title: String,
    content: String,
    excerpt: String,
    slug: &'a str,
    /// Left out when it stays as it is on the site.
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<PostStatus>,
    /// Left out for a post without a cover, so the site keeps the picture it has.
    #[serde(skip_serializing_if = "Option::is_none")]
    featured_media: Option<Value>,
}

#[derive(Serialize)]
struct Status {
    status: PostStatus,
}

impl WordPressSite {
    /// The site of the account. Both parts of the sign-in must be there.
    pub(crate) fn new(host: &HostHandle) -> Answer<Self> {
        let incomplete = || CMS.sign_in_incomplete(SIGN_IN);
        let field = |name| host.secret(name).map_err(|_| incomplete());
        let user = field(USER_FIELD)?.reveal().to_owned();
        let password = field(PASSWORD_FIELD)?.reveal().trim();
        if user.is_empty() || password.is_empty() {
            return Err(incomplete());
        }
        Ok(Self {
            site: Site::new(host, CMS, SIGN_IN)?,
            user,
            password: Secret::new(password),
        })
    }

    pub(crate) fn user(&self) -> &str {
        &self.user
    }

    fn packed(&self) -> String {
        STANDARD.encode(format!("{}:{}", self.user, self.password.reveal()))
    }

    /// A request that is signed in. The path follows `wp-json/wp/v2/`.
    pub(crate) fn request(&self, method: Method, path: &str) -> Answer<HttpRequest> {
        let address = self.site.route(&format!("wp-json/wp/v2/{path}"))?;
        Ok(HttpRequest::new(method, address)
            .header("authorization", format!("Basic {}", self.packed()))
            .header("accept", JSON))
    }

    pub(crate) async fn send(
        &self,
        deadline: OffsetDateTime,
        step: &Step,
        request: HttpRequest,
    ) -> Answer<Answered> {
        let answer = self.site.ask(deadline, step, request).await?;
        let said = text(&answer.body, "message");
        let secrets = [self.password.reveal(), &self.packed()];
        Ok(Answered {
            status: answer.status,
            total: answer.count(TOTAL),
            said: without_sign_in(said, &secrets),
            body: answer.body,
        })
    }

    pub(crate) async fn read(
        &self,
        deadline: OffsetDateTime,
        step: &Step,
        path: &str,
    ) -> Answer<Answered> {
        let request = self.request(Method::Get, path)?;
        let request = request.header("content-type", JSON);
        self.send(deadline, step, request).await
    }

    pub(crate) async fn write(
        &self,
        deadline: OffsetDateTime,
        step: &Step,
        path: &str,
        body: &(impl Serialize + Sync),
    ) -> Answer<Answered> {
        let mut request = self.request(Method::Post, path)?;
        request = request.header("content-type", JSON);
        request.body = json(body);
        self.send(deadline, step, request).await
    }

    pub(crate) async fn check(&self, deadline: OffsetDateTime) -> Answer<Account> {
        let step = Step::ReadAccount;
        let answer = self.read(deadline, &step, "users/me?context=edit").await?;
        // A site without the interface says 404, or shows a page of its own for every address.
        let is_page = answer.status == 200 && !answer.body.is_object();
        if answer.status == 404 || is_page {
            let root = self.site.route("wp-json/")?;
            let sentence = format!("Pinler found no WordPress REST API at {root}.");
            return Err(CMS.no_interface(sentence));
        }
        if answer.status != 200 {
            return Err(answer.refused(&step));
        }
        let name = name(&answer.body, "name").unwrap_or_else(|| self.user.clone());
        let can_publish = answer.body["capabilities"]["publish_posts"] == true;
        Ok(Account { name, can_publish })
    }

    pub(crate) async fn find(
        &self,
        deadline: OffsetDateTime,
        slug: &str,
    ) -> Answer<Option<SavedPost>> {
        let step = Step::FindSlug(slug.to_owned());
        let slug = part(slug);
        let path = format!("posts?context=edit&_fields={MEMBERS}&status={STATUSES}&slug={slug}");
        let answer = self.read(deadline, &step, &path).await?;
        if answer.status != 200 {
            return Err(answer.refused(&step));
        }
        // A page in place of the list, or a notice in front of it, says nothing about the slug.
        let posts = answer.body.as_array();
        let posts = posts.ok_or_else(|| CMS.no_post(&step))?;
        // WordPress leaves out the posts this account may not edit, live ones too, and still counts them.
        if posts.is_empty() && answer.total.is_some_and(|total| total > 0) {
            return Err(CMS.refused(403, &step, None));
        }
        posts.first().map(|post| saved(&step, post)).transpose()
    }

    /// The post with this id. Nothing when it is gone. One in the bin is gone for its readers, and it lost its slug.
    pub(crate) async fn post(
        &self,
        deadline: OffsetDateTime,
        id: &str,
    ) -> Answer<Option<SavedPost>> {
        let step = Step::ReadPost;
        let path = format!("posts/{}?context=edit&_fields={MEMBERS}", part(id));
        let answer = self.read(deadline, &step, &path).await?;
        if !answer.finds_the_post(&step)? || answer.body["status"] == BIN {
            return Ok(None);
        }
        saved(&step, &answer.body).map(Some)
    }

    async fn fields<'a>(
        &self,
        deadline: OffsetDateTime,
        post: &'a Post,
        status: Option<PostStatus>,
    ) -> Answer<Fields<'a>> {
        let featured_media = match &post.cover {
            Some(cover) => Some(featured(&self.featured(deadline, cover).await?)),
            None => None,
        };
        Ok(Fields {
            title: quoted(&escape_html(&post.title)),
            content: quoted(&post.html),
            excerpt: quoted(&escape_html(&post.excerpt)),
            slug: &post.slug,
            status,
            featured_media,
        })
    }

    pub(crate) async fn create(
        &self,
        deadline: OffsetDateTime,
        new: &NewPost,
    ) -> Answer<SavedPost> {
        let step = Step::Create;
        let fields = self.fields(deadline, &new.post, Some(new.status)).await?;
        let answer = self.write(deadline, &step, "posts", &fields).await?;
        if !answer.is_made() {
            return Err(answer.refused(&step));
        }
        saved(&step, &answer.body)
    }

    /// What stands in the way of a change. Nothing when the post is as the caller knows it.
    async fn in_the_way(
        &self,
        deadline: OffsetDateTime,
        change: &Change,
    ) -> Answer<Option<Updated>> {
        let Some(found) = self.post(deadline, &change.id).await? else {
            return Ok(Some(Updated::Gone));
        };
        Ok(match change.known.compared_with(&found) {
            Standing::Another => Some(Updated::AnotherPost(found)),
            Standing::Edited => Some(Updated::ChangedThere(found)),
            Standing::AsKnown => None,
        })
    }

    pub(crate) async fn update(
        &self,
        deadline: OffsetDateTime,
        change: &Change,
    ) -> Answer<Updated> {
        // Before the cover, so nothing is copied for a post that cannot be written.
        if let Some(found) = self.in_the_way(deadline, change).await? {
            return Ok(found);
        }
        let step = Step::Update;
        let fields = self.fields(deadline, &change.post, change.status).await?;
        // And after it. A picture takes its time, and somebody may have edited the post meanwhile.
        if change.post.cover.is_some()
            && let Some(found) = self.in_the_way(deadline, change).await?
        {
            return Ok(found);
        }
        let path = format!("posts/{}", part(&change.id));
        let answer = self.write(deadline, &step, &path, &fields).await?;
        if !answer.finds_the_post(&step)? {
            return Ok(Updated::Gone);
        }
        saved(&step, &answer.body).map(Updated::Saved)
    }

    pub(crate) async fn draft(
        &self,
        deadline: OffsetDateTime,
        asked: &TakeBack,
    ) -> Answer<TakenBack> {
        let Some(found) = self.post(deadline, &asked.id).await? else {
            return Ok(TakenBack::Gone);
        };
        if asked.known.compared_with(&found) == Standing::Another {
            return Ok(TakenBack::AnotherPost(found));
        }
        let step = Step::Draft;
        let path = format!("posts/{}", part(&asked.id));
        let body = Status {
            status: PostStatus::Draft,
        };
        let answer = self.write(deadline, &step, &path, &body).await?;
        if !answer.finds_the_post(&step)? {
            return Ok(TakenBack::Gone);
        }
        saved(&step, &answer.body).map(TakenBack::answered)
    }
}

/// WordPress takes the id of a picture as a number.
fn featured(id: &str) -> Value {
    let number: Result<Number, _> = id.parse();
    number.map_or(Value::Null, Value::Number)
}
