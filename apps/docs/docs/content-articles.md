---
title: Write and approve articles
description: Hand Pinler an article for a queued headline, fix what its checks find and approve the exact version you read.
---

Every headline in the writing queue can get one article. You write it, or your agent writes it, and Pinler checks it against your content settings before anyone approves it. An approved article is ready to [publish](content-publishing.md), or to copy into your site by hand.

## Add an article

In **Content**, choose **Add article** on a headline in the writing queue. The title and slug start from the headline. Write a meta description, paste the article in Markdown and list the pages it relies on, one URL per line. The title is the page heading, so the body uses `##` for its sections. **Save the draft** stores the first version, runs the checks and moves the headline out of the queue.

## What the checks look at

A check marked **To fix** holds the approval:

- the article, its title or its meta description names a competitor your settings exclude, or a topic they avoid;
- a link uses something other than http, https or mailto, or the body embeds a script, a frame, a form or an event handler;
- the meta description is empty;
- an article about a [news story](content-plan.md#plan-an-article-about-a-news-story) does not link that story.
- an article [from a video](content-plan.md#plan-an-article-from-a-youtube-video) does not show that video: its address, in any form, alone on a line or as a link.

A check marked **Worth a look** is shown and left to you: a title past about 60 characters, a meta description outside 70 to 160 characters, fewer than 300 words, a top heading in the body, a long article without sections, the headline's query missing from the title and the first 100 words, a paragraph that gives a figure with no link while the article lists no source, or no link to another page of your site while your site has [pages to link to](#link-to-your-own-pages).

## Edit and approve

Open an article under **Articles** to see its checks, its meta description and its body. **Edit** saves a new version; every version is kept under **Earlier versions**. **Approve version N** approves exactly the version on your screen: if someone saved a newer one meanwhile, Pinler refuses and asks you to read it again. The checks run once more at approval against your current settings, so a competitor you excluded since the draft was written still blocks it. Editing an approved article returns it to draft.

**Copy Markdown** copies the body. **Copy structured data** copies the article's BlogPosting data, ready for a `<script type="application/ld+json">` tag.

## Add a cover image

**Find a cover**, in an open article, searches Wikimedia Commons for photos under a licence any site may use: public domain, CC0, CC BY and CC BY-SA. It searches the headline's query until you type other words, and shows up to 24 photos at least 600 pixels wide. Choose one, say what it shows in the alt text (Pinler starts from the file's own description), then **Set as cover**. Pinler reads the photo again from its Commons page, so its licence and credit always come from the source.

A new cover is a new version, and so is **Remove the cover**: approve it before it goes out. The cover then travels with the article to the content API, the webhook events, the structured data, the GitHub repository files and the WordPress and Ghost posts ([publishing](content-publishing.md)). When its licence asks for a credit, show the credit next to the image. Pinler sends it as the caption to WordPress and Ghost.

## Add a video

**Add a video**, in an open article, finds YouTube videos for the headline's query, or for the words you type. The search runs as one research run of a connected provider that can search videos, such as SerpApi, so it counts against the monthly allowance like any other search. Without such a provider, paste the address of a video instead: Pinler reads its title and channel from YouTube, which costs nothing.

Choose a video, pick the section it goes after, then **Add to the article**. Pinler puts the video in the Markdown as a link alone on its line, `[Title](https://www.youtube.com/watch?v=...)`, and sites show that line as a player ([publishing](content-publishing.md#videos-in-published-articles)). A video from a channel, or with a title, that names a competitor the content settings exclude cannot be chosen. Adding a video is a new version to approve, and you can move or remove its line in the editor like any other text.

## Add a mini-tool

A mini-tool is a small calculator, generator or checker that visitors use on the page, such as a no-show cost calculator under an article about salon no-shows. Tools like that earn links and bring visitors back. In an open article, choose **Add a mini-tool**, give it a name that screen readers read out and a height, and paste its HTML: only what goes inside the page body, with its styles and script. **Save the tool** stores a new version to approve, and the article shows the tool running, so you can try it before approving.

The published page shows the tool right after the opening paragraph, in a frame cut off from your site: it cannot read your site's cookies or pages, fetch data or files from the internet, submit a form, open a popup or keep data in the browser. It works only with what the visitor enters. Before you approve, the checks say what would not work there and what could send the visitor's input to another site:

- **To fix:** a whole page with its own `<html>` or `<body>`, a script, style sheet or image loaded from another site, a call to the network, browser storage or cookies (the frame refuses them, which stops the script), and a script or refresh tag that moves the frame to another address.
- **Worth a look:** a form (it is never submitted, so work out the result when a field changes or a button is pressed), alert, confirm or prompt boxes, and links to other sites, which open inside the small frame.

The frame cannot stop everything: a script can move the frame itself to another address and take along what a visitor typed. The checks look for the usual ways to write that, and a script that hides it gets past them. So before you approve a tool somebody else wrote, read its code and try it.

The article shows the tool running only while none of its checks is marked to fix.

The tool's name and text count for the excluded competitors and avoided topics like the article. **Change the tool** saves a new version, and **Remove the tool** takes it off, which is a new version too.

Pinler can also write the tool with a [writing model](#let-pinler-write-it) your workspace connected. Choose **Write it for me**, say in one line what the tool should do, such as "a tip calculator for salon bookings", then **Write it with Claude**. It spends tokens on your model account. The writer works from the article as it stands: it writes in the article's language, uses only the facts the article and your line give, and lets the visitor enter any figure they leave out. The panel says the tool is being written, and a minute or two later it shows the tool running in a new version written by Pinler, so you can try it before you approve the article. Nothing goes out until you approve and publish it, and the panel says how many tokens the attempt used when the model reports it.

The written tool goes through the same checks as one you paste. When a check marked to fix finds something, such as a call to the network, Pinler leaves the article as it was and says why in the panel: ask again, with a clearer line if needed. Warnings stay on the new version for you to read. One tool is written at a time for an article. You can keep editing the article meanwhile, and the tool lands on the latest version, but if someone sets or removes the tool by hand before it lands, Pinler keeps their change and says so. A tool that was being written when the server restarted is marked as interrupted rather than retried, so a call that may already have spent tokens is never repeated without you.

## Let Pinler write it

Pinler writes an article with a language model your workspace connects with its own key. Open **Providers**, find **Writing models**, open **Claude** and save your API key. The model field is optional: empty means `claude-opus-5-5`. Every article spends tokens on that account, and nothing Pinler writes is approved without you.

Then choose **Add article** on a headline in the writing queue and **Write it with Claude**. The headline shows that it is being written, and the draft lands under **Articles** a minute or two later, written by Pinler and checked like any other. The writer follows your content settings: the audience, the topics to avoid, the competitors never to name and the length rules.

The writer cannot check facts on the web yet, so it leaves out statistics, prices, quotes and links to other sites. Add the sources while you review the draft, with **Edit**. It does link to your own pages: the ones from [Pages to link to](#link-to-your-own-pages) that fit the headline.

For a headline about a news story, Pinler reads the story page before it writes: it asks the site's robots.txt first, and reads public pages only. The writer reports on the story with the facts it gives, quotes at most one short sentence of it and links it once, with the publisher's name in the link. The story is listed as the article's source. If the page cannot be read, for example behind a subscription or refused by robots.txt, the attempt fails with that reason and no tokens are spent: pick another story or write the article yourself.

For a headline from a YouTube video, the writer uses what the video says as Pinler read it when the headline was planned, so writing again reads nothing twice. It writes from the facts the video gives, quotes at most one short sentence of it, says which channel the video comes from and puts the video's address alone on a line after the opening paragraph. The video is listed as the article's source.

If an attempt fails, the headline goes back to the queue with the reason under it, for example a refused key or a rate limit. Ask again once it is fixed. A draft that Pinler started and the server restarted in the middle is marked as interrupted rather than retried, so a call that may already have spent tokens is never repeated without you.

An installation can give every team workspace a shared key with `ANTHROPIC_API_KEY`, and a default model with `ANTHROPIC_MODEL`. Another writing model can be added as an operator module listed in `PINLER_WRITER_MODULES`.

## Link to your own pages

Links between your own pages help readers find more of your site, and help search engines see how its pages relate. **Pages to link to**, in **Content**, lists the pages Pinler can link to. **Read the sitemaps and Search Console** reads the sitemaps your site declares in robots.txt, or `/sitemap.xml`, up to 100 pages, and, when Search Console is connected under **Providers**, the 500 pages Google showed most in the last four weeks with their clicks. Read them again whenever your site changes: pages already listed keep their name and whether you left them out. **Add a page** adds one by hand. Your published articles are always linked to, without being listed.

Each article then shows up to five pages that fit it under **Pages to link to**: the pages sharing the most words with its query, its title and its section headings, then the most clicked. Pages it already links to are skipped. **Copy the link** copies a Markdown link to paste where it helps the reader. **Leave out** keeps a page out of the suggestions and the checks, for example a careers page.

## Keep links and articles current

**Read again** under **Pages to link to** reads the sitemaps and Search Console every week or every month, the same read as the button, and the panel says when the next one is due. Each read, by hand or on the schedule, is kept with what it found: the panel shows the last one, with the pages it added and the ones that left the sitemaps.

A page first found in the sitemaps that a full read no longer lists is marked **Not in the sitemaps** and no longer suggested. It is not deleted: it keeps its name and comes back when the sitemaps list it again. A read counts as full only when every sitemap answered and the site lists 100 pages or fewer, so on a larger site no page is marked. Pages added by hand or found in Search Console are never marked.

**Articles to update** lists published articles worth a new version:

- articles that could link to pages Pinler found after they went out, or to articles published since, with up to three pages each and **Copy the link**. The 200 oldest published articles are looked at.
- with Search Console connected, articles that had at least 20 clicks in the four weeks before the last 28 days and kept at most 70% of them, such as 18 clicks against 52. The clicks are read with the pages to link to.

**Open** shows the article to edit. A new version goes through the checks and approval again before it replaces the published one.

## Links to other sites

Links to other sites are followed by default. To mark them `rel="nofollow"`, edit the content settings, under **What the articles cover**, and tick **Mark links to other sites nofollow**. Links to the project's domain and its subdomains stay followed, and so do links to the sites listed under **Sites whose links stay followed**, for example a partner whose pages you vouch for.

The choice applies wherever Pinler turns an article into HTML: the posts it sends to WordPress and Ghost, and the `html` field of the content API and the webhook events. It applies from the next post or read, so a post already sent changes when the article is published again or the post is sent again. Markdown keeps plain links: the Markdown of the content API and the files of the GitHub repository carry no `rel`.

## From an agent

An agent reads what the article must follow with `get_article_brief`: the query and its evidence, the audience, the topics to cover and avoid, the competitors never to name, the length rules, the pages of the site to link to and plain instructions. It hands the article back with `submit_article_draft` and gets the checks in the answer. `update_content_article` saves a new version from the revision it read, and `list_content_articles`, `get_content_article`, `list_content_article_versions` and `get_content_article_version` read them. `approve_content_article` takes the content hash of the version the person read, so an agent approves only after the person said yes to that version.

`set_article_tool` sets the mini-tool an agent wrote, and the answer carries the checks and `toolPage`, the page the tool runs in, to preview it. `remove_article_tool` takes it off. `write_article_tool` asks Pinler to write the tool from a one-line description with a connected writing model, once the person agrees to spend the tokens. The agent then reads the article with `get_content_article` until its `toolWriting` is done, with the version that holds the tool, or failed, with the reason and the checks that stopped it.

`search_cover_images` finds photos for an article's cover, `set_article_cover` sets the one the person chose with its alt text, and `remove_article_cover` takes the cover off. Each change is a new version for the person to approve.

For videos, an agent starts a search with `run_research`, the `videos` capability and a `query`, follows it with `get_run`, then reads the videos with `list_video_options`. `read_video` reads a pasted address. A video whose `excludedCompetitor` is set is never offered. The agent adds the chosen one by putting its address alone on a line with `update_content_article`.

An agent can also hand the writing to Pinler: `list_content_writers` shows which models the workspace connected, `write_content_article` asks Pinler to write a scheduled headline once the person agrees to spend the tokens, and `get_content_writing` follows it until the draft lands or the attempt fails.

`list_content_link_pages`, `add_content_link_page`, `update_content_link_page` and `refresh_content_link_pages` keep the pages to link to, and `get_content_link_suggestions` gives the pages that fit an article. `list_content_link_refreshes` lists the past reads, `save_content_settings` with `linkRefreshDays` (0, 7 or 30) sets the schedule, and `list_content_updates` gives the articles to update.

Integration keys cannot reach drafts yet, the same as the content plan. They can read [published articles](content-publishing.md). Use the web app or a machine credential the installation provisions in `PINLER_API_KEYS`.
