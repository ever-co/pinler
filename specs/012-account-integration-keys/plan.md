# Integration key plan

Store a digest of a cryptographically random bearer credential, its owner, issuance workspace, label, scope and expiry through Drizzle. Resolve the digest and current account assignment on each authorized request. Check expiry and revocation before serving the request.

Reuse the verified browser session, recent authentication and same-origin relay for management. Keep credentials out of URLs, query keys, persistent browser storage, logs and list responses. The one-time reveal lets the owner copy the credential into their client's server-side secret configuration.

Exercise the actual REST and MCP entry points and the released Works integration against a local verified account. Verify that revocation takes effect on the next read, both scopes enforce their documented boundaries and tenant reassignment preserves isolation.
