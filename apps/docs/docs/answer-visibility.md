---
title: Measure answer visibility
description: Distinguish brand mentions, source citations and unknown coverage.
---
A brand can appear in the wording of an answer without receiving a citation. A source can also be cited without naming the brand. Pinler stores both observations with the prompt, engine and collection method.

## Capture an answer

Use the import provider for an answer you already observed, or choose a configured connector to collect a new response. Enter the exact prompt. Inspect the returned source URLs, engine or model, answer text where supplied, and any provider-reported limits.

Model APIs, grounded search responses and consumer answer surfaces have different collection methods. Coverage depends on credentials, provider availability and which fields the response exposes. Choose matching observations when comparing two runs.

## Answer collection routes

Pinler can be configured for ten answer surfaces or model families. Live checks on November 29–30, 2026 recorded cited answers from **Google AI Mode, Google AI Overviews, ChatGPT and Gemini**. Each count below describes one answer to one question. Your project’s reach depends on the questions, markets and dates you measure.

- **Google AI Mode** can be observed through SerpApi or SearchApi. Both connectors measure the same surface. The SerpApi check returned one cited page from Google Search Central. A separate SearchApi answer returned ten reference rows. Nine had identifiable destinations and one remained unknown. [Page cited by the observed answer](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls)
- **Google AI Overviews** uses SerpApi. A US English search returned a continuation. Pinler followed it and saved an answer with eleven cited URLs. All eleven matched the supplier response. Open a citation to inspect the passages the supplier associated with it.
- **ChatGPT and Gemini consumer answers** use SearchApi. For the same question about sitemaps and robots.txt, the US ChatGPT search returned seven cited URLs and Gemini returned three. Both reported the answering model. Gemini also reported English as the response language. The ChatGPT response omitted the language. Select **SearchApi → Answer visibility** and choose the surface to repeat this measurement. [ChatGPT collector](https://www.searchapi.io/docs/chatgpt-api) · [Gemini collector](https://www.searchapi.io/docs/gemini-api)
- **ChatGPT, Claude, Gemini and Perplexity model APIs** use DataForSEO and require a model name. All four still need independent live verification. Use the collection method and model fields to distinguish these measurements from consumer-interface observations.
- **Brave Answers, Exa Answer, You.com Research and Grok Web Search** each use a dedicated answer or search-enabled API. Each needs its corresponding supplier account. Grok also needs a search-enabled model. Live verification is pending for all four.

To collect your first sample, open **Providers** and configure the chosen adapter. In a project, open **New research**, select **Answer visibility**, enter a buyer question and supply any required surface or model. Open the completed run and inspect the answer, collection method and source list before scheduling repeats. To investigate an answer you already have, use the import provider and record where you observed it. Imports retain their own collection method. [Provider setup](./providers.md)

## Interpret the denominator

If three observed answers expose a citation list and one cites the project domain, the measured citation coverage is **1 of 3**. A fourth answer whose source list is unavailable does not increase that denominator. A known, empty citation list counts as an observed answer with zero citations.

Mention coverage uses its own known-sample denominator. Literal brand matches depend on the name you supplied. Evidence links let you inspect the wording and the URLs before acting. Repeated identical imported captures within a series are counted once in visibility aggregates.

Open a citation in **Run evidence** to see how the supplier connected it to the answer. Google search surfaces can link a paragraph or list to an indexed source. Pinler stores up to three quoted blocks per source, their locations in the supplier response, and the total number of linked blocks. The quote follows the supplier's structured text even when its Markdown uses different formatting. A source without a unique block reference can still appear as a recorded source or a direct Markdown link. [SearchApi response format](https://www.searchapi.io/docs/google-ai-mode-api) · [SerpApi response format](https://serpapi.com/google-ai-mode-api)

You.com Research uses numbered references such as `[[1, 2]]`. Pinler links each reference to the corresponding source in the supplier’s ordered list. Each citation shows the surrounding answer passage and, when supplied, a separate excerpt from the source page. The observation details retain the marker’s exact position in the saved answer. [Research response guide](https://you.com/docs/guides/research)

## Follow a buyer question

Save a prompt to the **Watchlist**. Schedule a live collector to observe changes over time. Imported captures require a fresh capture for each follow-up. Use equivalent engine, model, prompt and market selectors for a comparable series.

Use [Answer comparisons](./answer-cohorts.md) to compare a prompt across two observation windows and inspect the runs behind each change. To ask a whole list of buyer questions on one schedule and see which pages their answers cite, use [buyer questions](./buyer-questions.md).

## Reading model identifiers

For checks that send a model name, `requestedModel` records the configured name. When the supplier reports an identifier, Pinler saves it as `model` and records its source. The two names can differ when the supplier routes an alias to a specific version. An omitted or conflicting identifier leaves the observed model unknown. Imported observations use the model recorded by the analyst.

Older supplier runs can contain a model copied from the request. Cohort comparisons exclude that identifier when the evidence cannot distinguish a requested value from a returned one. If an older DataForSEO result differs from its saved request, the comparison can use that reported identifier and the supplier’s timestamp.

To research source domains for a broader topic or see monthly counts from the supplier’s answer index, open **Market source domains** or **Monthly source mentions** in **New research**. [Research market source mentions](./market-source-mentions.md)

## Inspect observed topic gaps

In a project, open **Reports** and select **Answer topic gaps**. A question qualifies when at least one captured answer supplied a complete list, explicitly counted zero project URLs, and cited a domain recorded as competing. A question can have other answers that cite the project. Each result links to its answer, the recorded source coverage and a competing citation. The report orders questions by eligible sample count and preserves their original wording.

Open **Coverage across observed questions** for the full history, including explicit empty lists, missing lists, partial lists, returned answers with other sources, answers citing the project and observations that explicitly returned no answer. Inconsistent or ambiguous evidence has its own count. Multiple answers in one run without unique attribution cannot establish a gap. Replaying the same import counts once. Independent live measurements remain separate, even when their answers match.
