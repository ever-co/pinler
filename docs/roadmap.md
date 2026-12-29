# Product scope and release verification

Ever Pinler is a marketing platform that starts with research. It measures where sites appear in search results and AI answers, and helps to get them listed, cited and read. Analysts can investigate a finding, assign a recommended change and check the result later. Ever Works can read the evidence and use a prepared brief in its content pipelines.

This page says what comes next and what still has to be proven. What works today, area by area, is in the [README](../README.md#what-works-today). Three words are used with one meaning each: **works today** means a person can use it in the TypeScript app, **in development** means its code is being written, **planned** means no code has been written.

## The scope

Pinler starts where marketing starts, with the question where people look and what they find there. From that it grows in one direction, towards the people themselves:

| Area | The question it answers | State |
|---|---|---|
| Research and visibility | Where do people find us, in search and in AI answers, and why not elsewhere? | works today |
| Distribution | Where should we be listed, mentioned and quoted? | works today |
| Content | What should we write, and does it get read? | works today |
| [Public social reports](social.md) | How are our public accounts and posts doing compared with competitors? | in development |
| Alerts, plans and reports | What changed, who does what about it, and did it help? | works today |
| Toolbox | Which tool finds this fact, and what does it cost? | in development |
| People, audiences and segments | Who do we know, how do we know them, and who fits this message? | planned |
| Campaigns | What do we say to whom, when, and towards which goal? | planned |
| Inbox | Who replied, and who takes care of it? | planned |
| Delivery | May we write to this person, from which address, and did it arrive? | planned |
| Signals and scores | What happened that is worth a message, and who comes first? | planned |
| Automation and assistants | Which of these steps can run by themselves, within which limits? | planned |
| Social posts, advertising, attribution | Which of it brought visits and revenue? | planned |

The new areas are added to the ones that exist. No area that works today is removed or replaced by one of them. Three rules hold for all of them: a person is written to only with recorded consent or an approved message to a business contact, one list of people who must not be written to is asked before every message, and what costs or sends waits for a person until that person has set a limit.

## The rebuild

Pinler is being rebuilt in this repository on Rust, SolidJS and SeaORM, as modules and plugins of one platform that runs hosted, self-hosted and on the desktop. The order is fixed: first the platform, then every feature of the TypeScript app, then the new areas, each as modules of its own that can be switched off. Nothing the TypeScript app does may be lost: each thing it does is a row of the ledger in `port/`, and a module is done when none of its rows is open and a second reader found nothing missing. The sections after this one describe the TypeScript app as it is.

| Phase | What it builds |
|---|---|
| 0. Platform foundation (spec 017) | the kernel, the host of modules and plugins, the data layer with the tenant scope, jobs and events, HTTP with its policy table, the web front door, the first module `platform`, and three ways to run. It ends when the old apps leave `develop` |
| 1. Every existing feature | identity, workspaces and projects; the contracts and built-in plugins; the web shell; the agent tools; research; public tools; submissions; audits and reports; alerts; mentions; content; operator extensions; self-hosting; the website and docs; then a second reading of the whole old code |
| 2. Desktop app (spec 037) | Pinler on one computer: the same server and web app, a database inside, one local owner, a local model or an outside one |
| 3. Subscribers (spec 018) | signups with recorded consent, confirmation, welcome and one-click unsubscribe, behind the mail contract. With it come the parts every later area shares: one record for each person, one list of people who must not be written to, one way to send, one set of templates |
| 4. List import and cutover (spec 019) | existing lists brought in with their consent rules, and each site switched to Pinler |
| 5. Search and AI visibility, distribution | the ported research and submissions verified and extended |
| 6. Email marketing and lead capture | forms, landing pages, companies and segments, campaigns with a goal, dates, budget and results, of one e-mail or several over days, with a test and an approval, sending domains, bounces and complaints, an inbox for the replies |
| 7. Marketing automation | automations that start on an event, wait, branch and stop at a goal or at a reply, and their editor; signals worth acting on; scores with their reasons |
| 8. Content and social | writing and publishing beyond the site, posts to social accounts, the replies to them in the inbox |
| 9. Ads, analytics and attribution | where visits and revenue come from, with the unknown share always shown |
| 10. Agents and the Ever family | assistants with a job, limits and a record of what they did; Pinler as a client of other tool servers, and work across the Ever products |

The parts of phases 6, 7 and 10 are independent modules, so one can be ready before another. Two tracks run beside every phase: the website and the docs change with the product, never ahead of it, and the extension platform grows from compiled modules and plugins to extension endpoints and the runner for operators' JavaScript modules.

A phase is done when every user story has an end-to-end test through its normal entry point, with a recorded video for each browser run, on made-up data, with the isolation of workspaces proven and a fresh installation working.

## Research workflows

| Area | Available in the development release | What still needs verification or development |
| --- | --- | --- |
| Search research | Research keywords, save a suggestion as a localized rank watch, schedule checks and inspect competing domains or backlinks. One live autocomplete query returned 15 suggestions. Two live localized rank snapshots are recorded. | Collect live commercial competitor and backlink results. Check the account charge, retry behavior and limits against the supplier receipt. |
| Answer visibility | Track buyer questions across ten configurable surfaces or model families. Live observations include cited answers from Google AI Mode, Google AI Overviews, ChatGPT and Gemini. Compare like-for-like cohorts and open a cited passage where the supplier identifies one. | Collect live evidence for the six remaining surfaces or families and verify the DataForSEO model API methods independently of consumer observations. |
| Market citation research | Find indexed source domains for a buyer topic and follow a domain’s monthly indexed mentions. Stored evidence includes platform, locale, period and reported search volume. | Verify one request and its charge for each operation on an authorized supplier account. |
| Site audits | Inspect one page by default or request up to 50 per crawl. Track structured data, sitemap discovery, remaining pages and changes since the previous comparable audit. PostgreSQL acceptance covered 1,024 stored runs across four test workspaces. A live audit counted 2,355 sitemap entries, considered 100 and inspected 43 pages before its transfer limit. | Verify additional site structures and measure concurrent crawl times on deployed installations. |
| Workspace sign-in | Use Ever ID, verified email/password, single-use email links and configured social providers. An authenticated user can link another provider to the same projects. | Activate the environment-specific hosted clients and exercise the public sign-in with a designated account. Email delivery and direct social sign-in require their respective product credentials. |
| Local and community research | Collect map-grid observations, local business listings and public forum discussions. The listing and discussion gateways have independent configuration. A live Sydney 3×3 grid matched the target listing and supplier-reported position at all nine points. The listing and forum gateways passed saved-observation and agent checks with published examples. | Exercise each listing and forum gateway against its provisioned origin and record actual pagination, usage and any reported price. |
| First-party measurement | Authorize read access to Search Console and GA4, select a property and inspect its search or landing-page report. Controlled runs covered pagination, refresh and disconnection. | Repeat the end-to-end flow with a consenting operator and designated real properties. |
| Planning and reporting | Save views and research packs, monitor rank and failure alerts, assign evidence-linked actions, evaluate fixes and share an agency report with revocable access. | Validate the desired schedules, notification destinations and sharing settings for each installation. |
| Submissions | Rank the lists, registries, directories and launch platforms that fit a product, plan a campaign with a pace, prepare each entry in the destination's own format, send it from the user's own account after approval, follow it and report the listings. Drafts of press releases with their checks. [Guide](../apps/docs/docs/submissions.md) | The acceptance with sandbox and real destinations that its specification lists, from the first list entry to the listing found again. [Specification](../specs/015-submissions/spec.md) |
| Mentions | Ask buyer questions on a schedule, read the pages their answers cite, shortlist prospects, find the contacts a page shows, write and check a pitch, approve its exact text and follow the thread. A person sends each pitch from their own mail app. [Guide](../apps/docs/docs/mention-pitches.md) | Follow real questions, pitches and placements over several weeks and record what the page checks found again. |
| Content | Turn keyword research, news and videos into a queue of headlines, write or generate articles, check and approve them, make pages from a table, publish to WordPress, Ghost, a GitHub repository or the project's own site, notify search engines and check the index. [Guide](../apps/docs/docs/content-plan.md) | The acceptance on designated sites that its specification lists, and the connectors for further site builders. [Specification](../specs/016-content-plan/spec.md) |
| Agents and extensions | Start research in Ever SI, estimate usage, confirm the run and reopen its evidence. Extend providers, page and recommendation rules, reports, alert destinations and packs. Released Works providers can be activated independently. | Verify the company SI member-token flow when the upstream service and designated user grant are available. |

The [operator guide](../apps/docs/docs/first-project.md) walks through a project. The [Spec Kit task ledger](../specs/001-research-roadmap/tasks.md) records acceptance by workflow. It distinguishes public supplier examples, controlled transports and observations from live accounts.

## Public release

A public release requires a clean installation, a signed-in browser session, persistent evidence, two separately authorized Works providers, verified live evidence for advertised engine coverage, and a database upgrade and restore. Package and native dependency notices must accompany the distributed images. The maintainer records the public release decision after reviewing these gates. [Distribution and image inventories](distribution.md)
