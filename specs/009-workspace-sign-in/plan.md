# Implementation plan

Mount Better Auth beside the Nest research API using the existing Drizzle connection and migrations. Keep accounts, verified email challenges, OIDC state, sessions and request limits server-side. Issue host-only cookies at the web origin through a narrow Next proxy. Resolve the active account to a tenant on every research request.

Use a dedicated confidential OpenID Connect client per environment for Ever ID. Follow the company app's verified-subject and explicit account-linking model. Keep independently configured social providers and transactional mail delivery separate from the data providers used for research.

Exercise first sign-in, deep-link return, repeat sign-in, tenant isolation, normal sign-out, expired credentials, email verification and recovery. Check existing access-key research and MCP clients. Follow the normal environment promotion and backup procedures.
