# Data providers and extensions

Each capability advertises a versioned input form, availability for the current tenant, and whether an execution counts against the configured monthly metered-run allowance. The form drives the research interface. Data is associated with the project, provider, capability, input and observation time.

## The server being rebuilt

This page describes the extension points of the TypeScript server in `apps/api`. The server in `crates/` is being built to take its place, and it serves none of these points yet. Its own ways to extend Pinler are a plugin that fills a contract ([plugins.md](plugins.md)) and a module ([modules.md](modules.md)). Its settings page draws the settings and account forms of every plugin from the plugin's manifest, and seals accounts with the same `PINLER_CREDENTIALS_SECRET`.

Every section below stays true for the TypeScript server. The plan for operator extensions in the new server keeps the module settings of this page, `PINLER_PROVIDER_MODULES`, `PINLER_RULE_MODULES` and `PINLER_ALERT_SINK_MODULES`, working in the new server under the same names. `PINLER_RESEARCH_PACK_FILES` is ported with the data providers of `packages/providers` instead, under another owner in `port/settings.csv`.

## Research alert sinks

The project inbox receives alerts after a member enables a rule. API operators can install a separate package implementing `ResearchAlertSink` from `@ever-pinler/plugin-sdk`. Its manifest declares version `1`, the capability `receive-research-alert`, a unique ID, a display name and an async `deliver(event, { signal })` handler.

Set `PINLER_ALERT_SINK_MODULES` to a comma-separated list of installed modules. Set `PINLER_ALERT_SINK_GRANTS` to a tenant-to-sink map such as `{"research-team":["local-file"]}`. Restart the API with the same configuration on each worker. Modules execute as trusted API-process code with its operating-system permissions. Tenants select among their explicitly granted sink IDs for a project. The built-in inbox works with an empty configuration.

The delivery event contains its stable UUID, project and run identifiers, event date, trigger and measured positions. A previous run identifier accompanies a rank change. A worker rechecks the rule and tenant grant on each delivery claim. A claim in flight may complete. Handlers must respect the abort signal and deduplicate by event ID. A worker can replay an event after a crash between delivery and acknowledgment. Three attempted deliveries exhaust automatic retry. The inbox shows failed or suppressed deliveries and supports manual retry after access is restored.

The separately installable `@ever-pinler/alert-sink-file` implementation writes a local JSON receipt for each alert under an operator-selected directory. Its package README describes installation and permissions.

Three more bundled sinks send each alert with a link to its run: `@ever-pinler/alert-sink-telegram` to a Telegram chat, `@ever-pinler/alert-sink-slack` to a Slack incoming webhook and `@ever-pinler/alert-sink-email` to a recipient list through its own SMTP sender, or the sign-in sender when its own is unset. Each package README lists its settings. A sink refuses to load while a required setting is missing.

## Built-in collection

| Source | Capabilities | Server configuration |
| --- | --- | --- |
| Site audit | Crawl public pages or analyze supplied HTML. Includes HTTP, metadata, canonical and indexability checks, heading structure, JSON-LD parsing, internal link counts and answer readiness. | Available locally |
| Answer evidence import | Inspect a pasted answer and optional citations. Distinguishes an omitted citation list from a supplied empty list. | Available locally |
| DataForSEO | Keyword ideas and metrics, Google organic ranks, domain footprint, competitor domains, keyword and referring-domain gaps, link summary, individual inbound links, model API answers. | `DATAFORSEO_LOGIN`, `DATAFORSEO_PASSWORD` |
| SerpApi | Keyword autocomplete, organic positions, Google AI Mode and AI Overviews. An overview can require a second request. | `SERPAPI_KEY` |
| SearchApi | Keyword autocomplete, organic positions, Google AI Mode answer evidence and local Maps positions for one or nine locations. | `SEARCHAPI_API_KEY` |
| Prism Places | Local business discovery, coordinates, websites, ratings and review counts. One request reads the first page. | `PRISM_PLACES_API_ORIGIN`, `PRISM_PLACES_API_KEY` |
| Prism Forums | Recent community discussions matching a query, with returned post IDs, titles and engagement. | `PRISM_FORUMS_API_ORIGIN`, `PRISM_FORUMS_API_KEY` |
| Brave Answers | Search-grounded streamed answers with source annotations. | `BRAVE_API_KEY` |
| Exa Answer | Answers and source citations. | `EXA_API_KEY` |
| You.com Research | Research answers and source lists. | `YOU_API_KEY` |
| Grok Web Search | Search-enabled model responses and inline annotations. | `XAI_API_KEY`, `XAI_MODEL` |
| Search Console | Clicks, impressions, click-through rate and average position by page and query. | Tenant Google connection |
| Google Analytics 4 | Sessions and active users by landing page. | Tenant Google connection |

DataForSEO can request four distinct model APIs: ChatGPT, Claude, Gemini and Perplexity. Select a currently available model identifier from the supplier. Together with the two Google search surfaces and four direct answer APIs, these are ten configurable measurement routes. A collector running against a model API samples that API. Compare runs within the same surface and method. The project market and language record the requested research context. Individual engines control the location actually used and which sources they expose. Imported evidence retains a distinct method.

Supplier accounts govern live access, charge units and quotas. Only a returned monetary charge is recorded as a cost. Use `PINLER_METERED_RUN_LIMITS` to cap monthly budget units per tenant. Most metered operations reserve one unit per execution and can include several HTTP requests. A per-call operation reserves its full call plan before contacting a supplier. The reservation is retained if collection stops early because the supplier may already have billed a request. Usage reports both the number of metered runs and reserved units. The default operator credentials for commercial research access are shared across provisioned tenants. Google property credentials are scoped per tenant.

SerpApi fresh rank checks use synchronous collection with a five-minute deadline. When a pending response, interrupted body or server error supplies a valid receipt, the collector can retrieve that search from the free archive for up to one additional minute. Receipts separate search submissions from archive reads. If the connection closes before a receipt arrives, the run fails and the supplier may still count the search. Replaying the same Pinler idempotency key retrieves the original run. [Search parameters](https://serpapi.com/search-api) · [Search archive](https://serpapi.com/search-archive-api) · [Supplier timeout guidance](https://serpapi.com/integrations/cli)

## Reading citation evidence

Answer checks accept optional competing domains. The run labels the project domain and its subdomains as project sources, known comparison sites as competing sources, and other domains as unclassified. A citation can point to a passage through the provider's annotation or an explicit Markdown link to the same URL. Source-list entries without a passage retain their source URL and any supplier excerpt. These observations describe the answer as recorded.

Missing source data makes coverage unknown. An explicitly empty list records zero. When part of the list cannot be read, a positive project count is a lower bound and a missing project match stays unknown. Saved runs retain the source classifications and passages recorded at collection time.

## Connecting an account

Open **Providers** in the web workspace to enable a collector for your tenant and enter its credentials. Stored credentials are encrypted using the deployment's `PINLER_CREDENTIALS_SECRET` and are write-only through the API. The operator can also point the local launcher at a separate environment file with `PINLER_PROVIDER_ENV_FILE` in the root `.env`. Keep the encryption key with your database backup and restore the same key with the database.

## Google properties

For interactive consent, configure `PINLER_GOOGLE_OAUTH_CLIENT_ID`, `PINLER_GOOGLE_OAUTH_CLIENT_SECRET` and `PINLER_GOOGLE_REDIRECT_URI` on the API. Register the exact web callback URL ending in `/oauth/google/callback` with the Google OAuth application, enable the appropriate Google APIs, then connect a Google account in **Providers** and choose an authorized property.

Give the tenant a read-authorized Search Console property or GA4 property. Use the read-only OAuth scopes `https://www.googleapis.com/auth/webmasters.readonly` and/or `https://www.googleapis.com/auth/analytics.readonly` for the API being connected. Set `PINLER_GOOGLE_CONNECTIONS` to a JSON object keyed by the same tenant slug as the API credential. Each entry contains:

- `domain`, the site's bare domain.
- `siteUrl`, the exact Search Console property identifier (domain or URL prefix).
- `propertyId`, the numeric GA4 property identifier.
- `refreshToken`, `clientId`, and `clientSecret` from the tenant's authorized OAuth application, or a currently valid `accessToken` for a temporary connection.

Reports request the project hostname and its subdomains from the selected property. GA4 filters on the hostname before aggregating landing-page metrics. Search Console restricts page URLs and also checks each returned URL against the project and selected property. A URL-prefix property applies only to its own hostname, scheme, port and path prefix. A domain property can cover a project on a subdomain.

Results include dates and property identifiers. Both collectors page through up to 5,000 rows. GA4 marks truncation when its reported total exceeds that limit. Search Console marks a full final page and can independently return only its top rows. A revoked grant requires reconnecting the account and choosing its property again. Disconnecting in **Providers** clears the workspace's stored connection and disables collection.

## Install a research pack

The [extensions page of the docs](https://docs.pinler.com/extensions/#the-format-of-a-pack), in the repository
[`apps/docs/docs/extensions.md`](../apps/docs/docs/extensions.md#the-format-of-a-pack), has the format of a pack, an
example and what to keep when a pack changes.

## Extend the platform

`@ever-pinler/plugin-sdk` exports the TypeScript interfaces `ResearchPlugin`, `PageRule` and `RecommendationRule`. Version 1 research plugins declare a unique ID, an operation map, a configuration check and an asynchronous runner. Runners receive a project context and return observations, recommendations referring to zero-based observation indexes, and optional actual cost. Declare `sampleFields` for changing evidence inputs excluded from a series identity and `metered` for chargeable operations.

For an operation with a bounded number of supplier calls, declare `metered: true` and `metering: 'per-call'`. Implement `planMeteredCalls(capability, input)` as a pure function that validates the input and returns the positive integer upper bound. Run the same validated plan during collection. The estimate exposes this bound as `plannedCalls`. Other operations return null for that field.

Install trusted extension packages alongside the server. Set `PINLER_PROVIDER_MODULES` to comma-separated package names or absolute server paths resolvable from the provider package. Export a V1 provider as the module default. For inspection and analysis, set `PINLER_RULE_MODULES` to modules exporting arrays named `pageRules` or `recommendationRules`. A page rule inspects the final page URL and HTML. An evidence rule examines the collected result and returns actions that reference observations. Extension code runs with API process privileges and is installed by the operator. Restart after changing modules. Duplicate identifiers and unsupported interface versions fail at startup.

Set `optIn: true` on a V1 page rule to expose its ID in the site audit's **Optional page rule** selector. Audits run the selected rule alongside ordinary rules. REST and MCP clients select the same ID with `input.pageRule`. An unknown ID fails validation.

A rule measuring several locations on one page can include a stable `details.comparisonScope` string on each observation. Audit history then matches the rule, label, kind and scope. For an inconclusive measurement, `details.comparable: false` keeps that observation out of the comparison evidence for a cleared or newly reported finding.

A minimal trusted page rule in a CommonJS module:

```js
exports.pageRules = [{
  version: 1,
  id: 'document-language',
  inspect(page) {
    const declared = /<html\b[^>]*\blang\s*=/i.test(page.html);
    return [{
      observation: { kind: 'accessibility', label: 'HTML language declared', value: Number(declared) },
      ...(declared ? {} : { action: {
        title: 'Declare the page language',
        reason: 'The captured HTML document has no language attribute.',
        priority: 'low'
      } })
    }];
  }
}];
```
