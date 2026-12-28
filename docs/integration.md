# Agent and Works integration

Each installation exposes a tenant-scoped REST API and a Streamable HTTP MCP server. A Works agent can discover research capabilities, run a scan, poll its result and retrieve a brief. Works owns any subsequent editorial task or publishing pipeline. A project can also use the web app or another MCP client on its own.

## Endpoints

| Interface | Local address | Authentication |
| --- | --- | --- |
| REST | `http://127.0.0.1:4310/v1` | Account integration key or provisioned workspace bearer key |
| MCP | `http://127.0.0.1:4312/mcp` | Account integration key, workspace bearer key or configured OAuth identity |
| Web | `http://localhost:4311` | Ever ID and other configured sign-in methods, or a provisioned workspace key |

Create a project in the web app or with `POST /v1/projects`. Connect an MCP client such as Codex, Claude Code or Cursor to the server URL using an Authorization header. A remotely hosted agent needs a publicly reachable HTTPS endpoint allowed by its egress policy. Keep browser origins explicitly scoped with `PINLER_MCP_ORIGINS` when direct browser clients are used.

## Connect your account

Sign in to the app, open **Integration keys**, and create a named key for your client. Choose **Read-only** to inspect results or **Research** to submit a manual measurement and prepare a brief. Copy the secret when Pinler shows it. The default expiry is 90 days. Use a separate key per integration so you can revoke one connection independently.

For hosted REST requests, send the key in the `Authorization: Bearer <key>` header to `https://api.pinler.com/v1`. The hosted MCP endpoint is `https://mcp.pinler.com/mcp`. Configure the same header through your client's private credential settings. In Ever Works, activate the native Pinler provider, set its MCP endpoint and credential, then grant its research tools to the intended agent. Use `list_projects` to check the connection. The response should include the projects you can see in the Pinler workspace for which you issued the key.

MCP clients discover the tools granted to their key. A read-only connection can open saved results. A research connection can also estimate costs, run a measurement and prepare a brief.

**Revoke** stops subsequent requests using that key. If you lose the secret, create a replacement, update the client and revoke the old key.

## Research workflow

1. Discover `list_projects` and `list_providers`. Use the provider's published operation fields to construct the input.
2. Call `estimate_research` with the project ID, provider ID, capability and input to save a usage estimate. It shows planned calls for per-call operations and historical prices where available. Call `run_research` with those fields and a stable request key, then poll `get_run` until completed or failed.
3. Inspect evidence, source links and action priorities. Call `create_brief` when an editorial or technical team wants to act. `list_briefs` retrieves the handoff.
4. Use `get_dashboard`, `list_actions`, `list_watchlist`, `list_runs` and `compare_runs` for follow-up. Installation operators can also check `get_usage`. Retain the original run and brief IDs in the consuming workflow.

## Ever Works

The native research plugin uses a Pinler tenant connection. The external research plugin accepts another compatible service's endpoint and API credential at runtime. Enable a provider in Works, configure its MCP connection, then bind it to the authorized agent. The two plugins can coexist. Tool grants, permissions, provider selection and project access all apply. External credentials stay on the server.

## OAuth clients

For clients that discover an OAuth authorization server, configure a trusted OIDC issuer that issues JWT access tokens with audience set to the public MCP resource and scope `pinler:research`. Register the client and its callback URL with that issuer. Configure the MCP service:

| Variable | Meaning |
| --- | --- |
| `PINLER_MCP_PUBLIC_URL` | Exact HTTPS resource URL ending in `/mcp` |
| `PINLER_MCP_OIDC_ISSUER` | Expected JWT issuer and authorization server published in protected resource metadata |
| `PINLER_MCP_JWKS_URL` | Trusted issuer's HTTPS public signing-key endpoint |
| `PINLER_MCP_OIDC_BINDINGS` | Server-side JSON object mapping authorized issuer subject identifiers to Pinler tenant API keys |

Discovery is served at `/.well-known/oauth-protected-resource/mcp`. The gateway verifies signing key, issuer, resource audience, expiry, issued-at claim, subject mapping and scope before a tenant operation. An issuer can be operated independently or provided by the organization's identity system. Direct bearer clients do not require an issuer.
