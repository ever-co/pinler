---
title: Site audit rules
description: Every rule of the site audit, what it finds and how to fix it.
---

{/* Written by scripts/generate-reference.mjs from crates/plugins/audit-rules-core/src/book.rs. Do not edit. */}

The [site audit](../site-audits.md) checks every page against 74 rules. A rule that looks at one page
runs as soon as the page is read; a rule that compares pages runs once the crawl is over. The audit shows each
issue with what was found, why it matters and what to do.

- **Severity**: an error or a warning lowers the health of the site; a notice does not.
- **Looks at**: one page, or the whole site.

## Answers

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `page-client-error` | error | one page | The page answers with a client error. | Bring the page back, or redirect its address with a 301 to the page that replaced it, and change the links that lead here. |
| `page-server-error` | error | one page | The page answers with a server error. | Look in the log of the server at the time of the crawl and fix the error. When it comes and goes, check the load of the server. |
| `page-no-answer` | error | one page | The page gives no answer. | Check that the name of the host resolves, that the server takes connections in time and that its certificate is valid for this name. |

## Redirects

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `redirect-chain` | warning | one page | The address redirects more than once. | Redirect the first address straight to the last one, and link to the last one. |
| `redirect-loop` | error | one page | The redirects lead back to where they started. | Change one redirect of the loop so that it leads to a page that answers. |
| `redirect-too-many` | error | one page | The address redirects more often than a crawler follows. | Redirect the first address straight to the page that answers. |
| `redirect-broken` | error | one page | A redirect names no address that can be read. | Write a complete address in the Location header of the redirect. |
| `redirect-temporary` | notice | one page | A redirect is temporary. | Use 301 or 308 when the page moved for good. |
| `redirect-away` | notice | one page | The address redirects to another site. | Make sure the redirect is meant. If the page moved within the site, redirect it there. |
| `meta-refresh` | warning | one page | The page sends visitors on with a refresh. | Replace the refresh with a 301 redirect on the server. |

## Indexing

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `page-robots-refused` | notice | one page | The rules for crawlers keep this linked page out. | If the page should be found, allow it in robots.txt. If not, stop linking to it, or allow crawling and mark it noindex. |
| `noindex` | notice | one page | The page asks to stay out of search results. | Remove noindex from the meta robots tag or the X-Robots-Tag header if the page should be found. |
| `nofollow-page` | notice | one page | The page asks crawlers not to follow its links. | Remove nofollow from the meta robots tag unless the links should not be followed. |
| `canonical-missing` | notice | one page | The page names no canonical address. | Add a link with rel="canonical" to the address the page should be found under, usually its own. |
| `canonical-several` | error | one page | The page names more than one canonical address. | Keep one canonical link, in the head of the page or in the Link header, not both with different addresses. |
| `canonical-unreadable` | warning | one page | The canonical address cannot be read. | Write a complete address, with https:// and the host, in the canonical link. |
| `canonical-other-site` | warning | one page | The canonical address is on another site. | Point the canonical link at this site, unless the page is a copy of the other one on purpose. |
| `canonical-elsewhere` | notice | one page | The page names another page as canonical. | That is right for copies and variants. Otherwise let the page name its own address. |
| `canonical-broken` | error | the site | The canonical address leads to a page that does not work. | Point the canonical link at a page that answers 200. |
| `canonical-to-redirect` | warning | the site | The canonical address redirects. | Point the canonical link at the address the redirect leads to. |
| `canonical-to-noindex` | warning | the site | The canonical address leads to a page that asks to stay out of search results. | Point the canonical link at a page that may be shown, or remove noindex from that page. |
| `canonical-chain` | warning | the site | The canonical page names yet another canonical address. | Point the canonical link straight at the last page of the chain. |

## Titles

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `title-missing` | error | one page | The page has no title. | Add a title element to the head of the page that says what the page is about. |
| `title-several` | warning | one page | The page has more than one title. | Keep one title element in the head of the page. |
| `title-too-long` | warning | one page | The title is longer than 60 characters. | Shorten the title to 60 characters, with the most important words first. |
| `title-too-short` | notice | one page | The title is shorter than 15 characters. | Describe the page in the title with a few more words. |
| `title-duplicate` | warning | the site | Several pages have the same title. | Give each page a title of its own. |

## Descriptions

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `description-missing` | warning | one page | The page has no description. | Add a meta description that sums up the page in one or two sentences. |
| `description-several` | warning | one page | The page has more than one description. | Keep one meta description in the head of the page. |
| `description-too-long` | notice | one page | The description is longer than 160 characters. | Shorten the description to 160 characters. |
| `description-too-short` | notice | one page | The description is shorter than 50 characters. | Write one or two full sentences about the page. |
| `description-duplicate` | notice | the site | Several pages have the same description. | Write a description of its own for each page. |

## Headings

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `h1-missing` | warning | one page | The page has no main heading. | Add one h1 heading at the top of the main content. |
| `h1-several` | notice | one page | The page has more than one main heading. | Keep one h1 heading and turn the others into h2. |
| `heading-skipped` | notice | one page | A heading skips a level. | Use heading levels in order: an h3 follows an h2, not an h1. |
| `heading-empty` | notice | one page | A heading has no text. | Give the heading a text, or use another element if it is only for looks. |

## Content

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `content-thin` | warning | one page | The page has fewer than 200 words of text. | Add text that helps visitors, or merge the page with a related one and redirect it. |
| `language-missing` | notice | one page | The page does not say its language. | Add the lang attribute to the html element, such as lang="en". |
| `charset-missing` | notice | one page | The page does not name its character set. | Name it in the Content-Type header, or with &lt;meta charset="utf-8"&gt; at the start of the head. |
| `content-duplicate` | warning | the site | Several pages have the same text. | Merge the pages, or let the copies name the original as their canonical address. |
| `content-near-duplicate` | notice | the site | Several pages have nearly the same text. | Make each page say something of its own, or merge them. |

## Links

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `link-without-text` | warning | one page | Links have no text. | Give each link a text, or an aria-label, or a description on the image inside it. |
| `link-unreadable` | warning | one page | Links name an address that cannot be read. | Write complete, correct addresses in the href of these links. |
| `links-too-many` | notice | one page | The page has more than 1,000 links. | Keep the links that help visitors, and split long lists over several pages. |
| `links-nofollow-inside` | notice | one page | Links to pages of the site are marked nofollow. | Remove rel="nofollow" from links within the site. |
| `page-dead-end` | notice | one page | The page links to no other page of the site. | Link to related pages, or at least to the start page. |
| `page-deep` | notice | one page | The page is more than four links away from the start. | Link to the page from a page closer to the start, or from the navigation. |
| `page-orphan` | warning | the site | No link of the site leads to the page. | Link to the page from related pages, or remove it from the sitemap if it is gone. |
| `link-broken` | error | the site | A link leads to a page that does not work. | Point the link at a page that works, or bring the page back. |
| `link-to-redirect` | notice | the site | A link leads to an address that redirects. | Point the link straight at the page the redirect leads to. |
| `page-one-link` | notice | the site | Only one link of the site leads to the page. | Link to the page from more related pages. |

## Images

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `image-without-description` | warning | one page | Images have no description. | Describe each image in its alt attribute. An image that is only for looks gets alt="". |
| `image-without-size` | notice | one page | Images do not name their width and height. | Add width and height to each img element. |

## Languages

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `hreflang-invalid` | warning | one page | A page in another language names a language code that does not exist. | Use codes such as en, de-AT or x-default. |
| `hreflang-no-self` | warning | one page | The page names its pages in other languages, but not itself. | Add a link with rel="alternate" and the page's own language that leads to its own address. |
| `hreflang-no-return` | warning | the site | A page in another language does not name this page in return. | Let every page of the set name all the others, itself included. |
| `hreflang-broken` | error | the site | A page in another language does not work. | Point the alternate link at a page that answers 200. |

## Sitemaps

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `sitemap-broken-page` | error | the site | The sitemap names a page that does not work. | Remove the page from the sitemap, or bring it back. |
| `sitemap-redirect` | warning | the site | The sitemap names an address that redirects. | Name the address the redirect leads to instead. |
| `sitemap-not-indexable` | warning | the site | The sitemap names a page that may not be shown in search results. | Remove the page from the sitemap, or let it be found. |
| `sitemap-missing-page` | notice | the site | The page is not in the sitemap. | Add the page to the sitemap. |
| `sitemap-none` | notice | the site | The site has no sitemap. | Publish a sitemap and name it in robots.txt. |
| `sitemap-unreadable` | error | the site | A sitemap cannot be read. | Fix the sitemap so that it answers 200 with valid XML of at most 50,000 addresses and 50 MB. |
| `robots-missing` | notice | the site | The site has no robots.txt. | Publish a robots.txt, at least with the address of the sitemap. |
| `robots-unreachable` | error | the site | robots.txt gives no answer or a server error. | Make robots.txt answer 200, or 404 when there are no rules. |
| `robots-no-sitemap` | notice | the site | robots.txt names no sitemap. | Add a line Sitemap: with the full address of the sitemap. |

## Data for machines

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `structured-data-broken` | error | one page | A block of data for machines cannot be read. | Fix the JSON of the block, for example a missing comma or quote. |
| `sharing-missing` | notice | one page | The page has no complete preview for sharing. | Add the meta tags og:title, og:description and og:image. |

## Speed

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `page-slow` | warning | one page | The page took more than one second to answer. | Find what the server does before it answers: queries, calls to other services, a missing cache. |
| `page-heavy` | warning | one page | The HTML of the page is larger than 1 MB. | Move data out of the HTML, load long lists in parts, and remove what is not shown. |

## Experience

| Rule | Severity | Looks at | Finds | How to fix |
| --- | --- | --- | --- | --- |
| `page-not-secure` | warning | one page | The page is not served over HTTPS. | Serve the site over HTTPS and redirect every http address to it. |
| `mixed-content` | error | one page | A secure page loads files over plain HTTP. | Load every file of the page over https. |
| `viewport-missing` | warning | one page | The page does not set a viewport for phones. | Add &lt;meta name="viewport" content="width=device-width, initial-scale=1"&gt; to the head. |
| `address-long` | notice | one page | The address is longer than 115 characters. | Use a shorter address with a few words, and redirect the long one. |
