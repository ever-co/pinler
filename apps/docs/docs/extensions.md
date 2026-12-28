---
title: Build a research extension
description: Add a data collector, page rule or recommendation rule through the versioned SDK.
---
`@ever-pinler/plugin-sdk` defines the versioned extension interfaces. Choose the smallest extension that can produce your evidence.

| Extension | Input and output |
| --- | --- |
| Research provider | A declared operation receives validated input and project context, then returns observations, recommendations and optional known cost. |
| Page rule | Inspect a fetched or supplied page and emit a page observation with an optional action. |
| Recommendation rule | Analyze collected evidence and create actions referring to observation indexes. |
| Report definition | Choose evidence buckets and a grouping over the authorized project's observed answer citations. |

## Install a Watchlist research pack

A pack is a JSON file with a stable ID, revision and list of checks. An operator mounts the file on the API server, adds its absolute path to `PINLER_RESEARCH_PACK_FILES` and restarts the API. Each check names a registered provider, capability and input fields. Industry packs can work across markets. Locale packs match the project's market, language or both. A pack can refer to the project name, domain, market and language in its input templates.

Analysts can inspect the resolved checks in **Watchlist → Research packs** before saving. Agent clients can use `list_research_packs`, `preview_research_pack` and `apply_research_pack`. Applying a revision uses zero supplier calls. Existing checks preserve their saved inputs.

### The format of a pack

```json
{
  "schemaVersion": 1,
  "id": "storefront-health",
  "revision": 1,
  "category": "industry",
  "name": "Storefront health",
  "description": "Inspect the public storefront.",
  "checks": [{
    "id": "home",
    "kind": "page",
    "name": "Storefront audit",
    "providerId": "page-audit",
    "capability": "audit",
    "input": { "url": "https://{{domain}}/", "maxPages": 1 }
  }]
}
```

- Set `PINLER_RESEARCH_PACK_FILES` to a comma-separated list of absolute paths, one pack per file. In a container,
  mount the files read-only and use their paths in the container.
- `providerId` and `capability` must name a provider and an operation your server has. `list_providers` shows them.
- The inputs can use `{{name}}`, `{{domain}}`, `{{market}}` and `{{language}}` of the project.
- For a pack that belongs to a country or a language, set `category` to `locale` and add `market`, `language` or both.
  A base language such as `es` also fits a project in `es-ES`.
- Keep the ids of the pack and its checks when you change it, and raise `revision` by one. A check people saved keeps
  its id and its inputs. A check that is new in the pack is added when they apply it again.

## Register an extension

Use a unique provider ID and declare a version 1 manifest with supported operations, typed form fields, configuration checks and an asynchronous runner. Mark metered operations and sample fields so scheduling, estimates and comparison semantics remain accurate.

Install trusted code on the API server and set `PINLER_PROVIDER_MODULES` to resolvable package names or absolute module paths. Provider modules export the manifest as the default. Configure page and recommendation collections with `PINLER_RULE_MODULES`. Modules expose `pageRules` or `recommendationRules` arrays. Restart the API after changing the module list.

The **Providers** view reads operation definitions from the catalog. Confirm isolated tenant behavior, evidence indexes, unknown cost, invalid input and provider failures before granting access to a new adapter. Extension modules run inside the API process.

## Install a read-only report definition

Version 1 report definitions are JSON files. The host reads the declared fields and performs each project-scoped query. A report has no executable code, database handle, secrets, provider access or write operations. The supported dataset is `answer-citation-evidence`. Choose a population with `include` and group by exact observed `question` or by `question-engine`. Additional datasets and grouping strategies require a host implementation.

```json
{
  "id": "missing-source-lists",
  "version": 1,
  "title": "Missing source lists by engine",
  "description": "Observed questions whose answer omitted its source list.",
  "capability": "answer-citation-evidence",
  "groupBy": "question-engine",
  "include": ["missing-list"]
}
```

Set `PINLER_REPORT_DEFINITIONS` to a comma-separated list of server-local JSON file paths and restart the API. With Compose, mount these files read-only in the API service and use their container paths. Unsupported versions, datasets, groupings, buckets, additional fields and duplicate IDs fail validation during startup. The SDK exports `ReportDefinition` and `citationBuckets`. Open **Reports** in a project to select an installed definition.

Read the catalog with `GET /v1/projects/{id}/reports` or the MCP tool `list_reports`. Read a definition’s results with `GET /v1/projects/{id}/reports/{reportId}` or `get_report`. Both resources check project authorization on every read. Topics use `limit` and `offset`. A returned group key and `evidenceLimit` / `evidenceOffset` page through its underlying samples. The per-group evidence limit is 20.
