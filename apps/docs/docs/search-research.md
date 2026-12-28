---
title: Research keywords, rankings and links
description: Choose keyword, rank, backlink or domain research and make measurements comparable over time.
---
The provider catalog lists the operations enabled for your workspace. Connect a supplier in **Providers**, then choose an operation in **New research**. Each operation supplies its own required fields.

| Operation | What to inspect |
| --- | --- |
| Keyword research | Related queries, autocomplete suggestions and any demand metrics reported for the selected method |
| Organic rank | The observed position for a project domain, keyword, location and device |
| Domain research | Competing domains, keyword gaps and referring domains, where supplied |
| Backlink research | Link profiles, referring sites and individual inbound links, depending on the operation |
| Search performance | Authorized Search Console reporting for the linked property |
| Site traffic | Authorized GA4 landing-page reporting for the linked property |

## Track a keyword

Choose the same keyword, market and device for each check. Save it to the **Watchlist** and create a schedule if you need fresh recurring observations. Compare runs within the same research series. Different locations, surfaces or collection methods can produce legitimately different results.

The dashboard shows ranked samples and total observations alongside the latest outcome. Select the outcome to open its exact observation. A supplier can list the site without a numeric position, return an explicitly empty organic list, or omit usable results. An “Absent from” count describes the inspected organic URLs on that response. Partial lists and older snapshots with unrecorded coverage display their own labels. Ever SI uses the same evidence when summarizing visibility.

The reporting window follows the supplier capture timestamp when supplied and otherwise uses the first stored run. Reopening a cached supplier receipt leaves its original observation date and sample count intact. Two checks without a shared receipt remain independent observations. Run totals still count execution attempts.

## Read your site's authority

A **Backlink research** summary of the project's own domain records the supplier's domain rank next to its referring domains. DataForSEO computes that rank on its own link index, on a scale from 0 to 1000. Pinler stores the scale with the score and shows no score when the supplier returned none.

The **Site authority** panel of the project Overview, the dashboard API and the `get_dashboard` MCP tool report the newest of these measurements, the one before it from the same supplier, and the change between them. A summary of a competitor's domain does not count. Each new measurement is a backlink research run, so it uses the supplier like any other run: estimate it first, or schedule it to follow the score over time.

## Discover suggested keywords

Select **SearchApi** or **SerpApi**, choose **Keyword research**, and enter a seed of up to 100 characters. The operation requests Google Autocomplete for the project language and chosen country. Each suggested phrase retains its original list position and the supplier's relevance value when available. Search volume, cost per click and keyword difficulty require a provider that measures those metrics. [SearchApi autocomplete](https://www.searchapi.io/docs/google-autocomplete) · [SerpApi autocomplete](https://serpapi.com/google-autocomplete-api)

Open the first observation to see how many suggestions Pinler could read. An explicitly empty list records zero, an omitted list records unknown coverage, and unusable rows leave partial coverage. Each estimate reserves zero units. Running the search reserves one unit.

Choose **Track keyword** beside a suggestion to prepare a rank watch for that exact phrase and location. [Save a discovered keyword](./planning.md#track-a-discovered-keyword)

## Estimate provider usage

Choose **Estimate one run** before a metered operation. Historical cost estimates appear only where comparable runs have reported spend. A monthly count of metered executions is separate from supplier pricing, and actual charges depend on your supplier account.
