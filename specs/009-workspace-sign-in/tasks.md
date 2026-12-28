# Workspace sign-in tasks

- [x] Deliver the account and session tables, Drizzle migration, Nest integration and tenant resolution. A native PostgreSQL upgrade recovered the pre-account project and retained it after migration 0010.
- [x] Enable Ever ID, explicit social providers, email/password and email-link sign-in according to operator configuration.
- [x] Add the browser routes, responsive sign-in methods, password recovery and unified sign-out.
- [x] Verify authorization, persistence, privacy, supplier credential isolation and accessibility using isolated identities, a controlled OIDC issuer and an isolated inbox. The browser reopened the original project, handled cancelled consent, completed password recovery and removed stale session cookies on key sign-in.
- [x] Provision three environment-specific Ever ID clients and verify the issuer recognizes each registered callback.
- [ ] Deploy the hosted login, exercise the public app-to-issuer route and record a signed-in session with a designated identity. Enable other hosted methods when those clients or delivery accounts are configured.
