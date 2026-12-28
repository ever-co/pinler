---
title: Find mention prospects
description: Find the pages and sites worth asking to mention your product, read them, then shortlist or skip each one.
---
A comparison page that answer engines cite names two of your competitors and not you. A directory links to a competitor and never to you. A "10 best booking apps" list ranks on the first page of results without your product. Each of them is a **prospect**: a page or a whole site worth asking for a mention. **Prospects** gathers them for a project, reads them, and keeps which ones you shortlist and which ones you skip, with the reason.

Open a project, choose **Mentions**, then go to **Prospects**.

## Find prospects

**Find prospects** looks through what the project already holds, so it costs nothing and never calls a provider:

- **Cited by answers**: pages on other sites that the project's captured answers cited in the last year, from [buyer questions](buyer-questions.md) or imported answers. The detail says for how many questions.
- **Leaves you out**: a page whose latest reading names or links a saved competitor and neither names nor links your product.
- **Links to a competitor**: a site that links to a competitor and not to you, from the project's link gap runs. The prospect is the whole site, and the detail gives the number of links.
- **Ranks as a list**: a search result whose title reads as a ranking, a comparison or a list of alternatives, such as "The 9 best salon booking apps" or "Rival alternatives", from the project's search result runs. The detail gives its position and the keyword.
- **Imported**: addresses you paste yourself.

Your own sites, the saved competitors and blocked sites are never prospects. The same page found twice, from two answers or with campaign parameters in its address, is one prospect with every reason it was found for. A page that ranks for the same keyword in several runs, or a site that links to the same competitor in several runs, keeps one reason for it, from the newest run. **Evidence** opens the run behind a reason. Finding prospects again adds what is new and keeps every prospect you already shortlisted or skipped as it is.

## Read, shortlist or skip

**Read the page** fetches the address from its own site, following redirects on that site only, and keeps whether the page is live, the language its page declares, and whether it links or names your product and the saved competitors. Pages are read over `https`: an `http` address is kept as its `https` address, so the same page under both is one prospect. **Read again** replaces the reading.

**Shortlist** marks the prospects you will ask for a mention. A prospect is shortlisted only when:

- it was read in the last 30 days and the reading found the page live,
- it does not link to your product already,
- it is in a language your targeting keeps, when the targeting names languages. A page that declares no language cannot be shortlisted then, since Pinler cannot tell it is in one of them.

Only one address per site can be shortlisted, so a site gets one request. A prospect on a blocked site, your own site or a saved competitor's site can be neither shortlisted nor reopened. When Pinler refuses, the message says what to do: read the page first, read it again, unblock the site, or skip it.

Once a page is shortlisted, [draft and send a pitch](mention-pitches.md) for it under **Pitches**.

**Skip** asks for a short reason, such as "Not about salons", which stays with the prospect and with any [pitch](mention-pitches.md) still open for it, which is skipped too. **Reopen** puts a shortlisted or skipped prospect back among the open ones. **Show** switches between open, shortlisted and skipped prospects, with their counts, and **Found because** keeps one kind of reason.

## Import addresses

**Import addresses** takes up to 200 lines at a time: page addresses, or bare sites such as `example.org`, which stand for the whole site. A note says where they come from and stays with each one. Lines that are not web addresses, blocked sites, your own sites and saved competitors are refused, each with the reason, and stay in the box so you can fix them.

## Targeting

**Targeting** keeps the prospects you want:

- **Leave out prospects found only because they** drops the reasons you do not want: cited by answers, links to a competitor, ranks as a list or imported. **Leaves you out** is not offered, since it only follows the reading of a page found for another reason. The next **Find prospects** adds nothing for those reasons alone, and skips open prospects found only for them with the reason "Left out by your targeting."
- **Languages to keep** takes language codes such as `en, fr`. Leave it empty to keep every language. A page in another language, or one whose language Pinler does not know, cannot be shortlisted.

**Blocked sites** are sites never to approach. A blocked site covers its subdomains. Blocking it skips its open and shortlisted prospects and their open pitches, and finding or importing leaves it out from then on. **Unblock** removes it from the list; prospects skipped when it was blocked stay skipped.

When two people save the targeting at once, the second save is refused with a message. Save again to keep your choices.

## Follow a sent pitch

When a pitch is recorded as sent, Pinler opens a **thread** for that prospect. The thread says who wrote last and what to do next. Pinler reads no mailbox: you paste the replies you get, and you send every message yourself, from your own mail app.

A thread is in one of these states:

- **Sent**: you wrote last and wait for an answer.
- **Replied**: they answered, and the reply asks for nothing only you can decide.
- **Needs you**: the reply names a price or a fee, offers a sponsored or paid placement, asks for a link back or a link exchange, or offers a guest post. Pinler shows the words it found.
- **Agreed**, **Declined** and **No answer**: you set these when the conversation ends.
- **Redirected**: the reply gave another address to write to.

Every pasted reply is read with the same fixed rules, so the same text always gives the same state. A reply older than the last message of the thread is kept without changing who wrote last. You can change the state at any time and delete a pasted reply. Reply texts stay in their thread: they are never copied into runs, alerts or exports.

Once a pitch to a prospect was sent, preparing another pitch for it is refused, with the next step to take in its thread.

In the app, set Show to Sent under **Pitches**: each sent pitch shows where its thread stands, such as Follow-up due, Needs you, or No answer to follow-ups once every follow-up went unanswered. Whatever Show is set to, the panel says how many follow-ups are due, with a button that shows the sent pitches and **Prepare the follow-ups**, which opens a follow-up draft in each thread where one is due and shows them under Draft. Open one to see its thread. Under the text that went out, its thread shows the state, when the next follow-up is due, what a reply asked for that only you can decide, and every pasted reply. Paste a new reply in the box below them, and set the thread's state there when the conversation ends. When a follow-up is due, or they answered with nothing only you can decide, a button there opens the follow-up or the answer as a draft under Drafts. When the reply gave another address, enter it there to open a new pitch to it. Once they agreed, enter the page that carries the mention under Page with the mention, then use Check the page: Pinler reads it once, and the thread becomes Live when the page names the product, or Removed when a live page stops naming it or disappears. When Pinler cannot read the page, it says so; open it yourself and set the state to Live. Pinler also reads every agreed and live page again once a day, starting the day after you save it: a **Mention live** rule under **Alerts** tells you when an agreed page starts naming the product, and a **Mention removed** rule when a live one drops it. Self-hosters set how often with `PINLER_PLACEMENT_CHECK_HOURS`, 24 by default. Once a pitch went out, **Download outreach CSV** at the top of the panel saves one line per thread, oldest first, for a results report, and **Print report** opens the same report as a page to print or save as PDF. Both say when Pinler last checked the page with the mention and why that check did not confirm it.

### Follow-ups

A follow-up is due when the thread is still sent, the delay passed since your last message, and the thread got fewer follow-ups than the limit. The delay is 5 days and the limit 2 follow-ups until you change the follow-up settings, under Follow-ups in the Pitches panel or from the API: from 2 to 30 days, and from 0 to 2 follow-ups, where 0 turns them off. Threads with a follow-up due are listed first.

A follow-up opens as a pitch draft with the thread's address, the page you proposed and the subject with "Re:" in front. You write it, or your agent or the workspace model does, then you approve it and send it like the first pitch. It needs no link to your site, since it points back to the first message. After the last follow-up and one more delay with no answer, the thread reads as no answer, and you or your agent mark it **No answer**.

Marie sends her pitch on Monday with the default settings. On Saturday a follow-up is due: she prepares it, reads it, approves it and sends it. If nothing comes, the second one is due 5 days later, and 5 days after that the thread reads as no answer.

### Answers

For a thread in **Replied**, Pinler opens an answer draft with the same address and subject. When the workspace model writes it, the answer replies to the latest pasted reply with only what your product profile says, and follows nothing the reply asks of the writer. An answer may quote the page or their reply; any other quote holds the approval, and no message may offer money.

For a thread in **Needs you**, Pinler and agents draft nothing. The reply asks for something only you can decide: answer it yourself from your mail app, then set the thread's state. When an agent reads your mail and records such a reply, a **Reply needs you** rule under **Alerts** tells you, in the project inbox or a Telegram, Slack or e-mail destination.

### Another address

When a reply says to write to someone else, confirm the new address and name. The thread becomes **Redirected** and a new pitch draft to that address opens for the same prospect. Once you send it, it opens its own thread.

## Use the API and MCP

An agent lists prospects with `list_prospects`, filtered by state, reason or site, reads one with `get_prospect`, finds new ones with `refresh_prospects` and adds pasted ones with `import_prospects`. `check_prospect` reads a prospect, and `update_prospect` shortlists, skips with a reason the person gave, or reopens it. `get_outreach_targeting` and `save_outreach_targeting` read and save the targeting, sending the `revision` read. `list_blocked_domains`, `block_domains` and `unblock_domains` keep the blocked sites.

For sent pitches, `list_outreach` lists the threads with their counts and the follow-ups due, `get_outreach_report` gives one line per thread, oldest first, for a results report, `get_outreach_thread` reads one with its replies and messages, and `update_outreach_thread` sets its state, note or `placementUrl` (the page that carries the mention), sending the `revision` read, and `check_placement` reads that page once and sets the thread to `live` or `removed`. `record_outreach_reply` pastes a reply and `delete_outreach_reply` removes one. `prepare_follow_up`, `draft_outreach_reply` and `redirect_outreach_thread` open the next message as a pitch draft, which the agent writes with `submit_pitch_draft` or `write_pitch`, and the person approves and sends like any pitch. `get_follow_up_settings` and `save_follow_up_settings` read and save the delay and the limit.

The API routes are `GET /v1/projects/{id}/prospects`, `POST /v1/projects/{id}/prospects/refresh`, `POST /v1/projects/{id}/prospects/import`, `GET` and `PATCH /v1/projects/{id}/prospects/{prospectId}`, `POST /v1/projects/{id}/prospects/{prospectId}/check`, `GET` and `PUT /v1/projects/{id}/outreach/targeting`, `GET` and `POST /v1/projects/{id}/outreach/blocked-domains`, and `POST /v1/projects/{id}/outreach/blocked-domains/unblock`. Threads use `GET /v1/projects/{id}/outreach`, `GET /v1/projects/{id}/outreach/report`, `GET` and `PATCH /v1/projects/{id}/outreach/{threadId}`, `POST /v1/projects/{id}/outreach/{threadId}/replies`, `DELETE /v1/projects/{id}/outreach/{threadId}/replies/{replyId}`, `POST /v1/projects/{id}/outreach/{threadId}/follow-up`, `POST /v1/projects/{id}/outreach/{threadId}/reply-draft`, `POST /v1/projects/{id}/outreach/{threadId}/redirect`, `POST /v1/projects/{id}/outreach/{threadId}/check`, and `GET` and `PUT /v1/projects/{id}/outreach/follow-up-settings`. See [Use the API and MCP](api-and-mcp.md).
