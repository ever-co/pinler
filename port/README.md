# Port ledger

Every table here names what the old product has, with the spec that ports it and whether it is done: `status` is open,
ported, replaced or not needed, and `target` and `proof` say where and how.

- The rows come from a scan of the old code. A name or a sentence the scan cannot see (built from parts, one word, written
  inside options, set by a library) stands in `port/built/<table>.csv` with the place that builds it and why the scan
  missed it. `node tools/port-ledger.mjs --built` writes those rows into the table, and `node tools/check-port-ledger.mjs`
  refuses a ledger that lost one.
- `operations.csv` holds the operations of the old API only: the API contract check, the recorded answers check and the
  Rust test helpers read every row there as an API operation. The routes of the MCP server itself (`/health`, `/mcp`, the
  protected resource metadata) are rows of `limits.csv` with the kind `address`, owned by the spec of the agent tools.
- `limits.csv` also holds the names a person, a customer's site, a stored row or another program depends on, by kind:
  limit, cookie, browser storage, header, code, name, pattern, page parameter, address, built name, download name,
  csv columns and command.
