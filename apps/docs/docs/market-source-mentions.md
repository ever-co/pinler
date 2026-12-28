---
title: Research market source mentions
description: Find source domains for a buyer topic and inspect monthly mentions in a supplier's answer index.
---

Use **Market source domains** to find domains that appear as sources for a buyer topic. Use **Monthly source mentions** to see how often one domain appeared in the supplier’s index over time. For example, research *inventory forecasting for small retailers*, choose a returned domain, then inspect its history for the same platform and market.

## Find sources for a topic

1. Connect DataForSEO in **Providers**. Open a project, select **New research**, and choose **Market source domains**.
2. Enter a buyer topic or keyword. Pinler matches it in indexed questions. Choose **Google AI Overviews** or **ChatGPT**. Google AI Overviews is the default. Both operations use the project language and market. A location code can override the project market. The ChatGPT index supports US English, with location code `2840`.
3. Select **Estimate one run** to inspect the planned supplier request, then **Run research**. The resulting **Run evidence** page shows up to ten source domains. The index receipt preserves the query scope and number of rows returned.

**Indexed mentions** counts the occurrences the supplier attributed to that domain. **AI search volume** is a separate supplier metric for the matching queries. A reported zero stays zero. A missing metric appears as **Unavailable**. The top-domain list is bounded, so an omitted domain has no reported mention count in this result. [Supplier metrics reference](https://docs.dataforseo.com/v3/ai_optimization/llm_mentions/target_metrics/live/)

## Read a domain’s history

Choose **New research** again, select **Monthly source mentions**, and enter the domain you found. Leaving the domain blank uses the project domain. Domain history includes its subdomains. Keep the same platform, location and language when comparing time periods. You can set either date bound in `YYYY-MM-DD` format. The earliest supported date is August 1, 2025. The end must be on or after the start, and both dates must be in the past or present.

Each returned month has its own mention count and AI search volume. Months omitted by the supplier remain absent. Expand **Observation details** for the saved fields, or save the run as a brief to keep the evidence together. Historical results answer how often the domain appeared in the selected index across its covered questions. The original topic query applies only to domain discovery. [Historical metrics reference](https://docs.dataforseo.com/v3/ai_optimization/llm_mentions/historical/live/)

## Inspect a specific answer

An indexed mention count provides an aggregate for the selected market. To inspect a buyer question’s answer, sources and cited passages, use **Answer visibility** and open its saved run. Project answer comparisons use those individual samples and their recorded citation coverage. [Inspect answer visibility](./answer-visibility.md)
