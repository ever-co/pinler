---
title: Inspect a page or site
description: Crawl public pages or inspect a saved HTML snapshot with reproducible evidence.
---
Select **Site audit** in **New research**. Supply a public starting URL to check the current page. A bounded crawl can follow same-site links while respecting crawl permissions. To review an earlier page version, enter a saved HTML document and its page URL.

## Inspect Article and FAQ markup

In **Optional page rule**, select **structured-page-evidence**. Run the audit on a saved HTML snapshot or on the current site. A REST or MCP client uses `pageRule: "structured-page-evidence"` in the audit input.

The rule reads the headline and publication date declared by Article, NewsArticle and BlogPosting nodes. For FAQPage it follows inline `mainEntity` questions and their inline accepted answers, recording the declared question name and answer text. Use these observations to check the source against the published page. Search appearance and AI citations require separate measurements. [Article documentation](https://developers.google.com/search/docs/appearance/structured-data/article) · [FAQPage](https://schema.org/FAQPage) · [Question](https://schema.org/Question) · [Answer](https://schema.org/Answer)

Open a field's evidence details for the page URL, snapshot or HTTP method, one-based JSON-LD block number, and JSON Pointer within that block. A missing field points to its enclosing node and names the absent property. Text previews contain up to 160 characters. Selecting **Prepare brief** carries the recommendations and their observation references into the project brief.

The parser reads up to 16 embedded JSON-LD scripts and visits up to 64 nodes or array containers per page, through eight levels below the root. It supports root objects, arrays and `@graph` entries using the Schema.org context or a plain Schema.org `@vocab`. Separate `@id` descriptions, custom contexts, value objects and other uninspected forms leave explicit coverage limits. The coverage observation records a first location for each limitation. A page without JSON-LD has its own state. Microdata, RDFa and markup injected after the HTML was captured are outside this check.

## Discover pages through a sitemap

For a live audit, set **Page discovery** to **sitemaps** and choose **Maximum pages**. The default is one page. The starting page gets the first attempt, followed by URLs from the sitemap and then links found on inspected pages. Leaving the discovery field at its default uses links alone.

Use **Sitemap URL** to supply a specific XML document. Supplying this URL also enables sitemap discovery. Otherwise the audit reads the starting site's `Sitemap` declarations in `robots.txt`, or tries `/sitemap.xml` when there are no declarations. A saved HTML snapshot stays offline and cannot be combined with sitemap discovery.

A live run attempts one page by default. Set **Maximum pages** to an integer from 1 to 50 to follow more pages. The same `maxPages` input works for schedules, API calls and MCP research. A saved HTML snapshot inspects only its supplied page.

Link and sitemap runs record each attempted page, which pages were inspected, the number still queued and any reason for stopping. The cap counts attempts, so a blocked page, a redirect to an already inspected page or a non-HTML response can reduce the inspected count. An empty discovery queue describes the observed crawl scope. It cannot establish how many pages exist on a site.

The collector runs sequentially with a 90-second collection budget, at most 125 HTTP requests including robots, redirects and sitemaps, and a 24 MB transferred-body budget. A single page response is limited to 2 MB. A response chunk crossing a limit can contribute to measured bytes without becoming page evidence. A run can retain up to 2 MB of whole-page evidence, 5,000 page observations and 2,000 page recommendations, with at most 512 rule findings on any one live page. If the next page exceeds a limit, its unfinished evidence is omitted and earlier pages remain available. The evidence byte count sums serialized page batches with their final evidence indexes. Coverage metadata is recorded separately. Network waits observe the duration limit and the collector checks it between page processing steps.

Discovery considers the first 100 sitemap declarations in robots.txt, reads up to eight sitemap documents, follows two levels of index references below the root, and considers 100 sitemap entries across all files. Audits of up to 20 pages can read 512,000 bytes per XML response. Selecting 21 to 50 pages allows 4 MB per sitemap within the same 24 MB total transfer budget. The sitemap coverage record includes the limit used for that run. The collector checks crawl permissions for sitemap requests, page requests and redirect destinations. It accepts public HTTP and HTTPS URLs on the project domain and its subdomains.

**Sitemap discovery coverage** records which documents supplied page URLs and whether discovery completed, was partial or was unavailable. **Discovered pages inspected** records the requested and final page URLs, their discovery sources, successful HTML inspections and any remaining candidates. An empty sitemap, an unreadable document and a page skipped by the attempt limit produce different evidence. A sitemap entry alone does not establish that a page is indexed.

## Read the evidence

Inspect the captured page URL, HTTP response and observations about titles, descriptions, canonical URLs, indexability, headings, links and structured data. A single page can produce multiple findings. Follow each recommendation’s evidence references to see which observations support it.

A snapshot records only the supplied document. A live fetch records what the collector received at collection time. When client-side rendering or access controls change what a crawler sees, use the stored observation to describe the scope of the finding.

## Verify a fix

Open the action, assign an owner and record the external change reference if your team tracks implementation elsewhere. Run the same collection method and selectors again. Use **Compare with an earlier run** to inspect changed evidence, then select the follow-up run when verifying the action.

Live URL audits can be scheduled. Saved HTML represents a past capture. Supply fresh HTML manually when you want a new snapshot measurement.

## Follow a project's audit history

Open **Audit history** in the project. Its timeline groups the stored audit results by run and shows the starting URL, discovery method, inspected pages and page-linked findings. The optional date filters include both ends in UTC and use the run creation time. A saved HTML audit records when Pinler processed the snapshot.

Expand **Recorded scope** to inspect the configured page limit, unavailable attempts, remaining queue and reported reasons for partial coverage. **Recorded scope inspected** refers to the measured discovery scope. Older link crawls may establish that specific pages were checked while leaving total coverage unreported.

Finding counts use distinct recommendation titles and referenced checks per page. Repeated observations for the same finding retain their separate evidence links.

Choose **Use as baseline** on an earlier completed run and **Use as current** on a later run from the same research series. Each compared page shows its coverage in both runs. **Newly reported** and **No longer reported** require matching check evidence on both inspected pages. If a page was missed, or a rule left no comparable measurement, the change stays unknown. Follow a baseline or current evidence link to the exact observation. An absent recommendation alone does not verify an external fix.

MCP clients can read the same records with `list_audit_history` and `compare_audit_findings`. Pass the project ID and the two run IDs to the comparison tool.

Keep a dated timeline or selected audit pair in the project’s [saved views](./saved-views.md).

## Read a campaign across repeated audits

From **Audit history**, choose **View campaign trend** on a run. The selected run identifies the research series, starting page, discovery method, sitemap and page limit. A campaign can include earlier and later runs. Date filters include both UTC dates. A snapshot belongs to a different scope from a live crawl.

Each completed run shows how many pages were inspected and how many findings were recorded. Its comparison uses the most recent strictly earlier completed run inside the selected dates, even when that run falls on a different result page. Queued, running and failed attempts remain visible. If the first completed run in the window has no baseline, widen the dates to include an earlier measurement.

**Comparable pages** counts URLs inspected in both runs with at least one matching check. If a title was missing on the first run and the next inspection recorded it, the earlier finding can count as **No longer reported**. If the second crawl skipped that URL, the finding counts toward **Unverified changes**. Choose **Compare findings** to see the page, check and original observations behind a change. A zero is a measured count. An unknown count means the archived evidence could not establish a value.

Use `GET /v1/projects/{id}/audit-campaign?anchorRunId={runId}` or call the read-only MCP tool `get_audit_campaign` with `projectId` and `anchorRunId`. Both accept `from`, `to`, `limit` and `offset`. The default response contains up to ten runs and the maximum is fifty. Looking up a campaign uses the project's saved audits and consumes no supplier units.
