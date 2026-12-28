# Industry and locale research packs

An analyst opens Watchlist, previews a pack against the selected project, inspects each provider, resolved query and readiness, then saves the checks for later use. An industry pack can apply broadly. A locale pack declares its market and language so operators can review the exact reason for a mismatch.

## Acceptance

- A pack declares a unique ID, schema version, revision, audience, check identities and required provider operations. Operators can install data-only JSON definitions alongside built-ins.
- The preview exposes resolved input and optional supplier configuration requirements before any write. Unknown providers, operations, fields and unresolved placeholders cannot enter a watchlist.
- Applying a compatible revision atomically adds the missing watch items. Concurrent applies and retries return the same watch IDs. Existing, divergent items remain visible without silently rewriting them.
- Applying a pack creates no run, schedule or supplier request. The existing Watchlist owns execution and scheduling.
- The REST and MCP interfaces enforce project tenancy. A changed revision or incompatible locale is rejected. A tenant cannot preview or apply against another tenant’s project.
- A browser can preview and apply a pack, then find its checks in the ordinary Watchlist after reload. Saved checks survive restart and match the preview.