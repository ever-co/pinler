---
title: Run a local workspace
description: Start the independently hosted platform or point clients at an existing deployment.
---
Install Node.js 26.15.0 or later and pnpm 12.29.0. Run these commands in the repository root.

```sh
pnpm install --frozen-lockfile
pnpm setup-local
pnpm build
pnpm start
```

Open [localhost:4311](http://localhost:4311). Use the key stored in `.pinler/local-access-key`. Setup writes an ignored `.env` file and preserves previously configured credentials. Keep both files private.

| Service | Local endpoint |
| --- | --- |
| Research workspace | `http://localhost:4311` |
| Research API | `http://127.0.0.1:4310/v1` |
| MCP | `http://127.0.0.1:4312/mcp` |

The default local database uses PGlite and persists under `.pinler/data`. Use a single API process with this embedded database. For PostgreSQL, configure `DATABASE_URL` or use the repository’s Compose definition.

To enter without a key, set up a [sign-in method](./workspace-sign-in.md). People can then also [start without an account](./start-without-sign-up.md).

## Settings of the services

`pnpm setup-local` writes what a local start needs into `.env`. `pnpm start` reads that file and gives each of the three services its part. These are the settings an operator may want to change. The settings of a feature stand on its page: [sign-in](./workspace-sign-in.md), [starting without an account](./start-without-sign-up.md#settings-of-a-self-hosted-server), [providers](./providers.md#settings-of-a-self-hosted-server), [the free tools](./free-tools.md#set-up-on-your-installation), [submissions](./submissions.md), [publishing](./content-publishing.md), [Ever SI](./research-chat.md#connect-a-model-on-your-own-installation) and [the tool server](./api-and-mcp.md#sign-in-for-tool-clients).

| Setting | Where | Purpose |
| --- | --- | --- |
| `PINLER_PUBLIC_URL` | all three | The address people open, such as `https://pinler.example.com`. |
| `PINLER_API_KEYS` | API | A JSON object from the name of a workspace to its key. A key has 32 to 512 printable characters. |
| `PINLER_WEB_SESSION_SECRET` | web | At least 32 characters. Seals the session of a person who entered with a key. |
| `PINLER_CREDENTIALS_SECRET` | API | 32 random bytes, as `pnpm setup-local` writes them. Encrypts the provider keys people save. Without the same value a restored database cannot read them. |
| `DATABASE_URL` | API | The PostgreSQL database. |
| `PINLER_DB_DRIVER` | API | `postgres` uses PostgreSQL without `DATABASE_URL`, with the usual `PGHOST`, `PGPORT`, `PGUSER`, `PGPASSWORD` and `PGDATABASE`. |
| `PINLER_DATA_DIR` | API | The folder of the embedded database. `.pinler/data` with `pnpm start`. |
| `PINLER_POSTGRES_PASSWORD` | Compose | The password of the PostgreSQL that Compose starts. |
| `PINLER_API_HOST`, `PINLER_API_PORT` | API | Where the API listens: `127.0.0.1` and `4310`. `PORT` is read when `PINLER_API_PORT` is not set. |
| `PINLER_MCP_HOST`, `PINLER_MCP_PORT` | tool server | Where the tool server listens: `127.0.0.1` and `4312`. |
| `PINLER_API_URL` | web, tool server | Where the two reach the API: `http://127.0.0.1:4310/v1`. |
| `PINLER_PROVIDER_ENV_FILE` | `pnpm start` | A second file with settings, so that provider keys need not stand in `.env`. |

## Container setup

Run `node scripts/setup.mjs` and then `docker compose up --build`. Compose runs PostgreSQL and binds the application ports to loopback. A service that stops with an error, or with the machine, starts again by itself until you stop it with `docker compose stop` or `down`. Configure an HTTPS reverse proxy for shared access. Set `PINLER_PUBLIC_URL` to the exact workspace origin. Browser write requests validate this origin, and the MCP server uses it to link agents to the workspace page where a person enters a provider key.

The Linux amd64 redistribution profile requires a reviewed notice catalog matching the locked native packages.
The checked-in catalog covers older compiler and image-processing packages. Keep distribution on hold until
the version and notice checks pass. To test a reviewed build, run setup and use the image tag from Compose.

```sh
node scripts/redistribution-context.mjs | docker build --platform linux/amd64 --build-arg PINLER_RUNTIME_TREE=redistribution -t ever-pinler:local -
docker compose up --no-build
```

The profile keeps the Next compiler in the build stage. The running services use the compiled application, its sources, migrations, extensions and an inventory of the delivered dependencies.

Use a POSIX shell for the binary pipe above. The build selects files from the current Git commit. The sign-in page and workspace header then offer **Download source code** at `/source/ever-pinler-source.tar.gz`. The archive includes a file manifest with the source commit and Git blob IDs, migrations, lockfile and Docker recipe. To rebuild a downloaded workspace without repository access, use:

```sh
docker build --platform linux/amd64 --build-arg PINLER_RUNTIME_TREE=redistribution -t ever-pinler:local - < ever-pinler-source.tar.gz
```

## Send alerts to Telegram, Slack or email

Project members pick where an alert rule delivers on the project's **Alerts** page. The project inbox always works. The API can also send alerts to a Telegram chat, a Slack channel or an email list through sink modules bundled in the repository and the Compose image. Each one sends to the single chat, channel or list set by its settings. [Get alerts](./alerts.md) describes the rules and the inbox.

| Destination | Sink ID | Module in the Compose image | Settings on the API |
| --- | --- | --- | --- |
| Telegram chat | `telegram` | `/srv/packages/plugins/alert-telegram/index.mjs` | `PINLER_ALERT_TELEGRAM_BOT_TOKEN` from BotFather and `PINLER_ALERT_TELEGRAM_CHAT_ID`, a chat ID such as `-1001234567890` or a public `@channelusername`. Add the bot to that chat. |
| Slack channel | `slack` | `/srv/packages/plugins/alert-slack/index.mjs` | `PINLER_ALERT_SLACK_WEBHOOK_URL`, the HTTPS URL of an incoming webhook created for the channel. |
| Email | `email` | `/srv/packages/plugins/alert-email/index.mjs` | `PINLER_ALERT_EMAIL_SMTP_URL` and `PINLER_ALERT_EMAIL_FROM`, the SMTP transport and sender for alerts, and `PINLER_ALERT_EMAIL_TO`, one or more comma-separated addresses. |
| Folder on the server | `local-file` | `/srv/packages/plugins/alert-file/index.mjs` | `PINLER_ALERT_FILE_DIR`, an absolute folder the API may write to. Each alert becomes one JSON file. |

To turn a destination on, set its settings, add its module path to the comma-separated `PINLER_ALERT_SINK_MODULES`, grant its sink ID to each tenant that may use it in `PINLER_ALERT_SINK_GRANTS`, then restart the API. Outside a container, use the absolute path of the same file in your checkout. For example, this grants Telegram and Slack to the `research-team` tenant in Compose:

```sh
PINLER_ALERT_SINK_MODULES=/srv/packages/plugins/alert-telegram/index.mjs,/srv/packages/plugins/alert-slack/index.mjs
PINLER_ALERT_SINK_GRANTS={"research-team":["telegram","slack"]}
```

The email settings leave sign-in untouched. When both alert sender settings are unset, the email sink reuses the sign-in sender in `PINLER_AUTH_SMTP_URL` and `PINLER_AUTH_EMAIL_FROM`. Those two also turn on email sign-up and magic links, see [workspace sign-in](./workspace-sign-in.md). To use them for alerts without sign-up, also set `PINLER_AUTH_EMAIL_PASSWORD=false` and `PINLER_AUTH_MAGIC_LINK=false`. Compose passes the alert settings to the API and leaves the sign-in settings to you.

Members of a granted tenant then see the destination by name under **Deliver to**. The API refuses to start while a listed module misses a required setting. Every granted tenant sends to the same destination, so grant a sink only to tenants whose members may all read it.

Each message says what happened and when, then links to the run. An alert Pinler raises itself first links to the panel where you act on it: **Submissions** for a removed listing or the weekly summary, **Mentions** for a reply that needs you, a draft ready to read, or a page that started or stopped mentioning the product. A rank change also links to the earlier run. Opening a link only shows the page in the workspace. Links use `PINLER_PUBLIC_URL` on the API, or `PINLER_AUTH_URL` when only that one is set. Without either, the message names the project and run IDs instead. A refused or unreachable destination is retried up to three times, then the project inbox shows the delivery as failed with **Retry delivery**. When Telegram or Slack asks to wait three seconds or less, the sink waits once and sends again. A longer rate limit or a burst of alerts can still end as failed, and a timeout after the service accepted a message can repeat it. Tokens, webhook URLs and SMTP credentials never appear in an error.

## Access and recovery

Provision distinct machine credentials in `PINLER_API_KEYS` for tenant API and MCP access. To enable interactive accounts, configure [workspace sign-in](./workspace-sign-in.md). Back up the database, web session, identity-signing and credential-encryption secrets together. The local API health endpoint is `http://127.0.0.1:4310/health`.

## Run a public demo

[Look around in a demo](./demo.md) describes a demo as a visitor meets it. A demo installation opens with role buttons in place of the sign-in form. Each role opens its own workspace filled with invented sites, captured answers, audits, reports and submissions, and that data is replaced on a schedule. The demo runs no live research: it analyzes captured answers and saved pages only. It also refuses provider keys, account connections, GitHub, reads of outside pages, AI writing, publishing and the free tools.

| Setting | Where | Value |
| --- | --- | --- |
| `PINLER_DEMO` | API and web | `true` |
| `PINLER_DEMO_SECRET` | API and web | The same random value of at least 32 characters on both. The role keys are derived from it. |
| `PINLER_DEMO_RESET_HOURS` | API | Hours between two resets, from 1 to 720. Defaults to 24. |
| `PINLER_DEMO_SIGN_UP_URL` | Web | The https address behind **Create your workspace**. |

Give a demo its own database. Each reset removes everything in the role workspaces and seeds them again. Projects of the tenants in `PINLER_API_KEYS` are kept.
