---
title: Submit a product to lists and directories
description: Describe the product once, see where it fits and prepare each entry in the destination's own format.
---

Choose **Submissions** in your project. Fill in the product profile: its name, kind, a one-line summary written the way a list entry describes the product, a longer description, links, licence, pricing and categories. Every entry Pinler prepares is built from this profile, and each change to it raises its revision, so a prepared entry always names the profile it came from.

If the profile has a GitHub repository, choose **Read GitHub facts**. Pinler reads the public star count, creation date, licence and releases, and shows when it read them. Lists that publish a floor, such as a minimum number of stars or a minimum age, are checked against these facts.

## See where it fits

**Where to list it** ranks the destinations that take this kind of product: curated lists on GitHub, registries, directories and launch platforms. Each one says why it was ranked: the topics it shares with your categories, how many outside pull requests it merged in the 90 days before its last measurement, whether Pinler can send the entry after you approve it, you send it yourself or your agent publishes it to a registry, and which of its published requirements your product meets. A directory or registry whose own site the AI answers in this project cited in the last 90 days ranks higher, and says how many times: a listing there is one those answers can see. Lists on GitHub are left out of this count, since GitHub hosts every list. When a rule is not met yet, it says what is missing and, for an age rule, the date from which the product qualifies.

A destination with a site of its own also shows that site's authority and reach once you measure it: its referring domains and its estimated visits a month, each with the day it was read. **Measure** appears when a configured provider reads backlinks and domains. It shows what the two metered runs reserve, and starts them only when you confirm. The runs are ordinary research runs of the project, so they also appear under its runs. The figures never change the default ranking: a large site is not always the right place for a product. **Rank by** lets you put them first when that is what you want: **Authority** orders measured sites by referring domains, **Reach** by visits a month, and destinations without that figure follow in their usual order, since Pinler never guesses a figure. Lists on GitHub have no site of their own and show no figures.

**Cited sites without a playbook** lists the sites those answers cited in the last 90 days that the catalog does not cover yet, with how many times each one was cited. Sites that already have a playbook, GitHub and your product's own sites are left out. Pinler never adds one to the catalog by itself: when a site takes listings, propose a playbook for it as described in [The destination catalog](#the-destination-catalog). The panel stays hidden while there is nothing to review.

**Lists your lists link to** names the GitHub lists that the curated lists you prepared entries for link to, such as a "Related lists" section, with the lists that link to each one; the most linked come first. Pinler reads a list's file to place your entry anyway, so it notes the linked lists then and reads nothing more for this panel. A list counts when its repository is named like a curated list ("awesome-..."), and each entry's newest preparation decides what it links to, so refreshing an entry updates the panel. Lists that already have a playbook and your product's own repository are left out, and so is the index of lists that the awesome badge links to, because it takes lists only. Like cited sites, a list enters the catalog only through a proposal you make.

## Plan a campaign

A campaign turns the ranking into a list you work through at a steady pace. Choose **Plan a campaign**, then how to rank (fit, authority or reach), how many destinations to aim at (25 by default), and how many entries may go out each day or each week. Pinler proposes destinations from the top of that ranking, leaving out those that already have an open entry, those whose published requirements the product does not meet, and those that take no entries.

Approve the proposed targets one by one or all at once, and drop the ones you do not want. Saving the campaign again refreshes only the proposed targets: the ones you approved or dropped stay as you left them, in the new ranking's order. Approving a target never approves its entry: each entry is still prepared and approved on its own before anything is sent.

**Due now** shows the approved targets whose entry has not gone out, in ranking order, as many as the pace allows. With a pace of 3 a day and one entry sent in the last 24 hours, two targets are due. Every entry sent for the product counts, whether it went through the campaign or not. Each due target says what it needs next: prepare the entry, review and approve it, or send it. A paused campaign keeps its targets and has nothing due until you resume it.

## Prepare an entry

Choose **Prepare entry**. Pinler reads the destination as it is now and prepares the exact change without writing anything: for a list, the line in the list's own format and where it goes; for a list that keeps one file per entry, the file and its content; for an issue or a form, the text to paste. It also prepares the pull request title and body and the destination's checklist.

Problems are listed above the entry. Choose the section of the list when Pinler asks for one, and rewrite the entry if you want different words. For a list that takes one line per product, you rewrite that line, and for the MCP registry, the description of your server. For a list that takes a file per product, an issue or a form, you write the summary that destination shows, so each one can get wording that fits its rules while your profile keeps its own. **Check the list again** prepares it once more against the current list, for example after other entries were merged. Pinler warns you when the list already mentions the product, and records earlier pull requests for the same project so you can see a previous refusal before trying again.

When the workspace connected a writing model under **Providers**, the rewrite panel offers **Write it with** that model. It writes the summary from your product profile only, within the destination's length limit and following its checklist, on your own key. The text lands in the box for you to read and edit, and nothing changes until you choose to use it, which clears an earlier approval like any other edit. Destinations that refuse generated text never get the offer.

Some directories have a public search. For those, Pinler searches the directory each time it prepares the entry, and looks in the results for your website, your repository or the page the directory gives the product. It never matches on the product name alone, since a results page repeats the name you searched for. When it finds the product, the entry shows a duplicate and cannot be approved, so you do not send it twice. When the search cannot be read, the entry keeps its approval and the draft says so.

A destination that asks contributors to say how an entry was written gets a line saying the entry was prepared with Ever Pinler from your profile. A destination that refuses generated text gets an entry made only of the words in your profile.

**Skip this destination** records that you decided not to submit. **Withdraw** closes a draft. A destination keeps one open submission per project, and a closed one can be prepared again.

## Approve and send an entry

When the entry reads right and no problem is listed, choose **Approve this entry**. The approval records the exact version you saw: if you rewrite the entry, change the section or the list changes when Pinler checks it again, the entry returns to draft and needs a new approval. A destination that takes no submissions cannot be approved.

An approved entry can be sent three ways:

- **By Pinler, from your GitHub account.** Some lists let Pinler open the pull request. Once a GitHub account is connected under **Workspace providers**, their entries show **Send from @login**. Pinler forks the list with that account, writes the approved entry on a branch of its own and opens the pull request. Just before writing, it reads the list again: if the list changed since your approval, the entry returns to draft for a new look. An interrupted send looks for the pull request it may already have opened before it tries again, so a list never gets the same entry twice. When GitHub refuses the account, or after five failed tries, the entry is marked **uncertain** with the reason. Choose **Try again**, or record the address if the pull request is already open.
- **From your coding agent.** Ask it to send the entry. It reads the entry with `get_submission_handoff`, which gives the branch name, the file, the line and the pull request text, then opens the pull request or issue with the GitHub login already on your machine and records the address with `record_submission_result`.
- **By hand.** Choose **Send it yourself on GitHub**. For a list that keeps one file per entry, the new file is filled in for you; for an issue, the title and body are; for a list in one file, GitHub opens the file to edit and you paste the entry at the line shown. Then paste the address of the pull request or issue under **Pull request address** and choose **Record it**.

Pinler refuses an address that is not on the destination's own repository. Recording the same address twice changes nothing.

### Connect GitHub

Under **Workspace providers**, open **Manage GitHub** and paste a classic token with the `public_repo` scope. A fine-grained token cannot open pull requests on lists you are not a member of, so Pinler refuses one. Pinler keeps the token encrypted and uses it only for entries you approve and send from the app. **Disconnect** forgets it; entries already sent stay open on GitHub.

Pinler sends new entries slowly: one per GitHub account in 24 hours by default, so a list never sees a burst from one person. Self-hosters change the number with `PINLER_SUBMISSION_SENDS_PER_DAY`. Storing the token needs `PINLER_CREDENTIALS_SECRET`, the same secret that protects provider settings.

### Publish an MCP server to the official registry

The official MCP registry takes a server only from the GitHub login that owns its repository, so Pinler prepares the entry and your coding agent publishes it. Pinler names the server after the profile's GitHub repository, as `io.github.<owner>/<repository>`, and prepares the fields of `server.json` that come from the profile: the name, the description, the repository and the website. The description is the profile summary, up to 100 characters, and you can rewrite it. When the registry already lists the server, the entry shows a duplicate: publish a new version from the server's own release instead.

Once the entry is approved, ask your agent to publish it. `get_submission_handoff` gives the steps: add the ownership marker to the package, run `mcp-publisher init` and copy the prepared fields into `server.json`, sign in with `mcp-publisher login github`, then run `mcp-publisher publish`. The agent records the registry address of the server, which Pinler accepts only for the prepared name on the official registry. The same steps are under **Publish it yourself** on the entry, and **Registry address** takes the address when you publish by hand.

## Follow a sent entry

Once the address is recorded, Pinler reads the pull request or issue on GitHub every few hours. A merged pull request, or an issue closed as completed, marks the entry **accepted**. Any other close marks it **declined**, and the destination can be prepared again. When a maintainer asks for changes or leaves a comment, the entry moves to **needs you**, with a link to that comment. Answer on GitHub, then choose **Check now** to read it again at once. Once you have answered a comment, the entry goes back to sent. A request for changes keeps it at needs you until that maintainer reviews the pull request again.

A server published to the MCP registry is read on the registry on the same schedule. The entry stays sent until the registry lists the server, then reads **listed**. If the registry deletes the server later, the entry moves to **removed** and the registry can be prepared again.

For a directory with a submission form, record the address of the product's page on the directory's own site. Pinler reads that page on the same schedule and marks the entry **listed** once it mentions the product's name, website or repository. If the page goes away later, the entry moves to **removed**. When the form only answered with a confirmation page, record that first, then record the listing page under **Listing page address** once the directory shows the product. The form's own page always counts as a confirmation. If you recorded the wrong page of the directory, record the right one: it replaces the first until the entry is listed. Pinler reads only pages on the directory's own site and never follows a redirect elsewhere.

While the entry is listed, Pinler also notes the page's first link to the product's website or repository. The entry says whether search engines can follow that link, or whether the directory marked it nofollow, ugc or sponsored so they may not count it, and says so too when the page has no such link. When the directory changes the link, the change is kept in the entry's history. If the listing page asks search engines not to index it, through a robots meta tag or an X-Robots-Tag header, the entry says so: search results will not show that page, even when its link can be followed.

To hear about a removal, enable a **Listing removed** rule under **Alerts**: each removal raises one alert in the project inbox and in any alert destination you chose. For one message a week instead, enable **Weekly submissions summary**: it lists every entry whose state changed that week.

A sent entry cannot be withdrawn in Pinler, because it stays open on the destination. Close it on GitHub and the next check records it as declined.

A removed or declined entry shows **Try instead**: up to three other destinations from the same ranking as **Where to list it**, those of the same kind first. A destination the project already has an entry for, whose published requirements the product does not meet, or that needs a listing elsewhere first is left out. **Prepare entry** prepares the replacement and opens it.

Self-hosters set how often each sent entry is read with `PINLER_SUBMISSION_CHECK_HOURS`, 6 by default.

## Report the results

Under the progress counts, Pinler shows your product's own site the same way as a destination's: its referring domains and visits a month as they stood when your first entry went out, the newest figures, and how many referring domains it gained or lost since. The site is the product's website from its profile, else the project domain. **Measure** reads it again with the same two metered runs, after showing what they reserve. Measure it before the first entry goes out, so there is a figure to compare with later. `get_submission_summary` returns the same figures as `ownSite`.

**Download CSV** at the top of the Submissions list saves one line per entry, oldest first: the destination, where the entry stands, the address it was sent or listed at, when it was prepared and first sent, since when it has been in its current state, and when Pinler last checked it. For a live listing it also says whether the page links to your product with a link search engines follow, one they may skip, or none, and whether search engines may index the page. Spreadsheet apps open the file with accents intact, and no cell runs as a formula. An agent reads the same lines with `get_submission_report`.

**Print report**, beside it, opens the same report as a page of its own: the product name, how many entries stand in each state, your product site's figures once it has been measured, and one row per entry with who sent it and its address. Under "listed", a live listing's row says whether its page links to your product with a link search engines follow, and whether the page asks to stay out of search results. The site figures state the readings before the first entry went out and the newest ones, without the advice to measure. **Print or save as PDF** prints it on a light page without the buttons, or saves it as a PDF to share.

### Share the report with a client

**Share report** gives someone outside the workspace a read-only link to the same table. Choose how long it works, from one day to 30 days, then **Create link** and copy it at once: Pinler keeps only a fingerprint of the link, so it is shown this one time. Whoever opens it sees the product's name and one-line summary, the figures read on its site, the entries and the date the link stops working, and nothing else from the workspace. They need no account.

**Badge** puts your listings in a README or on a website. Choose **Turn on the badge**, then copy the Markdown or the HTML. The image reads "listed on 12 sites", counting the entries in the listed state, so a listing that disappears leaves the number at the next check. It links to a public page with the product's name and summary and one row per live listing: the site, its address, since when it is listed and when Pinler last checked it. Drafts and declined or removed entries never show there. A README can keep an older image for up to an hour. **Replace the address** gives the badge a new one and stops the old image at once, and **Turn off the badge** stops both the image and the page. The badge is off until you turn it on, and a visitor without an account signs up first.

A project has one link at a time. **Create a new link** stops the previous one immediately, and **Stop sharing** ends it without a replacement. The key part of the link sits after the `#`, so browsers never send it to a server in the address and it stays out of server records.

## From an agent or an integration

Integration keys created under **Integration keys** in the app cannot reach submissions yet, whether read-only or research. Until they can, use the web app or a machine credential the installation provisions in `PINLER_API_KEYS`.

MCP clients use the same operations: `save_product_profile`, `refresh_repository_facts`, `search_destinations`, `get_destination`, `recommend_destinations`, `list_destination_candidates`, `list_linked_lists`, `get_submission_campaign`, `save_submission_campaign`, `decide_campaign_target`, `approve_campaign_targets`, `prepare_submission`, `update_submission_draft`, `suggest_submission_summary`, `refresh_submission`, `approve_submission`, `get_submission_handoff`, `record_submission_result`, `check_submission`, `list_submission_replacements`, `list_submissions`, `get_submission`, `get_submission_summary`, `get_submission_report`, `get_submission_report_share`, `share_submission_report`, `revoke_submission_report_share`, `get_listing_badge`, `enable_listing_badge`, `disable_listing_badge`, `skip_submission` and `withdraw_submission`. `recommend_destinations` takes an optional `goal` (`fit`, `authority` or `reach`, also `?goal=` over HTTP) and returns each site's newest figures in `siteMetrics`; to measure a site, an agent calls `estimate_research`, shows the cost to the person, then calls `run_research` with the backlinks and domain operations and the site as `target`. A repeated `prepare_submission` with the same request key returns the existing draft. `approve_submission` takes the `contentHash` of the version the person read, so an approval always names the exact version it covers. An agent should approve only after showing that version to the person. Sending with the workspace's GitHub account is a choice a person makes in the app, so MCP has no tool for it: an agent sends with its own login through `get_submission_handoff`. `get_submission_campaign` returns the due targets with the step each one needs next, so an agent can work through them at the campaign's pace; it approves or drops targets only as the person decided.

Over HTTP, save the profile with `PUT /v1/projects/{projectId}/profile` and prepare an entry with `POST /v1/projects/{projectId}/submissions` and a body such as `{"destinationId": "github:owner/list", "section": "Databases"}`. The destination catalog is at `GET /v1/destinations`, and one destination's playbook at `GET /v1/destinations/lookup?id=...`. The cited sites without a playbook are at `GET /v1/projects/{projectId}/destination-candidates`, and the lists your lists link to at `GET /v1/projects/{projectId}/destination-candidates/lists`. `POST /v1/projects/{projectId}/submissions/report/share` with `{"hours": 168}` returns the report link's token once; `GET` on the same path says whether a link works and until when, and `DELETE` stops it. A client reads the shared report with `GET /v1/shared/submission-reports/{projectId}` and the token as `Authorization: Bearer pssr_...`. `POST /v1/projects/{projectId}/submissions/badge` turns the badge on or replaces its id, and `DELETE` turns it off; its image is at `GET /v1/shared/listing-badges/{badgeId}/badge.svg` and the listings behind it at `GET /v1/shared/listing-badges/{badgeId}`, both without a key. The campaign is at `GET` and `PUT /v1/projects/{projectId}/submission-campaign`, with `POST .../submission-campaign/targets` and a body such as `{"destinationId": "directory:example", "decision": "approve"}`, and `POST .../submission-campaign/approve-all`.

## The destination catalog

Each destination is a JSON playbook in [Pinler Catalog](https://github.com/ever-co/pinler-catalog/tree/develop/destinations). A playbook says how the destination takes entries, the file and format to use, its published requirements, its stance on generated text and the date someone last read its rules. A playbook whose rules were not read recently is treated as one you send yourself until someone checks it again.

Is a destination missing, or are its rules out of date? [Propose a change in the catalog](https://github.com/ever-co/pinler-catalog/tree/develop/destinations#proposing-a-change) or [tell us in the Ever community](https://discord.gg/msqRJ4w). Link the published rules. To edit an entry, raise `revision` by one, set `verifiedAt` to the date you checked the rules, then run `pnpm check` in the catalog checkout. The [credits](https://github.com/ever-co/pinler-catalog/tree/develop/destinations/ATTRIBUTION.md) identify which playbooks retain CC BY-SA 4.0.

### What a playbook says

| Field | What it holds |
| --- | --- |
| `id` | `github:<owner>/<repo>`, `registry:<name>`, `directory:<name>` or `platform:<name>` |
| `method` | how the destination takes entries: `github-pull-request`, `github-issue`, `registry-api`, `web-form`, or `none` when it finds products by itself |
| `automation` | `automatic`: Pinler may send once a person approved the exact entry. `prepared`: Pinler prepares it and the person sends it. `closed`: it takes none. A destination that refuses generated text or entries opened by an agent is never `automatic` |
| `target`, `entry` | the file to change, how its sections and their order work, and the line to write, with fields of the profile such as `{{name}}`, `{{summary}}` and `{{repositoryUrl}}` |
| `eligibility`, `requires` | what the destination asks for, such as stars, age or a licence, and the listings it wants to see first |
| `policy` | its stance on generated text, the page with its rules and a short checklist |
| `review` | how many days it says a review takes, with the page that says so and the day it was read. Left out when it says nothing |
| `search` | the address of its public search, such as `https://directory.example.com/search?q={{name\|url}}`. Pinler reads it to see whether the product is listed already |
| `verifiedAt`, `staleAfterDays` | when somebody last read the rules, and for how many days that counts. `null`: nobody has yet |

Self-hosters can add their own destinations without changing the catalog: list absolute paths to playbook files in `PINLER_DESTINATION_FILES`, separated by commas. Set `PINLER_GITHUB_READ_TOKEN` to raise the GitHub read limit for a busy deployment. That token only reads public data and never acts for a user.
