# Search and answer visibility research

**Status** In development · **Created** 2026-11-29. This specification carries forward the [platform roadmap](../../docs/roadmap.md).

## User scenarios and acceptance

### US1. Research a site's search performance (P1)

An analyst saves a keyword, selects a market and device, schedules rank checks, investigates a competing domain or backlink gap, and reopens the historical evidence. Store position, requested depth and provider separately. A failed collection, an omitted metric and a ranking outside returned depth have distinct states. When a provider reports latency, units and charges, preserve them. Demonstrate two comparable snapshots and a retried job.

The overview and project assistant link each latest position to its stored observation. Show the best positive position among owned URLs. A listing without a position, a verified absence from inspected URLs, a partial response, an explicitly empty list and unknown coverage are distinct outcomes. Count a repeated supplier receipt once in its original measurement window. Use the first stored run time when the receipt lacks a usable source timestamp.

Keyword discovery can return autocomplete phrases for a seed, country and language through independent suppliers. Preserve the suggestion order, capture receipt and coverage. Supplier relevance is a separate field from demand metrics. An agent can request a usage estimate before collection and retrieve the same saved result when it reuses the request key.

### US2. Explain and compare AI citations (P1)

An analyst saves buyer questions and inspects the answer, cited URL, available passage and the relationship to their brand. API answers, consumer search surfaces and imports carry their actual observation method. Display known mention and citation denominators independently. Explain the visible citation association without claiming access to an engine's private reasoning.

For two inclusive UTC date windows, compare matching questions under the same observed engine, model when known, collection method, market and language. An explicitly supplied source list with zero entries is known and empty. Its omission is unknown. Repeated copies of an imported capture contribute once. Expose group and evidence pagination, links to underlying authorized runs and reasons a difference cannot be computed. A supplied model identifier must survive manual import. Older captures may omit it.

Where an answer surface supplies indexed references for a paragraph or list, retain the cited block's wording and source identifier with its citation. Repeated references to the same source can link several blocks within a single citation observation. A missing or ambiguous source identifier cannot establish a passage association.

For suppliers that define numbered references in answer text, map each marker to the supplier’s ordered source list. Preserve the marker’s position and surrounding passage separately from any excerpt of the cited page. A reference outside the list signals incomplete source coverage.

### US3. Audit pages and verify a fix (P1)

Run a bounded same-site audit. Optionally discover pages from a specific sitemap, one declared in robots.txt or the site's standard sitemap. Support sitemap indexes, canonical URL deduplication, bounded traversal and discovery evidence. Respect robots rules, public-network restrictions and redirect validation at every step. A malformed or truncated map reports partial coverage. An existing link-only audit or supplied-HTML audit retains its previous meaning. Inspect a finding and compare a fresh observation with the baseline after an owner records a change.

### US4. Connect property data and deliver a brief (P1)

An authorized operator connects Search Console and GA4, selects the relevant property, period and dimensions, and can disconnect access. Show measured property results beside estimates with their own sources and limitations. An analyst prioritizes actions, assigns an owner and exports an evidence-linked brief. An authorized Works agent can discover and invoke either independent provider, preserve the original IDs and request a follow-up. The standalone SI panel and MCP clients respect the same permissions.

### US5. Expand collection and reporting (P2)

Operators can add collectors and inspection rules independently. The roadmap also includes alert sinks, reporting extensions, saved views, controlled multi-project agency reporting, industry and locale packs, local/map-grid research and broader historical visibility. Prove tenant isolation, permission changes and compatibility for each new extension type. A local grid must retain coordinates and resolution. Historical coverage must disclose which periods were actually observed.

### US6. Operate and distribute the platform (P1)

A new operator boots a complete installation, upgrades it, authorizes two tenants, restores records into a fresh database and can inspect the license and dependencies of the shipping artifacts. Public family website, authenticated workspace, API, MCP and searchable documentation have separate, verifiable destinations.

## Success criteria

- SC-01. Follow a recorded observation through UI, REST and MCP to the same project and evidence-linked brief after restart.
- SC-02. Reproduce cohort rates from the recorded numerator/denominator, including omitted sources and repeated imports. Cross-tenant requests cannot disclose groups or evidence.
- SC-03. With a controlled site containing a sitemap-only page and a disallowed page, reach the first when enabled, omit the second, and report the true reason and extent of any partial coverage.
- SC-04. Verify all ten claimed answer collection routes individually against authorized accounts and record the returned method, date, citations and charged units where available.
- SC-05. Exercise Google consent, refresh, pagination, property scoping and disconnection against authorized properties. Test missing authorization separately.
- SC-06. Verify each Works integration with the host's real tool client and grants. Track private SI federation and source publication under their own release gates.
- SC-07. Verify larger research and reporting workflows at their advertised scope. The status of one collector or project cannot establish market-wide coverage.
