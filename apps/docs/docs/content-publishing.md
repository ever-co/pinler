---
title: Publish articles
description: Publish an approved article, let your site read it from the content API, hear about each change through signed webhooks, receive it as a pull request in its GitHub repository, tell search engines through IndexNow, and check whether Google indexed it.
---

A published article is what your site shows. Pinler keeps the published version apart from later edits: when someone edits a published article, the site keeps showing the version that was published until the new one is approved and published in turn.

## Publish an approved article

Open the article under **Articles**. Once its current version is approved, **Publish version N** makes it the version your site reads. **Unpublish** takes it off the site. The article and its versions stay in the workspace, and you can publish it again later.

The article line says where each one stands: draft, approved, published, or a draft whose earlier version is still live.

## Say where your site shows each article

At the top of the **Publishing** panel, set the address where your site shows an article, with `{slug}` where the article's slug goes, for example `https://example.com/blog/{slug}`. The address must be on the project's domain or one of its subdomains, with `{slug}` in its path or query.

Once it is set, each published article carries its own address: the `url` field of the content API and the webhook events, and the `url` of its structured data. Search engines are told about that address when IndexNow is on.

## Read published articles from your site

Your site, or the build that generates it, reads published articles from the content API:

- `GET /v1/projects/{id}/content/published` lists them, newest first, without their bodies. Add `?kind=news` to list only the articles about a [news story](content-plan.md#plan-an-article-about-a-news-story), `?kind=video` for the ones written [from a video](content-plan.md#plan-an-article-from-a-youtube-video), or `?kind=article` for the others.
- `GET /v1/projects/{id}/content/published/{slug}` returns one with its Markdown, the same body as HTML and the structured data a page can embed: BlogPosting, or NewsArticle for an article about a news story. Once the article address is set, the structured data carries the page's `url`. The HTML escapes any HTML written in the Markdown, and marks links to other sites nofollow when the content settings ask for it ([links to other sites](content-articles.md#links-to-other-sites)).

Both carry the article's `kind`, `news`, `video` or `article`, so your site can show news or video articles in a section of their own. Both carry its `cover` too, or `null` without one: the image `url` with its `width` and `height`, the `alt` text, the licence, and the `credit` to show next to the image when `attributionRequired` is true. With a cover, the structured data names it as `image`, with its credit and licence.

Call them with an [integration key](workspace-sign-in.md) with **Read-only** access, sent as a bearer credential. Such a key reaches research results and published articles. It cannot edit, approve or publish anything.

## Videos in published articles

A line of the article that holds only a YouTube link, bare or as `[Title](address)`, is a video. The Markdown keeps the line as written, so the content API and the GitHub repository files carry it unchanged, and many site generators turn such a line into a player themselves. The HTML of the content API, the webhook events and Ghost turns it into a player from `youtube-nocookie.com`, titled with the link text, which sets no YouTube cookie until the reader starts the video. WordPress gets the bare address on its line instead and turns it into a player itself, since it may strip a player posted by an Author account.

## Mini-tools in published articles

An article with a [mini-tool](content-articles.md#add-a-mini-tool) shows it after the opening paragraph in the HTML of the content API and the webhook events: an `iframe` with `sandbox="allow-scripts"` whose page, in `srcdoc`, allows no network. The published article also carries `tool`, its `title`, `html` and `height`, for a site that builds its own page, and the list carries `toolTitle`. WordPress and Ghost posts get the same HTML. Ghost turns posted HTML into its own editor blocks, so open one post with a tool on your site to check that the frame is there. WordPress keeps the frame only when the connected account may post unfiltered HTML, which administrators and editors of a single site can. [GitHub repository files](#publish-to-a-github-repository) carry the same frame in the same place.

## Hear about each change with a webhook

Under **Content**, the **Publishing** panel lists the addresses on your site that hear when an article is published or taken down. **Add a webhook** takes an HTTPS address. Pinler shows its signing secret once: store it on your site right away.

Each event is a `POST` with a JSON body:

```json
{
  "id": "6f1c…",
  "event": "article.published",
  "occurredAt": "2026-12-08T10:00:00.000Z",
  "projectId": "0b7e…",
  "article": {
    "id": "a24d…",
    "kind": "article",
    "slug": "how-to-cut-salon-no-shows",
    "url": "https://example.com/blog/how-to-cut-salon-no-shows",
    "title": "How to cut salon no-shows",
    "metaDescription": "…",
    "markdown": "…",
    "html": "…",
    "language": "en",
    "revision": 2,
    "sources": [],
    "cover": null,
    "tool": null
  }
}
```

`cover` and `tool` are the same as in the content API. `kind` is `news` for an article about a news story and `video` for one written from a video. An `article.unpublished` event carries only the article's `id`, `kind`, `slug`, `url` and `revision`. The `url` is `null` until the article address is set. The headers say what arrived:

- `Pinler-Event` names the event.
- `Pinler-Delivery` is the event's id. It stays the same when the event is sent again, so your site can skip a repeat.
- `Pinler-Signature` reads `t=<unix seconds>,v1=<hex>`. The hex is the HMAC-SHA256 of the timestamp, a dot and the raw body, keyed with the secret. Check it before trusting the body, and refuse a timestamp more than a few minutes old.

```js
import { createHmac, timingSafeEqual } from 'node:crypto';

function signedByPinler(secret, header, rawBody) {
  const [, timestamp, signature] = /^t=(\d+),v1=([a-f0-9]{64})$/.exec(header) ?? [];
  if (!signature) return false;
  const expected = createHmac('sha256', secret).update(timestamp + '.' + rawBody).digest('hex');
  return timingSafeEqual(Buffer.from(signature), Buffer.from(expected));
}
```

Any `2xx` answer counts as received. Another answer, a timeout after 10 seconds or an unreachable site is tried again after one minute, five minutes, thirty minutes, two hours and twelve hours, then given up. **Deliveries** on a webhook shows each event, the status the site answered and why an attempt failed. **Send again** starts a fresh set of attempts, also for an event the site already received.

Events can arrive out of order. Use the article's `revision` to keep the newest one.

**Turn off** pauses a webhook: new events skip it, and events already waiting fail with the reason until you turn it back on and send them again. **Remove** stops it for good and drops the events still waiting. Its past deliveries stay readable.

## Tell search engines through IndexNow

IndexNow is a shared way to tell search engines that a page was added, changed or removed, so they visit it sooner. Every engine that takes part gets each submission.

Under **Content**, the **Search engines** panel turns it on once the article address is set. Pinler then makes a key and shows where your site must serve it: a text file named after the key, at the root of the host the articles live on, holding only the key. For articles at `https://example.com/blog/{slug}` and the key `3f2a…`, the file is `https://example.com/3f2a….txt`. **Check the key file** reads it the way a search engine does: the address must answer `200` itself, without a redirect.

From then on, publishing an article sends its address, and so does unpublishing it. When a new version changes the slug, both the old and the new address are sent. The panel lists each address sent and what IndexNow answered:

- `200` or `202`: received.
- `403`: the search engines did not find the key file. Pinler tries again on the same schedule as webhooks, so putting the file in place is enough. **Send again** starts a fresh set of attempts right away.
- `400` or `422`: the address was refused, for example because it is not on the host of the key. Pinler does not send it again on its own.
- `429`, other answers or no answer: tried again on the schedule.

Turning IndexNow off stops new submissions, and the ones still waiting fail with the reason. The key stays the same when you turn it on again, so the file on your site keeps working.

## Check whether Google indexed each article

With Search Console connected under **Workspace providers**, Pinler asks it about each article you publish: one day after the article goes live at its address, then three, seven and fourteen days after, until Google has indexed the page. The **Google** part of the **Search engines** panel shows the latest answer for each address in Search Console's own words, with a link to its report:

- **On Google**: indexed, with the day Google last crawled the page.
- **Not on Google yet**: Search Console's explanation, for example "Discovered - currently not indexed", and the day of the next check.
- **Not on Google at the last check**: still not indexed fourteen days after the article went live. **Check now** asks again.
- **Not checked**: Search Console refused, for example because the connected Google account cannot read the property, or the property does not cover the article address. Fix the connection, then use **Check now**.

A new slug stops the checks of the old address and starts them for the new one. Unpublishing stops them, and publishing again starts over unless Google already has the page. Articles published before Search Console was connected have no check yet: the panel offers to check them all at once. Search Console allows 2,000 inspections a day for each property, far more than four checks per article use. The connection keeps its read-only access to Search Console.

## Publish to a GitHub repository

Sites built from Markdown files, such as static site generators and Next.js blogs, can take each change as a pull request. Under **Content**, the **GitHub repository** panel takes the repository as `owner/name`, the folder for articles (for example `content/blog`), the file type (`.md` or `.mdx`) and the branch the site builds from, which defaults to the repository's default branch. **Check access** confirms that the GitHub account connected under **Workspace providers** can push to it. A private repository needs a token with the `repo` scope.

From then on, publishing an article opens a pull request that adds or updates `<folder>/<slug>.<type>`, and unpublishing opens one that removes it. You merge it, or your branch rules and checks do. Each file starts with front matter:

```yaml
---
title: "How to cut salon no-shows"
description: "Why salon clients miss appointments, and the habits that bring the slots back."
slug: "how-to-cut-salon-no-shows"
date: "2026-12-08T10:00:00.000Z"
lang: "en"
canonical_url: "https://example.com/blog/how-to-cut-salon-no-shows"
---
```

`canonical_url` holds the page address once the article address is set. It is not named `url` because some site generators reserve that key for the page path. An article with a cover adds `cover`, the image address, with `cover_alt` and `cover_credit`. A later version keeps the `date` the site already shows and adds `updated`. In `.mdx` files, braces and `<` outside code are escaped so the article reads as text.

An article with a [mini-tool](content-articles.md#add-a-mini-tool) shows it after the opening paragraph, in the same frame as the HTML of the content API: an `iframe` with `sandbox="allow-scripts"` whose page, in `srcdoc`, allows no network. A `.md` file holds it as one line of HTML with a blank line before and after, `<figure class="pinler-tool"><iframe …></iframe></figure>`, where the line breaks of the tool are written as `&#10;` so the line never splits. A `.mdx` file holds the same frame as JSX, `<figure className="pinler-tool"><iframe … srcDoc={"…"} /></figure>`, which MDX renders as a component with no setting to change. The front matter adds `tool_title` and `tool_height`, so a site layout can tell which articles carry a tool and how tall its frame is. Setting, changing or removing the tool is a new version: once you publish it, the pull request updates the file.

Some site generators leave raw HTML out of Markdown files, or show an `iframe` as text, until their settings allow it. If the tool does not show on your site, turn on the Markdown option that keeps raw HTML, often called unsafe or dangerous HTML, or publish `.mdx` files instead.

Pinler keeps one open pull request per article: a new version, or a new slug, updates the open pull request instead of opening another. Once it is merged, the next change opens a new one, on a new branch. Pinler never rewrites a branch it pushed before.

Pinler only changes files it wrote. If a file at the article's path was written by hand, or edited after Pinler wrote it, the change stops with the reason: bring that edit into the article in Pinler, or remove the file, then **Send again**. A refused or missing account also stops until you fix it. Other failures are tried again on the same schedule as webhooks.

## Publish to WordPress or Ghost

Sites on WordPress or Ghost take each article as a post, through their own API. Under **Content**, open **Connect a site** in the **WordPress and Ghost** panel and enter the site address, with its folder if the site lives in one (for example `https://example.com/blog`).

- **WordPress** needs a user name and an application password. Make one for Pinler under **Users**, **Profile**, **Application passwords**. The account needs a role that can publish posts, such as Author or Editor.
- **Ghost** needs the Admin API key of a custom integration. Make one under **Settings**, **Integrations**, **Add custom integration**, and copy its Admin API key.

The password or key is sealed and never shown again. **Check access** confirms that it can publish, and **Replace sign-in** swaps it without losing the posts Pinler already made. A connection can publish posts live, or leave them as drafts for you to publish on the site.

From then on, publishing an article creates its post, with the title, the slug, the article as HTML and the meta description as the excerpt. A new version updates the same post.

An article with a [cover](content-articles.md#add-a-cover-image) gives its post a featured image, with the alt text and the credit as caption. WordPress keeps one copy of each image in its media library, so the account also needs the right to upload files, which Authors and Editors have. Ghost shows the image from Wikimedia Commons. While an article has no cover, its post keeps the image it has on the site, so a cover removed in Pinler stays on the post until you remove it there. Unpublishing turns the post back into a draft: Pinler never deletes a post. A project can connect up to 10 sites, and each gets every article.

Pinler only edits posts it created. If the site already has a post at the article's slug, the change stops with the reason: change the slug in Pinler or remove that post, then **Send again**. A refused password or key also stops until you replace it. Other failures are tried again on the same schedule as webhooks.

## From an agent

The MCP tools follow the same steps: `publish_content_article` and `unpublish_content_article`, `list_published_content` and `get_published_content` for the content API, and `list_content_webhooks`, `create_content_webhook`, `update_content_webhook`, `remove_content_webhook`, `list_content_deliveries` and `retry_content_delivery` for webhooks. `get_content_site` and `update_content_site` read and set the article address and turn IndexNow on or off, `check_content_index_key` checks the key file, and `list_content_index_pings` and `retry_content_index_ping` show and resend what went to IndexNow. `list_content_index_checks` shows what Search Console answered for each address, and `check_content_article_index` asks it about an article now. `get_content_repository`, `update_content_repository` and `check_content_repository` set up the GitHub repository, and `list_content_repository_syncs` and `retry_content_repository_sync` show and rerun its pull requests. `list_content_cms_connections`, `create_content_cms_connection`, `update_content_cms_connection`, `remove_content_cms_connection` and `check_content_cms_connection` manage WordPress and Ghost sites, and `list_content_cms_syncs` and `retry_content_cms_sync` show and rerun what went to each one. An agent asks the person before it publishes, unpublishes or removes anything.

## Self-hosting

Webhook secrets and WordPress and Ghost sign-ins are sealed with `PINLER_CREDENTIALS_SECRET`, so an installation needs it before anyone can add a webhook or connect a site. Both reach public internet addresses over HTTPS only. An installation that sends to sites on its own network can set `PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS=true`, which also allows plain HTTP.

IndexNow submissions go to `https://api.indexnow.org/indexnow`. `PINLER_INDEXNOW_ENDPOINT` sends them elsewhere, for example to a stand-in while testing; that endpoint may sit on the installation's own network.
