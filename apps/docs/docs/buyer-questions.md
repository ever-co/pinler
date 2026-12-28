---
title: Track buyer questions
description: Ask the questions buyers put to answer engines on a schedule, then read the pages those answers cite.
---
A buyer who has never heard of your product asks an answer engine something like "Which salon booking app is best for a small team?". The answer names a few products and cites a few pages. **Buyer questions** keep that list of questions for a project, ask them on a schedule, and gather every page the answers cite so you can see where your product is missing.

Open a project and choose **Mentions**.

## Write the questions

Type up to 50 questions, one per line, each up to 300 characters, the way a buyer would ask them. Leave your product's name out. A question that names the product shows whether an engine remembers you, while the questions on this page measure whether it finds you. Two questions that differ only in case, punctuation or a year are kept once.

**Suggest questions** proposes questions from three sources:

- the project's keyword research, question-shaped keywords first,
- the categories of the [product profile](submissions.md), such as "What is the best salon booking software?",
- the saved competitors, such as "What are the best alternatives to acme.com?".

Suggestions are never saved on their own. **Add** puts one in the list, **Add all** puts in every one that is not there yet, then **Save questions** keeps the list. A suggestion that names the product, or one already in the list, is left out. Outside English, keywords stay as they were typed.

Name up to 10 competitors by their site, such as `acme.com`. Pinler keeps the site's host, so `https://www.acme.com/pricing` and `acme.com` are the same competitor. Answers are read against these sites: a cited page on one of them counts as a competitor's page.

Removing a question that is asked on a schedule pauses its schedules when you save. They stay under **Schedules**, where you can resume them.

When two people edit the list at once, the second save is refused with a message. Cancel, open the list again, then save.

## Ask them on a schedule

Once questions are saved, **Ask them on a schedule** picks a live answer route and how often to ask. Only routes connected under [Providers](providers.md) that ask an engine live are offered. An import route only records an answer you already have, so it cannot be scheduled. The default is every 2 weeks.

**Preview the runs** says how many new schedules this makes, how many runs they make every 30 days, and what one run cost before on this route when Pinler has comparable runs. The preview schedules nothing and uses no supplier credits; like every estimate, it is kept with the project's estimates. Nothing is scheduled until you press **Schedule N questions**. For example, 12 questions asked every 2 weeks make about 26 runs every 30 days. Pinler fills each run's question, your brand name (from the product profile, or the project name) and the competitor sites. A question already asked on that route with the same settings is not scheduled twice. After you rename the product or change the competitors, scheduling again keeps each existing schedule and its timing, and gives it the new name and sites.

Each scheduled question shows under **Schedules** and the **Watchlist**, where it can be paused or run at once. The list of questions shows the routes that ask each one and how often.

## Read the pages answers cite

**Pages answers cite** lists every page the project's captured answers cited in the last 30, 90 or 365 days, the page cited for the most questions first. Captured answers include scheduled runs and imported ones. Each page shows how many times and for how many questions it was cited, the engines that cited it, when it was last cited, and the questions themselves. **Latest answer** opens the run evidence behind it.

**Whose page** narrows the list to your site, competitors' sites or other sites. Other sites are usually where a mention can still be earned: reviews, comparisons, lists and guides.

**Read the page** fetches the page from its own site and keeps what it found:

- whether it links to your product's site or repository, or only names it,
- which saved competitors it links or names.

A page that names or links competitors and leaves your product out is marked **Leaves you out**. That page is the first place to ask for a mention. A page whose site answers that it no longer exists reads as gone. A page that refuses, times out or is not a web page reads as unreadable. Pinler reads only https pages, so an http page always reads as unreadable; open it to read it yourself. **Read again** replaces the earlier reading.

## Use the API and MCP

An agent reads the list with `get_buyer_questions` and saves the whole list with `save_buyer_questions`, sending the `revision` it read, or 0 before the first save. `suggest_buyer_questions` proposes questions without saving them. `track_buyer_questions` without `confirm` schedules nothing and returns the preview; the agent shows it to the person before calling it again with `confirm: true` and the `revision` the preview returned, since every scheduled run can cost money. If the list was saved again since the preview, the confirm is refused and the agent previews again. `list_cited_pages` lists the cited pages with the same filters, and `check_cited_page` reads one.

The API routes are `GET` and `PUT /v1/projects/{id}/buyer-questions`, `POST /v1/projects/{id}/buyer-questions/suggestions`, `POST /v1/projects/{id}/buyer-questions/track`, `GET /v1/projects/{id}/cited-pages` and `POST /v1/projects/{id}/cited-pages/{pageId}/check`. See [Use the API and MCP](api-and-mcp.md) and [Measure answer visibility](answer-visibility.md).
