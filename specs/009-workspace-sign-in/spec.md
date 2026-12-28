# Browser sign-in for research workspaces

An analyst can open a Pinler project from a link, choose an available sign-in method, and return to the project. Ever ID is the primary hosted identity provider. Operators can enable verified email and password, a single-use email link, and individual social providers. A self-hosted installation can continue to use its existing workspace access keys.

## Acceptance

1. An Ever ID user signs in through their environment's registered confidential client. The return to Pinler uses a verified identity, a single-use authorization flow, and the original local project path. Repeated sign-ins open the same workspace. Distinct identities receive isolated workspaces.
2. Methods advertised on the login screen reflect the running configuration. Email ownership is verified before password sign-in. Email links expire and can be consumed once. A local sign-out revokes the server session and returns the browser to sign-in.
3. An identity's email address or an external organization claim alone cannot grant access to an existing workspace. An administrator can explicitly assign a registered Pinler account to an existing tenant. Changes in assignment apply on the next authenticated request.
4. Existing API keys, worker credentials, machine MCP clients and Google property consent keep their current meaning. New personal workspaces have no allowance for operator-funded supplier calls by default.
5. Prove the scoped Drizzle migration on embedded and native PostgreSQL, session isolation across browser clients, local and hosted entry points, and desktop/mobile light and dark sign-in. Record operator-provisioned clients and any identity or inbox still needed for a live user check.
