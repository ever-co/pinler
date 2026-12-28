---
title: Use the API and MCP
description: Discover capabilities, queue authorized research and retrieve linked evidence.
---
The hosted API base is `https://api.pinler.com/v1`. The MCP resource is `https://mcp.pinler.com/mcp`. Self-hosted clients use their deployment’s addresses. Both interfaces enforce the permissions of the connected workspace.

Download the [OpenAPI specification](pathname:///openapi.yaml) for request bodies, response schemas, supported operations and errors.

## Discover before running

```sh
curl -fsS "https://api.pinler.com/v1/providers" \
  -H "Authorization: Bearer $PINLER_WORKSPACE_KEY"
```

Choose a configured provider, a supported capability and the required inputs from its manifest. Submit to `POST /v1/projects/{projectId}/runs`, then poll `GET /v1/projects/{projectId}/runs/{runId}` until the status is `completed` or `failed`. Use a stable `Idempotency-Key` when retrying the same collection request.

A completed run returns observations, recommendations linked to observation indexes and any known cost. Call `POST /v1/projects/{projectId}/briefs` with its `runId` to save the handoff. Keep bearer credentials in a server or the client’s secret store.

## Connect an MCP client

Configure a Streamable HTTP server at the MCP resource. Supply a workspace bearer credential through the client’s authorization settings, or use an operator-enabled OAuth identity. For Claude Code, Codex or Cursor, [install the agent skill](agent-skill.md): it sets up the connection and teaches the agent when to ask you first. Start with `list_projects` and `list_providers`. Use `run_research` and `get_run` to collect and inspect evidence. `get_dashboard`, `list_actions` and `compare_runs` support follow-up.

Every workspace operation has an MCP tool, with the same permissions as the workspace: the people of a [shared workspace](share-a-workspace.md), projects and their [site ownership](site-ownership.md), research runs and estimates, schedules, the Watchlist, actions, alerts, saved views, packs, reports, agency sharing, provider settings, [submissions](submissions.md), [buyer questions](buyer-questions.md), [mention prospects](mention-prospects.md), [pitches](mention-pitches.md), the [threads of sent pitches](mention-prospects.md#follow-a-sent-pitch), [press releases](press-releases.md) and the [content export](content-export.md). An agent never receives a provider key or a Google sign-in. `connect_provider` returns the workspace link where the person enters the key or signs in, and `update_provider_settings` refuses secret fields. Tools that can incur supplier charges, such as `run_research`, `run_watch`, `track_buyer_questions` and the schedule tools, say so in their descriptions. The [free tools](free-tools.md) are offered to every key, read-only ones included, and count against the workspace's own limits.

When the API refuses a call, the tool error gives the status and the API's own reason, for example `Research API returned HTTP 409: A later completed measurement is required to verify an action.`, so the agent can tell the person what to do next.

## Sign-in for tool clients

Some clients sign in by themselves instead of sending a key. OAuth deployments publish protected resource metadata at `/.well-known/oauth-protected-resource/mcp`. Your operator supplies issuer configuration, client registration and workspace authorization. Client-side consent does not provision a workspace automatically.

On your own installation you need an OIDC issuer you trust, which issues JWT access tokens for the public address of the tool server with the scope `pinler:research`. Register the client and its callback there, then set these on the tool server:

| Setting | Purpose |
| --- | --- |
| `PINLER_MCP_PUBLIC_URL` | The exact HTTPS address of the tool server, ending in `/mcp`. |
| `PINLER_MCP_OIDC_ISSUER` | The issuer. Without it, only keys are accepted. |
| `PINLER_MCP_JWKS_URL` | The HTTPS address of the issuer's public signing keys. |
| `PINLER_MCP_OIDC_BINDINGS` | A JSON object from the subject of a person at the issuer to the workspace key they work with. |
| `PINLER_MCP_ORIGINS` | Web origins, separated by commas, whose pages may call the tool server from a browser. Needed for clients that run in a page, with keys too. |

## Track a keyword you found

To track a discovered keyword, call `prepare_keyword_rank_watch` with its `projectId`, `runId` and zero-based `observationIndex`. Read the returned keyword and market. Pass the same reference plus your chosen `providerId` and, when offered, `device` to `save_keyword_rank_watch`. The returned watch includes the source reference. Running and scheduling are separate actions.
