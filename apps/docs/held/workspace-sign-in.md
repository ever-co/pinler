---
title: Workspace sign-in
description: Choose a sign-in method, connect Ever ID or Google and configure account access for a self-hosted workspace.
replaces_hash: 4997570e9496d1019b6ef9d9ffb7c041c55ecf19c5f9442920a6942519beffd2
---

Depending on your installation, you sign in with Ever ID, with Google, with a verified email and password, or with a
single-use link by mail. A mail link works for ten minutes. A link to choose a new password works for an hour. A
first sign-in opens a personal workspace where you can create a project. To work in someone else's workspace, ask one
of its owners for an [invitation link](./share-a-workspace.md).

Signing out ends the Pinler session. After an Ever ID sign-in, signing out can also end the session at Ever ID.
Signing in to Pinler with Google is separate from granting read access to a Search Console or Analytics property.

Where the installation allows it, you can also [start without an account](./start-without-sign-up.md) and sign in
later. The work you started moves into your account.

## Connect another sign-in method

You can connect Ever ID or Google to the account you already have. The provider must confirm the email address you
verified with Pinler; an email match alone never connects accounts. Your projects and workspace stay with the same
Pinler account. Connecting or disconnecting a method needs a sign-in from the last 15 minutes: sign out and sign in
again when it is older.

You can disconnect a method as long as another one can still open your account. One usable method always stays.

## Use a client with your account

Create an integration key to connect an MCP client, the command line or a REST application to your projects. Give it
a name of 1 to 80 characters that identifies the client, choose **Read-only** or **Research** access, and how many
days it works: from 1 to 365, 90 when you choose none. Copy the secret when it appears and store it in the client's
secret settings. The hosted MCP endpoint is `https://mcp.pinler.com/mcp`. Send the key as a bearer credential.

The list of your keys shows when each one ends, and you can revoke a key at any time. A key works in the workspace of
the person who made it. It cannot change modules, plugins or their accounts, and it cannot invite people or change
roles. See [Use the API and MCP](./api-and-mcp.md).

## Register Ever ID

Register a confidential web client for each environment. Set its callback to
`https://<app-host>/api/auth/callback/ever-id`. Pinler uses the authorization code flow with an S256 proof key, sends
the client secret in the authorization header, and asks for the scopes `openid profile email`.

Google works the same way, with its callback at `https://<app-host>/api/auth/callback/google`.

## Settings of a self-hosted server

The server reads these settings when it starts. Supply every secret through the installation's secret store.

| Setting | Purpose |
| --- | --- |
| `PINLER_AUTH_URL` | The https origin of every sign-in address, such as `https://app.pinler.com`. Without it, the origin of `PINLER_PUBLIC_URL`. Set alone, it is the address of the app too. |
| `PINLER_AUTH_SECRET` | At least 32 characters. The keys of sessions, mail links and sign-in attempts are derived from it. |
| `PINLER_EVER_ID_ISSUER` | The https origin of the environment's Ever ID. |
| `PINLER_EVER_ID_CLIENT_ID`, `PINLER_EVER_ID_CLIENT_SECRET` | The client of this server at Ever ID. |
| `PINLER_AUTH_GOOGLE_CLIENT_ID`, `PINLER_AUTH_GOOGLE_CLIENT_SECRET` | The client of this server at Google. |
| `PINLER_AUTH_SMTP_URL`, `PINLER_AUTH_EMAIL_FROM` | The mail server, with its password, and the sender of verification, password and sign-in mail. |
| `PINLER_AUTH_EMAIL_PASSWORD`, `PINLER_AUTH_MAGIC_LINK` | `false` turns off sign-in with a password, or with a link by mail. Both are on by default. |
| `PINLER_AUTH_WORKSPACE_BINDINGS` | A JSON object that gives the id of a person the workspace they work in. See below. |
| `PINLER_API_KEYS` | A JSON object that gives each workspace name its key. Needed when nobody can sign in and the demo is off. |
| `PINLER_WEB_SESSION_SECRET` | At least 32 characters. Seals the session of a key in a browser. Needed on a hosted or self-hosted server. |
| `PINLER_TERMS_URL`, `PINLER_PRIVACY_URL` | The addresses of your own Terms and Privacy Policy. Neither has a default. |

`GET /v1/auth/methods` returns the methods this server offers. Without any sign-in method, the server keeps working
with the keys of `PINLER_API_KEYS`. `PINLER_AUTH_RELAY_SECRET` is no longer needed: one server answers the app and the
API.

## Assign an existing workspace

An [invitation link](./share-a-workspace.md) needs no configuration and keeps the person's own workspace. To place a
person in a workspace the operator runs instead, let them sign in once. While they are signed in,
`GET /v1/auth/session` returns their id as `userId`. Confirm the identity and the intended workspace with its owner,
then set `PINLER_AUTH_WORKSPACE_BINDINGS` to a JSON object that maps that id to the workspace name. Restart the
server to apply or withdraw the assignment. Pinler does not move projects or combine accounts by email address.

## Forwarded client addresses

Sign-in attempts are counted per network in the database, so every server counts together. If your ingress
**overwrites** a client-address header on every request, name it in `PINLER_CLIENT_IP_HEADER`. The earlier names
`PINLER_AUTH_CLIENT_IP_HEADER` and `PINLER_PUBLIC_TOOLS_CLIENT_IP_HEADER` still work. When several are set, the first in
this order counts for everything, and the log says at the start when they name different headers. Otherwise leave them
unset, and the server uses the address of the connection.

A hosted server without this header says so in its log at the start. Behind a proxy everybody who is not signed in then
counts as one network and shares the limits below.

## How often somebody may call

A hosted or self-hosted server counts requests by the minute. Whoever sends more gets the status 429, and the header
`Retry-After` says how many seconds to wait. Pinler on your own computer has no such limit.

| Setting | What it counts | Without a setting |
| --- | --- | --- |
| `PINLER_RATE_LIMIT_STANDARD` | Reading and changing records: together for each signed-in person, each integration key and, where nobody is signed in, each network | `1200/60`, which is 1200 requests in 60 seconds. A key of `PINLER_API_KEYS` has 6000, because everybody who holds it shares them |
| `PINLER_RATE_LIMIT_ATTEMPT` | What somebody could guess, for each network: a sign-in, a mail link, an invitation, the link to a shared report | `120/60` |

Write a limit as requests, a slash and seconds. A limit for one kind of caller stands behind its name and leaves the
others as they are:

```sh
PINLER_RATE_LIMIT_STANDARD=integration_key=6000/60
PINLER_RATE_LIMIT_ATTEMPT=600/60
```

The kinds are `account`, `visitor`, `integration_key`, `operator_key`, `demo_role`, `public_link` and `assistant`. A
limit without a name is for everybody, also for a key of `PINLER_API_KEYS`, so give that key its own number behind it:
`3000/60, operator_key=12000/60`. Each server counts for itself: with three servers a caller can reach up to three times
as much.

Raise the second limit when many people behind one address open a shared report or accept an invitation in the same
minute, for example in a large office. Tries at a password have a narrower limit of their own that no setting changes.
The free checks have theirs too, see [Free tools](./free-tools.md).

A request also has a limited time. Its body has 30 seconds and one second more for every 10,000 bytes that arrived, and
the server answers 408 after that. A request that only reads ends after 100 seconds with the status 504.
