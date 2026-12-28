---
title: Free SEO tools
description: Checks anyone can run on pinler.com without an account, and the same checks through the API and MCP.
---
The tools at [pinler.com/tools](https://pinler.com/tools/) need no account. The checks that fetch other sites run on the Pinler API. The robots.txt, structured data and readability tools run in the visitor's browser on the website, and the API runs the same rules for agents. Nothing a visitor enters is stored.

| Tool | Runs on | API route | MCP tool |
| --- | --- | --- | --- |
| Page outline | API | `GET /v1/public-tools/outline` | `extract_page_outline` |
| Sitemap URLs | API | `GET /v1/public-tools/sitemap-urls` | `extract_sitemap_urls` |
| Canonical check | API | `GET /v1/public-tools/canonical` | `check_canonical` |
| Broken links on a page or a site | API | `GET /v1/public-tools/broken-links` | `check_broken_links` |
| robots.txt tester | Browser and API | `POST /v1/public-tools/robots-txt` | `check_robots_txt` |
| Article, FAQ and Q&A JSON-LD | Browser and API | `POST /v1/public-tools/structured-data` | `build_structured_data` |
| Readability | Browser and API | `POST /v1/public-tools/readability` | `analyze_readability` |
| Title ideas | API, operator model | `POST /v1/public-tools/title-ideas` | `suggest_titles` |
| Meta description ideas | API, operator model | `POST /v1/public-tools/meta-descriptions` | `suggest_meta_descriptions` |
| Keyword difficulty | API, operator data key | `POST /v1/public-tools/keyword-difficulty` | `check_keyword_difficulty` |
| Crawler identity | API | `GET /v1/public-tools/crawler` | `get_crawler_identity` |

`GET /v1/public-tools` (`list_public_tools`) says which tools are set up on an installation and their limits. The [API reference](pathname:///openapi.yaml) has every field.

## What each check does

- **Page outline** lists the H1 to H6 headings in page order as indented text, a Markdown list and a nested HTML list. It flags a missing H1, several H1 headings, empty headings and skipped levels such as an H2 followed by an H4.
- **Sitemap URLs** reads a sitemap or sitemap index, or the sitemaps a site declares in robots.txt, or `/sitemap.xml`. It returns page addresses only: image and video entries are left out, and entries on another site are counted as skipped. It reads up to 25 sitemap files, 10 MB each, and 5,000 addresses. Compressed `.xml.gz` sitemaps are not read.
- **Canonical check** reads `<link rel="canonical">` elements and the `Link` header. It reports several or conflicting canonicals, a canonical inside `<body>`, relative and cross-site canonicals, and an HTTP canonical on an HTTPS page. It then follows the canonical through up to five pages and reports a target that fails, redirects or is noindex, a chain, and a loop.
- **Broken links** checks up to 150 distinct links on one page. In site scope it crawls up to 10 pages of the site, following its links, and checks up to 200 links found on them, with the pages each link appears on. Each link gets one request for its status, with redirects followed. A 401, 403 or 429 answer is reported as blocked, since many sites refuse automated checks: open those links in a browser. Mail, phone, script and same-page links are skipped.
- **robots.txt tester** validates the file line by line and tests which crawlers may fetch which paths, with longest-match precedence as RFC 9309 describes. Send the text, or a site address to read its live file.
- **Structured data** builds Article, BlogPosting, NewsArticle, FAQPage and QAPage JSON-LD and lists the fields that are missing or invalid, with a script tag ready to paste.
- **Readability** gives the Flesch-Kincaid grade, the reading ease score, long sentences and tips. Its syllable count is tuned for English.

## Limits

Every check is rate limited per network, or per workspace when the request carries a workspace credential, as the MCP server's requests do. Without an account, a network can run 30 fetching checks per 10 minutes, 3 site crawls per hour, 10 writing suggestions per hour and 5 keyword lookups per hour. The writing and keyword tools also have a daily total per installation: 300 writing suggestions by default, and as many keyword lookups as the operator sets. A refused request gets HTTP 429 with `Retry-After`. Counters are kept in memory by each API instance and reset when it restarts.

A page check stops after 40 seconds and a site crawl after 75 seconds. What was checked by then is returned, and links not reached are marked `not checked`.

## Addresses Pinler refuses

The fetching checks accept public HTTP and HTTPS addresses on ports 80 and 443 only. A host that resolves to a private, loopback, link-local or other reserved address is refused, and the connection is pinned to the address that was checked. Redirects are checked the same way at every step. These are the guards the [site audit](site-audits.md) uses.

## Pinler's crawler

Requests carry the user agent `EverPinler/0.1` and obey the robots.txt group for `EverPinler`, or `*` when there is none. A Crawl-delay above 5 seconds stops the crawl instead of slowing it. To keep Pinler out of part of a site:

```text
User-agent: EverPinler
Disallow: /private/
```

Pages read for the outline, canonical and site crawl checks follow these rules. A link check sends one request per link to learn its status, the way a browser follows a link, and does not read the linked site's robots.txt. One check sends at most 50 requests to any one other site; links past that are marked `not checked`. The operator can publish the crawler's outgoing addresses in `PINLER_CRAWLER_ADDRESSES` (comma separated); `GET /v1/public-tools/crawler` and the website then list them.

## Set up on your installation

The free tools are on by default. They need no database change.

| Variable | Default | Effect |
| --- | --- | --- |
| `PINLER_PUBLIC_TOOLS` | on | `off` turns every route off (HTTP 404). |
| `PINLER_PUBLIC_TOOLS_ORIGINS` | `https://pinler.com,https://www.pinler.com` | Comma-separated website origins allowed to call the routes from a browser. `*` allows any. |
| `PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER` | none | Header holding the visitor's address behind a proxy, for example `cf-connecting-ip`. Name only a header your edge proxy sets or overwrites on every request: a visitor can send any other header with a made-up address. When the header holds a comma-separated list, the last address counts. Without it every visitor behind the same proxy shares one limit. |
| `PINLER_PUBLIC_TOOLS_MODEL_URL`, `PINLER_PUBLIC_TOOLS_MODEL`, `PINLER_PUBLIC_TOOLS_MODEL_KEY` | none | The writing model for title and description ideas: the base address of any endpoint that serves the common `/chat/completions` format (for example `http://127.0.0.1:11434/v1` for a local model), the model name, and an optional key. Without them the two tools answer HTTP 503 and the website shows them as not set up. |
| `DATAFORSEO_LOGIN`, `DATAFORSEO_PASSWORD` | none | The operator's [DataForSEO](providers.md) account for keyword difficulty. Each lookup of up to 10 keywords is one supplier call charged to that account. The tool also needs `PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT`, so an installation that holds these keys for research does not open them to anonymous visitors. |
| `PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT`, `PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT` | 300, 0 | Daily totals for the paid tools on this installation. Keyword difficulty stays off while its total is 0. |
| `PINLER_CRAWLER_ADDRESSES` | none | Outgoing addresses to publish for the crawler. |
