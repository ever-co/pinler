---
title: Workspace sign-in
description: Choose a sign-in method, connect Ever ID and configure account access for a self-hosted workspace.
---

No account yet? You can [start without one](./start-without-sign-up.md) and sign in later: your work moves into the account.

Open your project link and choose **Sign in with Ever ID** when your installation offers it. After signing in with Ever ID you return to the original project. To work in someone else's workspace, ask one of its owners for an [invitation link](./share-a-workspace.md). A first sign-in opens a personal workspace where you can create a project.

Depending on your installation, you can also sign in with a verified email and password, request a single-use email link, or use a configured social provider. Email links expire after ten minutes. **Forgot password** sends a recovery link through the installation's mail service. **Sign out** revokes the Pinler session. An Ever ID sign-out can also return through the identity service.

To use an administrator-issued key, choose the workspace access key option. API and MCP clients can continue using their separately provisioned credentials. Signing in to Pinler with Google is separate from granting read access to a Search Console or Analytics property.

## Connect another sign-in method

Open **Sign-in methods** in your workspace. Select **Connect** beside Ever ID or another available provider and complete its consent screen using the email address you verified with Pinler. Your projects and workspace assignment stay with the same Pinler account. If your last sign-in was over 15 minutes ago, sign out and sign in again to make changes.

An email match alone never connects accounts. For Facebook, sign in to Pinler with a verified method first, then connect Facebook here. You can subsequently use the connected Facebook identity from the sign-in screen. Select **Disconnect** to remove a provider when another available sign-in method can open your account. Manage your password through **Forgot password**.

## Use a client with your account

Open **Integration keys** to connect Ever Works, an MCP client or a REST application to your projects. Choose a name that identifies the client and select **Read-only** or **Research** access. Copy the secret when it appears. Store it in the client's secret settings. The hosted MCP endpoint is `https://mcp.pinler.com/mcp`. Send the key as a bearer credential.

Use the integration list to check each key's expiry or revoke it. Account administration, supplier connections, schedules and sharing require a separate authorization.

## Register Ever ID

Register a confidential web client for each app environment. Set its callback to `https://<app-host>/api/auth/callback/ever-id` and its post-logout destination to `https://<app-host>/`. Use the dedicated application client with the authorization code flow, S256 PKCE, client-secret Basic authentication, and the scopes `openid profile email`.

Set these variables on the API. Supply all secrets through the installation's secret store.

| Setting | Purpose |
| --- | --- |
| `PINLER_AUTH_URL` | The exact public web origin, such as `https://app.pinler.com`. |
| `PINLER_AUTH_SECRET` | A random signing and encryption secret of at least 32 characters, shared by API replicas in one environment. |
| `PINLER_EVER_ID_ISSUER` | The environment's Ever ID issuer. |
| `PINLER_EVER_ID_CLIENT_ID`, `PINLER_EVER_ID_CLIENT_SECRET` | Credentials for this environment's registered Pinler app. |
| `PINLER_AUTH_SMTP_URL`, `PINLER_AUTH_EMAIL_FROM` | An authorized SMTP transport and sender for verification, password recovery and sign-in links. |
| `PINLER_AUTH_EMAIL_PASSWORD`, `PINLER_AUTH_MAGIC_LINK` | Set an individual method to `false` to turn it off when mail is configured. |
| `PINLER_AUTH_<PROVIDER>_CLIENT_ID`, `PINLER_AUTH_<PROVIDER>_CLIENT_SECRET` | A dedicated pair for each enabled social provider. Supported prefixes are `GOOGLE`, `GITHUB`, `FACEBOOK` and `LINKEDIN`. The callback ends in `/api/auth/callback/<lowercase-provider>`. |

Keep the web origin in `PINLER_PUBLIC_URL` consistent with `PINLER_AUTH_URL`. Browser requests use same-origin `/api/auth/` routes. The API's `GET /v1/auth/methods` returns the configured methods. Without account configuration an existing key-based installation continues to offer its workspace key form.

Set `PINLER_TERMS_URL` and `PINLER_PRIVACY_URL` on the web app to the addresses of your own Terms and Privacy Policy. The sign-in page and the page that opens a workspace without an account then tell people they agree to them, with a link to each. Neither has a default. A document without an address is not mentioned.

## Assign an existing workspace

An [invitation link](./share-a-workspace.md) needs no configuration and keeps the person's own workspace. To place an account in an operator tenant instead, create the user through the configured sign-in flow. Look up their immutable `auth_users.id` in the operator database, confirm the identity and the intended tenant with its owner, and set `PINLER_AUTH_WORKSPACE_BINDINGS` to a JSON object mapping that account ID to the existing tenant slug. Reload the API deployment to apply or withdraw the assignment. Future requests use the current assignment even when the browser already has a session. The application does not move projects or combine accounts by email address.

Personal workspaces use their own supplier connections. A researcher can enter a provider credential in the project's provider settings. Deployment-level supplier keys remain available to the operator-configured tenants. Keep the identity secret and identity tables with the protected research database backup.

## Forwarded client addresses

Sign-in requests use database-backed limits across replicas. If your ingress **overwrites** a client-IP header on every entry, set `PINLER_AUTH_CLIENT_IP_HEADER` on the web service and a separate random `PINLER_AUTH_RELAY_SECRET` of at least 32 characters on both web and API. Otherwise leave the header unset and the API uses its socket peer.
