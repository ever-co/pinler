# Ever Pinler research API

NestJS serves tenant-scoped research operations at `/v1`. Drizzle manages the relational schema. Collection workers persist queued runs first and store the resulting evidence and action recommendations together.

## Start

From the monorepo, install dependencies and build the provider package and API. Set `PINLER_API_KEYS` to a JSON object mapping tenant slugs to unique random bearer tokens (32–512 printable non-space ASCII characters). For example, this PowerShell command provisions an ephemeral local account without printing its credential:

```powershell
$token = node -p "require('node:crypto').randomBytes(32).toString('base64url')"
$env:PINLER_API_KEYS = @{ local = $token } | ConvertTo-Json -Compress
pnpm --filter @ever-pinler/api start
```

Requests use `Authorization: Bearer <credential>`. Manage tenant accounts and rotate keys through the service environment. Keep tokens on the server. Changing this map requires an API restart. Provider credentials use the supplier package's environment configuration.

| Variable | Behavior |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection string. Production and multi-process workers use the same database. Migrations take a per-database advisory lock. |
| `PINLER_DB_DRIVER` | Set to `postgres` to use standard `PGHOST`, `PGPORT`, `PGUSER`, `PGDATABASE` and `PGPASSWORD` settings. Compose uses this option. |
| `PINLER_DATA_DIR` | Single-process PGlite storage directory used when PostgreSQL is unconfigured. Defaults to .pinler-data relative to the API process. Preserve this directory between runs. Use memory:// for disposable tests. |
| `PINLER_API_HOST`, `PINLER_API_PORT` | Bind host and port (defaults 127.0.0.1 and 4310). A container may bind 0.0.0.0. |
| `PINLER_API_KEYS` | Tenant provisioned bearer tokens as described above. Distinct projects belonging to the same tenant are visible to every user holding that tenant credential. |
| `PINLER_METERED_RUN_LIMITS` | Optional JSON object of monthly metered execution limits, e.g. {"*":100,"local":3}. A tenant setting overrides the wildcard. Zero blocks paid operations. |
| `PINLER_CREDENTIALS_SECRET` | Encryption key for tenant credentials and OAuth challenges. Encode 32 cryptographically random bytes as hex, base64 or base64url. Keep a recoverable copy with the database backup. All API replicas require the same key. |
| `PINLER_GOOGLE_OAUTH_CLIENT_ID`, `PINLER_GOOGLE_OAUTH_CLIENT_SECRET`, `PINLER_GOOGLE_REDIRECT_URI` | Optional OAuth web application settings. The hosted callback is https://app.pinler.com/oauth/google/callback. Register the exact frontend URL for each installation. HTTPS is required except on loopback. |

The process applies the versioned SQL migrations in `migrations/` before listening. To evolve the schema, edit `src/schema.ts` and run `pnpm db:generate` inside the API package. Commit all generated migration files. Use PostgreSQL backups for server deployments. Shut down the standalone API before copying its PGlite data directory.

## Resources

| Method and resource | Request or result |
| --- | --- |
| GET /health | Service liveness |
| GET /openapi.yaml | Machine-readable OpenAPI 3.1 contract |
| GET /v1/providers | Catalog, capabilities, operation descriptions and current tenant configuration |
| GET, PATCH, DELETE /v1/providers/:providerId/settings | Read configuration metadata, change activation or update listed credential fields, or disconnect. Null removes an individual field. Secret values are write-only. |
| POST /v1/providers/:providerId/oauth/start | Obtain a short-lived Google authorization URL with read-only scope and a PKCE challenge. |
| POST /v1/providers/:providerId/oauth/complete | Complete a consent flow using the code and state under the initiating tenant's session. |
| GET /v1/providers/:providerId/properties | Browse verified Search Console properties or GA4 property summaries for the authorized account. |
| GET /v1/usage | Current UTC month, consumed metered runs, configured limit and remaining allowance |
| GET, POST /v1/projects | List projects or create one with name, bare domain, optional ISO country market and language |
| GET /v1/projects/:id | Project detail |
| GET, POST /v1/projects/:id/runs | List runs or enqueue {providerId, capability, input}. A 202 response contains the persisted run and its ID |
| GET /v1/projects/:id/runs/:runId | Poll status, evidence, recommendations, incurred cost and failure state |
| GET /v1/projects/:id/runs/:runId/compare/:baselineId | Read two completed runs of the same research series for an evidence comparison |
| GET, POST /v1/projects/:id/estimates | Create or list saved preflight estimates. Creating an estimate reads up to 20 comparable completed costs in the same currency and reports expected metered executions. No supplier call is made. |
| GET, POST /v1/projects/:id/briefs | List briefs with evidence or create one from {runId}. Replaying a completed run's brief returns its original brief |
| GET, POST /v1/projects/:id/schedules | List checks or schedule {providerId, capability, input, intervalMinutes}. Range 15 minutes to one year |
| PATCH /v1/projects/:id/schedules/:scheduleId | Enable or pause using {enabled}. An already queued measurement can finish |
| GET /v1/projects/:id/dashboard?days=30 | Read run counts, rank samples by series, answer coverage by engine and method, citation sources and current action counts. Window 1–365 days. |
| GET, POST /v1/projects/:id/watchlist | Save or list named keyword, prompt, page, domain and custom measurements with provider, capability and input. |
| POST /v1/projects/:id/watchlist/:itemId/runs | Enqueue a saved measurement. The same idempotency header applies. |
| POST /v1/projects/:id/watchlist/:itemId/schedules | Schedule a saved live check by supplying intervalMinutes. Historical imports cannot be scheduled. |
| GET /v1/projects/:id/actions | List persisted evidence-linked recommendations ordered by priority. |
| PATCH /v1/projects/:id/actions/:actionId | Update priority, owner, status, externalRef or verificationRunId. Verified actions require a later completed same-series run. |

List endpoints accept `limit` (1–200, default 50) and `offset` (default 0), newest first. Run history optionally accepts a `series` hash from a previous run. Set an `Idempotency-Key` header on run submission to replay the original run. Reusing a key with different inputs returns 409. Each recommendation's zero-based evidence references identify observations in its run. Unavailable cost stays null. A completed run can have zero observations.

New checks run after the first interval. Missed intervals during downtime are coalesced into one current measurement. Workers use transactional row claims so multiple replicas can share PostgreSQL. A claimed run abandoned for an hour becomes failed. Investigate supplier usage before explicitly repeating it. Providers should have bounded network timeouts.

The usage counter reserves one unit atomically with the worker's claim before contacting any operation marked metered. A supplier can make or price several calls within that single execution. This limit counts research executions, including ambiguous supplier failures. The optional monetary cost on a completed run is recorded separately. Use the same quota settings on every worker replica.

## Provider connections

Providers initially use the deployment settings allowed for that tenant. Once a tenant stores its own fields, its credential object is passed as a unit. Partial updates change only named fields. DataForSEO login and password, for instance, both belong to the same connection. The provider catalog reports available capabilities even when an operation is disabled or needs credentials. New research requests and queued jobs check activation before contacting a provider. An already claimed job uses its captured connection configuration.

Sensitive fields and their nonsecret companions share an AES-256-GCM envelope authenticated against tenant, provider and purpose. The settings response returns field names, configuration time and values specifically marked nonsecret by the installed manifest. Disconnect clears the local envelope and any pending authorization and disables the provider. Re-enabling after disconnect permits deployment defaults again. A Google administrator can also revoke the external account grant in Google's connected applications.

For browser consent, start from the signed-in tenant session. Bind the returned state to that browser, then redirect to the authorization URL. At the registered callback, verify the browser state and forward the code and state to the API with the same tenant credential. A pending attempt expires after ten minutes and can be exchanged once. A new authorization requires selecting the property and domain again. Enable the Search Console API or both Analytics Admin API and Analytics Data API in the OAuth client project for the chosen source.

## Verification

Build the providers, then run `pnpm --filter @ever-pinler/api test`. The HTTP tests boot a real application and embedded database, provision isolated tenants, persist research and reopen it after restart. They exercise credential write-only behavior, tenant activation, OAuth state/PKCE and reporting property discovery using controlled provider responses.
