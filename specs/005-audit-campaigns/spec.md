# Read trends across a site-audit campaign

An analyst investigating a change in a site's findings needs to know which pages were actually inspected on each run. A missing page or an unavailable check can otherwise look like a fix.

## US1 · Review repeat measurements (P1)

From a project audit, open the runs that used the same research series and recorded crawl scope. The report includes queued, running, failed and completed runs, newest first. It shows the run date, coverage, inspected pages and finding count. An unavailable measurement has a distinct state from a measured zero.

- Accept an anchor in the same project, including one outside the selected reporting window. Return an error for an anchor whose scope cannot be established.
- Match the recorded starting page, discovery method, page limit and sitemap URL. Keep live collections and saved snapshots distinct.
- Apply inclusive UTC run dates and scope before pagination. Resolve ties in display order by run ID.

## US2 · Investigate a change (P1)

For a completed run with a strictly earlier completed measurement inside the window, show the baseline run, the number of pages with comparable checks, and counts of newly reported, no longer reported and indeterminate findings. Baselines may appear on an earlier or later result page. A failed or pending measurement cannot become a baseline.

- Use the same evidence rules as the detailed pair comparison. Every confirmed change must be traceable to a page and the two runs.
- If no pages share a comparable check, the counts for confirmed changes are unknown. Preserve partially inspected or skipped pages when reporting indeterminate findings.
- A run with no eligible prior measurement has no comparison. The user can open either run or inspect the finding evidence for a pair.

## US3 · Consume the same report in another client (P2)

Authorized project members, MCP clients and enabled Ever Works native connections read the same campaign. Reading a report must neither enqueue research nor consume provider allowance. Projects in another workspace cannot be discovered through an anchor.

## Acceptance

Exercise scope isolation, same-time runs, inclusive windows, mixed collection outcomes and a baseline outside the returned page. Compare report counts with actual page finding states. Exercise the signed-in browser, REST and MCP. Use a seeded persistent database to check multiple pages of history and report the size of the workload. The existing per-crawl collection limit is a separate constraint.
