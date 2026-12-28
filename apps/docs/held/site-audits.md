---
title: Audit a site
description: Crawl a project's site, find its problems, fix them and follow its health from one crawl to the next.
replaces_hash: 18bfe95d4d134f98c41bdf0ebf28260d29ea93f7905cfe8420dbbe8aa29bae8c
---
A site audit crawls the site of a project: it reads its pages, checks each one against the
[rules of the audit](./reference/audit-rules.md) and says how to fix what it finds. Open **Site health** in a project.

## Start a crawl

Select **New crawl**. Under **What to read** you choose:

| Field | What it does |
| --- | --- |
| **Start address** | An address of the project's site. Without it, the crawl starts at the home page. |
| **Most pages** | From 1 to 10,000. 500 when you leave it empty. |
| **Most links from the start** | How deep the crawl follows links, from 1 to 50. 20 when you leave it empty. |
| **Requests at once** | To one host, from 1 to 8. 2 when you leave it empty. |
| **Pause between requests** | In milliseconds, at least 100. 500 when you leave it empty. |
| **Only addresses that fit**, **No address that fits** | One pattern a line, at most 20 patterns of 200 characters. `*` stands for any text, `$` for the end. |
| **Read the pages the sitemaps name** | On by default. The crawl also reads the pages the site's sitemaps list. |
| **Count names below the domain, such as its blog, as the same site** | Off by default. |

Then select **Start a crawl**. The crawl reads the site politely: it keeps to `robots.txt`, waits between two requests
to a host and names itself. See [The Pinler crawler](./crawler.md).

A workspace runs one crawl at a time. While one is running or paused, a new one is refused with "Another crawl of
this workspace is running or paused. Stop it first."

A crawl reads its pages in rounds and keeps what is left to read after each round, so it goes on after a restart of
the server. Under **Crawls** you can **Pause**, **Resume** or **Stop** it. Its state is **Running**, **Paused**,
**Stopping**, **Done**, **Stopped** or **Failed**.

## Read the summary

**Summary** shows the last crawl: its **Health**, the **Pages read**, and the number of **Errors**, **Warnings** and
**Notices**, each beside the crawl before. **Health by crawl** shows the last crawl of each day, in UTC, and **Issues
by group** the errors and warnings of the last crawl.

The health is a number from 0 to 100 that anyone can work out again. Every HTML page the crawl read counts 1 when no
error or warning names it, 0.5 when only warnings do, and 0 when an error does. Notices do not count. The health is
the mean of these numbers, times 100, rounded to the nearest whole number. A crawl that read no HTML page has no
health. **How the health is counted** says the same on the page.

## Fix the issues

**Issues** lists the issues of a crawl, errors first. Filter them by **Group**, **Severity** and **Change**. Each
issue is compared with the crawl before: **New**, **Open** when the crawl before found it too, or **Fixed** when the
crawl before found it and this one does not. By default the list shows new and open issues.

Open an issue to see **What was found** and **How to fix**: **Why it matters** and **What to do**. **Task for an
agent** is the same advice as a task for an agent that can change the site: the page, what was found, what to do and
how to know it is done. Select **Copy the task** and give it to the agent.

## Read the pages

**Pages** lists every address the crawl read, with its **Status**, **Title**, **Words**, **Depth**, **Links in**,
**Links out**, **First byte** and **Size**. Search by address or title, filter by **Outcome**, such as **Redirected**
or **Kept out by robots.txt**, and sort the slowest, the thinnest, the least linked or the deepest pages first.

Open a page to see its issues, **Links on this page** and **Pages that link here**, with the text of each link and
where it stands: body, navigation, header, footer or aside. **Link ideas** suggests links within the site for a page
that fewer than two pages link to: pages whose titles share words with it.

## Follow a project's audit history

**History** lists the audits of the project with their scope, how much of it was inspected and the page findings.
The date filters include both ends, in UTC. Choose **Use as baseline** on one audit and **Use as current** on a later
one with the same scope to compare them page by page. **Newly reported** and **No longer reported** need evidence of
the same check on both inspected pages; when a page was missed, the change stays unknown.

## Read a campaign across repeated audits

From **History**, choose **View campaign trend** on an audit. The campaign holds every audit with the same scope. Each
completed audit is compared with the completed audit before it in the chosen dates, with **Comparable pages**,
**Newly reported**, **No longer reported** and **Unverified changes**. **Compare findings** opens the comparison behind
a row.

## From an agent or the API

Every step has an agent tool: `start_crawl`, `pause_crawl`, `resume_crawl`, `stop_crawl`, `get_crawl` and
`list_crawls`; `get_site_health`; `list_crawl_issues` and `get_issue_fix`; `list_crawl_pages`, `get_crawl_page` and
`list_internal_link_ideas`; `list_audit_rules`; `list_audit_history`, `compare_audit_findings` and
`get_audit_campaign`. `delete_crawl` deletes a crawl that is over, with its pages, links and issues; the next crawl is
then compared with the one before it. See the [list of agent tools](./reference/tools.md) and the
[API reference](./reference/api.md).
