---
title: Connect research providers
description: Enable workspace providers, configure credentials and connect first-party data.
---
Open **Providers** to inspect an adapter’s operations and connection state. Page audits and captured-answer imports run locally. Licensed keyword data, backlink profiles, fresh SERP observations and hosted answer surfaces require the corresponding supplier access.

## Configure a connection

Open the provider settings, activate the adapter and fill in its listed credential fields. Secret values are write-only after saving. To rotate a secret, enter the replacement value. Disconnecting clears the workspace’s stored credentials and disables that adapter.

For Search Console or GA4, choose **Connect Google account** and approve read-only access. Select **List accessible properties**, choose a property, enter the project domain and save. Your operator can enable Google consent or configure the supported manual fields.

Both reports filter the selected property to the project hostname and its subdomains. A Search Console URL-prefix property also limits measurement to its own scheme, host, port and path prefix. If a grant expires or is revoked, reconnect the account and select its property again. **Disconnect provider** removes the workspace’s stored credentials and disables further collection.

## Data coverage

SearchApi and SerpApi appear as separate connections. Each accepts the API key issued by its own service. Both can collect organic positions and observe a Google AI Mode answer. In SearchApi, choose **ChatGPT** or **Gemini** to observe a consumer answer. Existing SearchApi answer checks default to Google AI Mode. A missing source list leaves citation coverage unknown.

For the full answer collection catalog, check which routes have produced a live answer and which need an authorized account check. [Answer collection routes](./answer-visibility.md#answer-collection-routes)

Some Google results contain an encrypted redirect in place of the publisher URL. For organic positions and Google AI Mode, SearchApi can resolve up to 25 distinct tokens from the returned page in one free lookup. Pinler retries pending tokens once if the requested wait is at most ten seconds. The rank details or answer collection receipt records how many links resolved. Unresolved rows keep their original positions and leave the publisher unknown. Reopening a run uses the stored evidence. [SearchApi link resolution](https://www.searchapi.io/docs/google-resolve-api)

SerpApi can also search YouTube videos with **Video search**, one search per run. The run lists each video with its channel, length, views and publication date; an article uses it to [add a video](content-articles.md#add-a-video).

For a SerpApi rank check, choose **request fresh results** to collect a new observation even if the supplier has a matching cached page. The default permits cached results. Rank evidence includes the returned search identifier, supplier time when available, and observed result count.

For SerpApi answers, **Estimate one run** shows one search for AI Mode and up to two for AI Overviews. The worker reserves this maximum before collection. An overview can arrive in the first search or require a second submission. Open the collection receipt to see how many searches it actually submitted and how many free archive reads it made. The monthly budget retains its reservation. Reopening a result or replaying the same request key uses no additional supplier searches.

## Settings of a self-hosted server

A person can enter the keys of a provider in the workspace. An operator can also set them on the API, for the workspaces named in `PINLER_API_KEYS`. A personal workspace never uses the operator's keys. Restart the API after a change.

| Provider | Settings |
| --- | --- |
| DataForSEO | `DATAFORSEO_LOGIN`, `DATAFORSEO_PASSWORD` |
| SerpApi | `SERPAPI_KEY` |
| SearchApi | `SEARCHAPI_API_KEY` |
| Brave Answers | `BRAVE_API_KEY` |
| Exa Answer | `EXA_API_KEY` |
| You.com Research | `YOU_API_KEY` |
| Grok Web Search | `XAI_API_KEY`, and `XAI_MODEL` with the name of the model. Both are needed. |
| Prism Places, Prism Forums | see [below](#prism-local-and-community-research) |

**A limit for paid runs.** `PINLER_METERED_RUN_LIMITS` is a JSON object from the name of a workspace to the number of units it may use in a calendar month (UTC), such as `{"research-team":200,"*":50}`. `*` counts for every workspace without a number of its own, `0` blocks paid runs, and without the setting nothing is limited. Most paid runs take one unit; a run that asks a supplier several times takes one per call. A run that failed keeps its units, because the supplier may have charged for it.

**Search Console and GA4 for everybody.** To offer **Connect Google account**, register an application at Google with the callback `https://<app-host>/oauth/google/callback`, switch on the Search Console and Analytics interfaces, and set `PINLER_GOOGLE_OAUTH_CLIENT_ID`, `PINLER_GOOGLE_OAUTH_CLIENT_SECRET` and `PINLER_GOOGLE_REDIRECT_URI` (the same callback). It also needs `PINLER_CREDENTIALS_SECRET`.

**Search Console and GA4 for one workspace.** `PINLER_GOOGLE_CONNECTIONS` is a JSON object from the name of a workspace to its connection: `domain`, `siteUrl` (the property as Search Console names it), `propertyId` (the number of the GA4 property), and `refreshToken`, `clientId` and `clientSecret` of an application that may read them. An `accessToken` in place of those three works until it ends.

## Local map grids

Choose **SearchApi → Local map grid** in New research. Enter a local search keyword, the target listing’s exact Maps place ID and the grid center in decimal degrees. Center latitudes range from −84° to 84°. Choose one center point or a 3 × 3 grid. The nine-point grid defaults to 500 meters between points and accepts 100–2,000 meters. The default map zoom is 15, with levels 3–21 available. The project language is sent with every request. A two-letter project market also sets the country.

**Estimate one run** shows the planned number of supplier calls without contacting SearchApi. A single point reserves one monthly budget unit and a 3 × 3 grid reserves nine. Scheduling repeats that reservation for each execution. Calls are sequential, with one first-page Maps search per point and no retries. A supplier failure stops the remaining calls. The run records how many calls it attempted. The reservation stays in place and the monetary charge remains unknown unless the supplier reports an actual cost.

Open the completed run for its grid coverage and individual points. Rows start in the north and columns start in the west. Each point retains its search coordinates and the supplier search ID when available. A match requires an identical place ID and records the supplier’s reported position and listing coordinates when available. An explicit empty page or a fully identified page without the target establishes absence on that page only. Missing results, unidentified listings and unattempted points leave the position unknown. A recognized place without a valid position stays identifiable. [SearchApi Maps request and response reference](https://www.searchapi.io/docs/google-maps)

An adapter may expose multiple operations. Check availability and required fields for each one. Site traffic and search performance describe measured property traffic. These records cannot attribute a visit to an individual answer without additional evidence.

Schedule fresh collection only after testing a run with your account. Supplier limits, prices, available markets and model behavior may differ across deployments.

## Prism local and community research

**Prism Places** returns listings for a business or category near a specified area. Look up a listing’s identity, coordinates, reported website, rating and review count. Its position in this response is the gateway’s result order. **Prism Forums** searches recent discussions by topic. An observation preserves the returned post ID, forum, title, score and comment count. A forum mention and an answer-engine citation are different measurements.

Pinler has tested both adapters with sample gateway responses. Each live connection requires separate provisioning. Neither gateway contributes to the ten answer routes.

1. Obtain the HTTPS origin and access key for the gateway you want to run. Set `PRISM_PLACES_API_ORIGIN` or `PRISM_FORUMS_API_ORIGIN` in the API service environment and restart the service with that setting. Enter only the origin, without an endpoint path.
2. In **Providers**, open **Manage Prism Places** or **Manage Prism Forums**. Activate the provider, enter its **Gateway API key** and save. Self-hosted operators can instead provide the corresponding server secret, `PRISM_PLACES_API_KEY` or `PRISM_FORUMS_API_KEY`.
3. Once the provider shows **Ready**, open **New research** in a project and select it. For Places, enter a business or category and a city or area. For Forums, enter a topic or buyer question. Set the result limit from 1 to 20. **Estimate one run** shows one gateway call at any supported page size. Preparing the estimate uses no supplier credits.
4. **Run research** retrieves one page using the supplier account. Inspect the usable row count, listing or post identifiers, and whether the gateway reported another page. The gateway examples supply no currency amount. Use a forum post to choose a question to investigate. To measure whether an engine cites that post, collect an answer and inspect its source list.

[Prism gateway directory](https://prismdataapi.com/)
