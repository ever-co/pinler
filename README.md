# Ever Pinler

[Ever Pinler](https://pinler.com) is a marketing platform that helps people find your product in search and AI answers.
Start with a domain or a question. Inspect the pages cited in each answer, save the evidence, then repeat the check
to see what changed.

**Development status** · Pinler is being rebuilt. The TypeScript app is the reference implementation.
The Rust server and SolidJS app are under development. The [port ledger](docs/port-status.md) tracks feature parity.

| If you want to | Start here |
| --- | --- |
| Try a site audit or compare answers | [Run the TypeScript app](#the-typescript-app) and [create a research project](#first-research-project) |
| Work on the new implementation | [Build the Rust server](#the-new-server) and read the [module guide](docs/modules.md) |
| Add a provider or a destination | [Extensions](docs/extensions.md) and [Pinler Catalog](https://github.com/ever-co/pinler-catalog/tree/develop/destinations#proposing-a-change) |
| Contribute a fix | [Contributing](CONTRIBUTING.md) and [security reporting](SECURITY.md) |

People and audiences, campaigns, an inbox and automation are the next part of the platform. They are planned and not built yet: see [What is planned](#what-is-planned).

## What works today

The table covers the TypeScript app (`apps/web`, `apps/api` and `apps/mcp`).
Live results depend on the providers you connect, their permissions and their quotas.
Check [the roadmap](docs/roadmap.md) for verification status and [the guides](https://docs.pinler.com/) for setup.

| Area | What you can do | Guides |
| --- | --- | --- |
| Search | Find keywords, watch positions by market and device, compare the domains that rank, look at backlinks and local map grids. Most of it needs a connected supplier | [Search research](https://docs.pinler.com/search-research/), [Providers](https://docs.pinler.com/providers/) |
| AI answers | Ask the questions buyers ask on a schedule, see which answers name you and which pages they cite, compare two periods | [Answer visibility](https://docs.pinler.com/answer-visibility/), [Buyer questions](https://docs.pinler.com/buyer-questions/), [Comparisons](https://docs.pinler.com/answer-cohorts/) |
| Site health | Audit one page or up to 50 per crawl, from the live site or a saved page, with the observation behind every fix | [Site audits](https://docs.pinler.com/site-audits/) |
| Listings | Describe a product once, see which curated lists, registries, directories and launch platforms fit, prepare each entry, approve it, send it from your own account and follow it | [Submissions](https://docs.pinler.com/submissions/) |
| Mentions and press | Find pages worth asking for a mention, write and check a pitch, approve its exact text and send it from your own mail app. Write a press release that has everything an editor expects | [Prospects](https://docs.pinler.com/mention-prospects/), [Pitches](https://docs.pinler.com/mention-pitches/), [Press releases](https://docs.pinler.com/press-releases/) |
| Content | Turn research into a queue of headlines, write or generate articles, check and approve them, make pages from a table, publish to WordPress, Ghost, a GitHub repository or your own site, tell search engines | [Plan](https://docs.pinler.com/content-plan/), [Articles](https://docs.pinler.com/content-articles/), [Publishing](https://docs.pinler.com/content-publishing/) |
| Follow-up | Keep an action plan with owners, save briefs, repeat checks on a schedule, get alerts in the app, by email, Slack or Telegram, and share reports | [Planning](https://docs.pinler.com/planning/), [Agency reports](https://docs.pinler.com/agency-reports/) |
| Ever SI | Ask about a project in words. It answers from the stored records and asks before a saved check runs | [Research chat](docs/research-chat.md) |
| Free tools | Checks of a page, a site or a text that anyone can run without an account | [Free tools](https://docs.pinler.com/free-tools/) |
| Workspaces | Sign in with Ever ID, email or a social account, invite people as viewers, editors or owners, prove that a site is yours, export content | [Sign-in](https://docs.pinler.com/workspace-sign-in/), [Sharing](https://docs.pinler.com/share-a-workspace/) |
| API, agents, terminal | 283 API operations, 243 MCP tools, an agent skill for Claude Code, Codex and Cursor, the command line tool `pinler`, which you build from this repository. An integration key made in the app runs research and reads the results. Schedules, alerts, submissions, mentions and content need a credential the installation provisions | [API and MCP](https://docs.pinler.com/api-and-mcp/), [Agent skill](https://docs.pinler.com/agent-skill/), [`pinler`](docs/cli.md) |

Three rules hold in every area. A figure keeps the page or answer it came from. A paid check can be priced before it starts, and whoever runs the installation can limit paid runs per month. Nothing is sent or published in your name before that exact version was approved.

## What is in development

The second version is a new server in Rust and a new web app in SolidJS (`crates/`, `apps/app`, `packages/features`). It will replace the TypeScript app once it does everything that app does. Until then both stand side by side, both are tested, and each keeps its own tables.

| In the new version today | What it does beyond the TypeScript app |
| --- | --- |
| Overview, projects, sign-in, integration keys | shows all projects of a workspace beside each other |
| Site audit | crawls up to 10,000 pages and goes on after a restart, follows the health of the site from crawl to crawl |
| Visibility | asks each prompt as often a day as you choose, on each engine, with your own keys, and shows the price of a month before you save |
| Search and visits | reads your own search figures and visits every day and keeps them, from Bing Webmaster Tools, Matomo, Plausible, PostHog and Umami. Search Console and GA4 are read by the TypeScript app only, so far |
| Submissions and press | finds new lists every week, checks local listings, follows where a release was picked up |
| Alerts, providers, Ever SI | alerts also go to a signed webhook; Ever SI works with the tools of Pinler in your own rights and asks before a step that may cost money |
| Toolbox | finds, prices and runs marketing, sales and search tools from a catalog, with your own keys and inside a budget |
| Modules and plugins | switches each part on or off for a workspace |

Not in the new version yet: content, mentions, the free tools, the pages for research runs and reports, and operators' own JavaScript modules. [docs/port-status.md](docs/port-status.md) counts what is left; it is written by a script from the tables in `port/`.

## What is planned

None of this can be used yet. The order and the details are in [docs/roadmap.md](docs/roadmap.md).

- **People, audiences and segments.** One record for each person and company, with where every fact came from; audiences people join through a form or that are brought in with proof of consent; segments that follow a rule and keep themselves up to date.
- **Campaigns.** One goal with its dates, budget and results, and everything that serves it: one e-mail or several over days, articles, pitches, listings, press.
- **Inbox.** Replies to pitches and e-mails in one list, with who takes care of each.
- **Delivery.** Your own sending domains and mail services, one list of people who must not be written to, limits, bounces and complaints.
- **Signals and scores.** Changes worth acting on, and who to write to first, each with its reason.
- **Automation.** What starts by itself on an event, waits, branches and stops at a goal or at a reply.
- **Assistants.** AI workers with a job, limits and a record of what they did, which ask before they send or spend.
- **Social posts, advertising and attribution.** Where visits and revenue come from, with the unknown share always shown.
- **A desktop app.** Pinler on one computer, with its database inside.

## Run it

### The TypeScript app

The [public documentation](https://docs.pinler.com/) covers the first research project, provider setup, deployment, and API and MCP integrations.

Install Node 26.15.0 or later and pnpm 12.29.0. From this directory:

```sh
pnpm install --frozen-lockfile
pnpm setup-local
pnpm build
pnpm start
```

Open [the workspace](http://localhost:4311). On a fresh setup, sign in with the key saved in
`.pinler/local-access-key`. Setup creates `.env` only if it is missing. For an existing configuration,
use the key from `PINLER_API_KEYS`. The local key file is written only if the configuration contains a
`local` entry. Keep both files private.

For a container installation, run `node scripts/setup.mjs` then `docker compose up --build`. Compose binds the API, web app and MCP service to loopback. A public deployment should configure its HTTPS reverse proxy and set `PINLER_PUBLIC_URL` to the web app's canonical origin.

### The new server

One program answers the API, serves the web app, answers agents and does the background work. With Docker, one command builds it and starts it with its database:

```sh
docker compose -f compose.server.yaml up -d
```

Open [localhost:4311](http://localhost:4311) and sign in with the key in `.pinler/local-access-key`. No account is needed. The first build compiles everything, so it takes a while. The first start writes that key and `.env` with the secrets of this installation. Keep a copy of `.env`: the accounts you connect can only be read with its `PINLER_CREDENTIALS_SECRET`. When the start ends with an error about `setup`, `docker compose -f compose.server.yaml logs setup` says what is wrong with the settings, and the server stands still until they are right. Other settings go into `.env` too, and the same command brings them to the server. After `git pull`, run it with `--build` to update. The database and the stored files stay in volumes of their own.

It uses the same ports as the TypeScript app, so stop that one first. Both read the `.env` of their folder, so to run them side by side, give the new server a copy of the repository in a folder of its own. Start it there once, then set `PINLER_WEB_PORT`, `PINLER_API_PORT` and `PINLER_MCP_PORT` in the `.env` it wrote and run the command again. The address in the browser follows the port. If that `.env` has a `PINLER_PUBLIC_URL`, change its port as well, because people can sign in only at that address. The two keep their data apart.

The start is refused when `.env` has another `PINLER_CREDENTIALS_SECRET` or `PINLER_POSTGRES_PASSWORD` than before, or lacks one, so nobody loses the last copy by accident. After a change on purpose, run `docker compose -f compose.server.yaml run --rm setup --accept-changed-secrets` once.

Without Docker it needs PostgreSQL 18 or 19 with an empty database of its own, the Rust version of `rust-toolchain.toml`, and Node and pnpm as above.

Run the following in a POSIX shell and replace every example value.
Use a random API key of 32 to 512 printable ASCII characters without spaces. Use separate random values
for the session secret and the 32-byte credentials key. Never reuse the local test database for this build.

```sh
pnpm install --frozen-lockfile
pnpm --filter @ever-pinler/app build
cargo build --release --locked -p ever-pinler-server

export DATABASE_URL=postgres://user:password@127.0.0.1:5432/pinler_new
export PINLER_API_KEYS='{"local":"<replace-with-a-random-api-key>"}'
export PINLER_WEB_SESSION_SECRET='<random, at least 32 characters>'
export PINLER_CREDENTIALS_SECRET='<32 random bytes, in base64>'
export PINLER_WEB_DIR=apps/app/dist
target/release/ever-pinler-server
```

The server makes its tables at the first start. Open [localhost:4311](http://localhost:4311) and sign in with the key from `PINLER_API_KEYS`. The API answers at `http://127.0.0.1:4310/v1` and the agent tools at `http://127.0.0.1:4312/mcp`. `--roles api,web` starts a part of it.

The new server does not hand out its API document yet. The commands of `pinler` that read it first (`pinler api`, and those for submissions, press, mentions, content and reports) work with the TypeScript server today, and the commands of the toolbox with neither server.

### Hosted addresses

The product website lives at [pinler.com](https://pinler.com), the research workspace at [app.pinler.com](https://app.pinler.com), the API at [api.pinler.com](https://api.pinler.com/openapi.yaml), the agent endpoint at [mcp.pinler.com/mcp](https://mcp.pinler.com/mcp), and the manual at [docs.pinler.com](https://docs.pinler.com). Set `PINLER_PUBLIC_URL=https://app.pinler.com` for the hosted workspace and `PINLER_MCP_PUBLIC_URL=https://mcp.pinler.com/mcp` when enabling delegated MCP authorization. Self-hosted installations can use their own origins. Local setup uses loopback.

## First research project

1. Create a project with the site's domain, language and market.
2. Select **Site audit** and enter the public page to inspect. The collector reads crawl permissions and follows a bounded set of same-site links. Alternatively, supply an HTML snapshot for reproducible analysis.
3. Inspect the evidence and save a brief. Use the action tracker to prioritize fixes or record a Works execution reference. Run the same check again to compare results.
4. Add keyword and prompt checks to the watchlist. Configure a supplier to collect fresh results, or import a captured answer with its citations. The dashboard reports the number of observations supporting each metric.
5. Open **Providers** to activate a research adapter or connect Search Console and GA4. Google connections require an operator-configured OAuth client and read access to the selected properties.

A finished brief can go to a person, an agent or [Ever Works](https://app.ever.works), which can use it in its content pipelines.

## How it is built

The new version is made of small parts that never reach into each other.

- A **module** owns one thing Pinler can do, from its tables to its pages: site audits, submissions, alerts. It can be switched off for an installation or for one workspace, and the others go on. [Writing a module](docs/modules.md)
- A **plugin** connects one outside system: a search supplier, a model, a mail server, a way to sign in. It gets only the rights it asked for and was given. [Writing a plugin](docs/plugins.md)
- A **contract** is where they meet: a small description of what is asked and what is answered, with a suite of tests every implementation has to pass and a stand-in for tests.

Every operation of the API is described in one document, and the agent tools are made from it, so a new feature reaches the web app, the API and agents together. New areas, such as campaigns, come in as modules beside the ones that exist.

| Component | Responsibility |
| --- | --- |
| `crates/core`, `crates/contracts`, `crates/plugin-api` | the types every part uses, and the contracts between the parts |
| `crates/modules`, `crates/plugins` | the modules and the plugins |
| `crates/api`, `crates/server`, `crates/worker`, `crates/web`, `crates/mcp` | the server: `crates/api/src/compose.rs` is the one file that names modules and plugins |
| `crates/pinler` | the command line tool |
| `apps/app`, `packages/{contract,features,kit,runtime,shell}` | the SolidJS web app: one feature package for each module, on one kit of parts ([guide](docs/web-kit.md)) |
| `catalog/`, `packages/destinations` | the [offline bundle](catalog/README.md) from [Pinler Catalog](https://github.com/ever-co/pinler-catalog) and the TypeScript destination engine |
| `apps/docs` | the documentation site |
| `apps/web` | Next.js App Router and React, Tailwind, and TanStack Query for research state and polling |
| `apps/api` | NestJS, tenant credentials, Drizzle schema and migrations, durable collection jobs, watchlists, action tracking and briefs |
| `apps/mcp` | Authenticated Streamable HTTP tools sharing the API's project permissions |
| `packages/plugin-sdk` | Versioned contracts for research providers, page inspection and recommendation rules |
| `packages/providers` | Data and evidence collectors, supplier adapters, audit rules and research result normalization |
| `packages/plugins` | the alert channels of the TypeScript app: email, file, Slack and Telegram |
| `packages/agent-skill` | The agent skill and client packages that connect Claude Code, Codex and Cursor to the MCP tools |
| `port/`, `tests/golden` | what the TypeScript app does, line by line, and the answers the new server has to match |

## Working on Pinler

[AGENTS.md](AGENTS.md) has the commands, the checks and the rules of the repository, for people and for agents.

Pinler uses [GitHub Spec Kit](https://github.com/github/spec-kit). Start with the [constitution](.specify/memory/constitution.md), [research specification](specs/001-research-roadmap/spec.md), [implementation plan](specs/001-research-roadmap/plan.md) and [acceptance tasks](specs/001-research-roadmap/tasks.md). The checked-in Codex integration and PowerShell scripts were generated with Specify CLI 1.4.5. To validate this feature on a fresh checkout, run:

```powershell
$env:SPECIFY_FEATURE_DIRECTORY = 'specs/001-research-roadmap'
./.specify/scripts/powershell/check-prerequisites.ps1 -Json -RequireTasks -IncludeTasks
```

[Ever SI research chat](docs/research-chat.md) · [Configure providers and extensions](docs/extensions.md) · [Agent and Works integration](docs/integration.md) · [Agent tools](docs/agent-tools.md) · [Command line](docs/cli.md) · [API configuration and resources](apps/api/README.md) · [OpenAPI contract](apps/api/openapi.yaml) · [Roadmap and release scope](docs/roadmap.md) · [Image inventories and notices](docs/distribution.md)

## Licence

Pinler code is licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) and [CREDITS.md](CREDITS.md)
for attribution and the terms of third-party material.

The [98 original playbooks and guide](https://github.com/ever-co/pinler-catalog/tree/develop/destinations/ATTRIBUTION.md) retain their
[CC BY-SA 4.0 license](LICENSES/CC-BY-SA-4.0-destinations.txt). The rest of the catalog and its software use Apache-2.0.
