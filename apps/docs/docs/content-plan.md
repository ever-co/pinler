---
title: Plan articles from your research
description: Set what the articles cover, turn keyword research, news stories and YouTube videos into headlines and keep a writing queue in order.
---

Choose **Content** in your project. Start with **What the articles cover**: who the articles are for, the topics to cover, the topics to avoid, the competitors no headline may name, the language and how many articles are written per day, week or month. Each saved change raises the settings' revision. A pace of 0 writes nothing on its own.

## Get headline suggestions

Run keyword research or a keyword gap first, under **New research**. Then choose **Suggest from research**. Pinler reads the latest completed keyword research of the project, ranks each query by its monthly searches against its difficulty, gives a query a competitor ranks for and you do not half again as much weight, and adds the best ones as suggested headlines. Each suggestion shows the query it comes from, its searches, its difficulty and, for a gap, the competitor and its position.

A query already planned, written or declined is never suggested again, and the same query for another year counts as the same query. A headline that mentions an avoided topic or an excluded competitor is not added. Without completed keyword research, Pinler asks you to run it first.

**Schedule** puts a suggestion in the writing queue. **Decline** takes it out of the plan; a declined headline can be scheduled again later, as long as no open headline uses the same wording or slug meanwhile. With **autopilot** on, new suggestions go straight to the queue.

## Add your own headlines

Open **Add your own headlines** under the writing queue and paste one headline per line, up to 100 at a time. Headlines you add go straight to the queue. Each one is checked on its own: a duplicate, a year variant of a queued headline, an avoided topic or an excluded competitor is skipped, and the reason is shown under the field. The others are added.

## Plan an article about a news story

**News stories** finds recent stories about your topic. Type the words to search for, or leave the field empty to search the first topic the site covers, and choose **Find news**. Each search is one research run of a provider that can search the news, such as SerpApi, newest stories first. Without one, the panel says where to connect it.

Each story shows its publisher, the day it came out and a link to read it. **Plan an article** puts a headline in the writing queue that reports on that story, worded like the story's title and cut at a whole word to fit 160 characters. In the queue it reads **Reports on a story from** and the publisher, with a link to the story. A story from or about a competitor your settings exclude cannot be planned, and neither can a story already in the queue. Once you decline its headline, the story can be planned again.

When Pinler writes a news article, it reads the story page first and writes from the facts the story gives, in its own words. See [let Pinler write it](content-articles.md#let-pinler-write-it).

## Plan an article from a YouTube video

**From a video** turns what a YouTube video says into an article. Paste the video's address, in any form YouTube uses (a watch page, a short link or a Short), and choose **Read the video**. Pinler reads the video's captions through a provider that can, such as SerpApi: each reading is one research run of that provider. Without one, the panel says where to connect it. A video without captions, or one whose owner keeps it off other sites, cannot be read.

The video then shows its title, its channel and how many words Pinler read, with a link to watch it. For a long video, the writer gets the first part, about 15,000 characters, and the panel says so. **Plan an article** puts a headline in the writing queue, worded like the video's title. In the queue it reads **Written from a video by** and the channel, with a link to the video. A video whose channel, title or address names a competitor your settings exclude cannot be planned, and neither can a video already in the queue.

When Pinler writes it, the writer uses only what the video says, in its own words, and puts the video's address alone on a line after the opening paragraph, where the published page shows the video. The reading is not repeated, so writing again costs no second reading.

## Keep the queue in order

The **Writing queue** lists headlines in the order articles will be written: the one being written, then the ones marked **Write it first**, then the others in the order they were scheduled. **Edit** changes the wording, the slug and the brief for the writer; a new wording or slug meets the same checks as a new headline. **Remove** declines the headline.

## From an agent or an integration

Integration keys created under **Integration keys** in the app cannot reach the content plan yet. Until they can, use the web app or a machine credential the installation provisions in `PINLER_API_KEYS`.

MCP clients use the same operations: `get_content_settings`, `save_content_settings`, `suggest_content_headlines`, `add_content_headlines`, `list_content_headlines`, `get_content_queue`, `get_content_headline`, `update_content_headline`, `schedule_content_headline`, `decline_content_headline`, `list_news_options`, `get_transcript_option` and `add_sourced_headline`. An agent can add headlines from its own research with `add_content_headlines`; each skipped item comes back with a code and a reason, so the agent can reword it and try again. To plan a news article, an agent runs a news search, lists its stories with `list_news_options` and plans one with `add_sourced_headline`. To plan an article from a video, it runs the `transcript` operation with the video's address, checks the video with `get_transcript_option` and plans it with `add_sourced_headline`.
