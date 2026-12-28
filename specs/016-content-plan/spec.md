# Plan, write and publish articles from research evidence

Ravi runs a small scheduling product. He knows which searches bring buyers, because Pinler shows him the keywords, the competitors that rank for them and the AI answers that cite other sites. Turning that into articles still means a spreadsheet of headlines, a writer, a copy-paste into the blog and, months later, no idea which posts decay. With the content plan, Pinler proposes headlines from his own evidence, writes each article with its sources after he approves the headline, publishes it to his blog as a draft or live post, links it to his other pages and proposes a refresh when its clicks, rank or citations fall. He can run all of it from a coding agent through the MCP server. This feature applies constitution principles 1, 2, 4 and 6.

## US1 · Set the plan's boundaries (P1)

A project gains content settings: who the articles are for, topics to cover, topics to avoid, competitors an article must never mention or link, the language, a pace (a number of articles per day, week or month, zero to pause) and an autopilot switch. Each change raises a revision.

## US2 · Keep a headline queue (P1)

Headlines come from Pinler's suggestions, from the person, from the person's agent or from another system through the API. A headline can carry a brief of up to 5,000 characters: facts to use, points to cover or avoid, an outline. Adding is partial: each headline is inserted or skipped with a reason. Pinler skips a duplicate of an open headline, a slug already in use, a headline that differs from an open one only by a year, a headline on an avoided topic and one naming an excluded competitor. A suggestion waits for approval unless autopilot is on. The queue lists scheduled headlines in the order they will be written, prioritized first, with the pace and the counts.

## US3 · Suggest headlines from evidence (P1)

Pinler reads the project's completed keyword research, keyword gaps and autocomplete checks, ranks candidate topics by search volume against difficulty, favours queries a competitor ranks for and the project does not, and proposes headlines. Each suggestion keeps its evidence: the run, the keyword, its volume, difficulty, intent and, for a gap, the competitor and its position. A topic declined once is not suggested again.

## US4 · Write an article (P1)

For a scheduled headline Pinler researches the query (top results and their sources), drafts an outline and the article in the project's language, checks every factual claim against a cited source, adds the SEO title, description, slug and BlogPosting or FAQPage markup, and refuses to finish while a check fails. The workspace's own model writes it, or the person's agent drafts it through MCP and Pinler runs the same checks. Articles keep their versions; the person edits them in a Markdown editor and copies them as HTML or Markdown.

## US5 · Publish and keep in sync (P1)

The person connects a blog: WordPress, Ghost, Webflow, Shopify, HubSpot, Wix, Notion, a GitHub repository (a Markdown or MDX file by pull request) or any site through the content API and signed webhooks. Publishing sends the approved version only, as a draft or live post, and records the post's id so a reconnect keeps the link. A sync view shows each article's state and can resend.

## US6 · Link and maintain (P2)

A link hub lists the site's pages from its sitemap, Search Console and manual entries. Articles link to relevant pages; external links are `nofollow` unless allowed. A monthly pass adds links to newer pages, new pages are detected from the sitemap, and a refresh is proposed when Search Console clicks, a tracked rank or answer citations decline. Published articles are announced through IndexNow and their indexing is confirmed through Search Console.

## US7 · Work from an agent (P1)

Every operation above has its MCP tool. A tool that needs a key or a sign-in returns a workspace link.

## Out of scope for now

Plans, credits and billing. A link exchange between workspaces needs the maintainer's decision on safeguards first.
