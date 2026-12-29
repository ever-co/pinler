# The command line tool `pinler`

`pinler` uses Pinler from a terminal, a script or an agent. It speaks the public API, so it works with the hosted
server at `https://api.pinler.com` and with a server you run yourself, the TypeScript one of today and the Rust one
that replaces it. Its source is `crates/pinler`.

`ever-pinler` is the same program under its full name, and `ever pinler` starts it. Every way to install it below
gives both names.

## Install

To build from this checkout, run `cargo install --path crates/pinler` at the repository root.
The installers and npm command require a published build for your platform.

```sh
sh scripts/cli/install.sh                                  # Linux and macOS: into ~/.local/bin
powershell -File scripts/cli/install.ps1   # Windows: into %LOCALAPPDATA%\Programs\pinler
npm install --global ever-pinler-cli           # any system with Node 20 or later
cargo install --path crates/pinler             # from this repository
```

The install scripts are in `scripts/cli`. They take the archive of the system from the releases of the repository,
check it against `SHA256SUMS` and install nothing when it does not match. `PINLER_INSTALL_DIR` names another folder,
`PINLER_INSTALL_FROM` another place for the archives (an address or a folder). Keys on Linux are kept in a file only
you can read; Windows and macOS keep them in their keychain.

To build the archives: `node scripts/cli/package.mjs` builds for this computer and writes `dist/cli/pinler-<target>.zip`
or `.tar.gz` with the licence notices of every library, the checksums and the npm package of the system;
`node scripts/cli/npm.mjs` writes the npm package that starts it. Each system builds on its own. Nothing is published by
these scripts, and the npm packages stay private unless `--publishable` is given.

## Sign in

Make an integration key in the web app (Account, Integration keys), then:

```sh
pinler login                      # asks for the key and does not show it
pinler whoami                     # server, workspace, access of the key
```

Where no person can type, give the key in a variable or on the standard input:

```sh
PINLER_API_KEY=... pinler whoami
pinler login < key.txt
```

A key is never taken on the command line, because the history of the shell would keep it. `pinler login` checks the
key with the server, then keeps it in the keychain of the system: the Windows credential manager or the macOS
keychain. On Linux, where the keychain cannot be used, or with `PINLER_KEYCHAIN=off`, it is kept in `keys.json`, a file
only you can read, beside the settings. The settings never hold a key.

A key belongs to one workspace. To work with several, sign in once per key and give each sign-in a name:

```sh
pinler login --name agency
pinler login --name shop --server http://localhost:4310
pinler use                        # lists the sign-ins
pinler use shop                   # changes to one
pinler --workspace agency whoami  # one command with another one
pinler logout                     # forgets the sign-in in use; --all forgets every one
```

A key is only sent to the server it was made for, and only over an encrypted line or within this computer. In a network
you trust, `PINLER_ALLOW_HTTP=true` allows a plain one.

## Everyday work

```sh
pinler audit https://example.com          # the audit of a page and its site, followed until it ends
pinler audit https://example.org --quick  # the free checks of one page: outline, canonical address, broken links
pinler rank "crm for salons" "salon software"
pinler keywords "salon crm"               # ideas with volume and difficulty
pinler keywords crm --difficulty --market us
pinler projects add https://example.com   # and `projects list`, `show`, `use example.com`
pinler runs list                          # and `show ID`, `follow ID`, `compare ID BASELINE`
pinler mentions prospects                 # cited pages, prospects, contacts, buyer questions
pinler mentions pitches                   # prepare, draft, approve HASH ID, handoff, sent, skip; Pinler sends no pitch
pinler mentions threads                   # reply, follow-up, answer, redirect, check-mention, report
pinler submit readiness                   # the site first; then recommend, prepare, approve, send, check, the campaign
pinler submit found                       # new sites and lists the weekly look found
pinler submit authority                   # the product site's referring domains since the campaign started
pinler submit link-back SUBMISSION_ID     # read your own page for the badge or link the destination wants
pinler submit local                       # the business details and its local listings, as last read
pinler submit copy-campaign PROJECT_ID     # copy the campaign to other projects; overview reads all
pinler submit local-add --url URL         # add the page of a local listing and read it
pinler submit local-check                 # read every local listing again
pinler press start launch                 # press releases: change, approve, export; Pinler sends none
pinler press distribution ID              # the news services to send it on, the pages it went live on and the AI answers that cited them
pinler press pickup-add URL ID            # follow a page that carries the release and read it
pinler press journalists URL              # who wrote a news article; --urls takes a JSON list of 20
pinler content queue                      # headlines, briefs, articles, publishing
pinler content suggest --limit 5          # headlines from the project's keyword research, for you to decide
pinler content schedule HEADLINE          # puts it into the writing queue; decline takes it out of the plan
pinler content price HEADLINE --writer-id claude   # the most one article uses of your account; `write` starts it
pinler content approve HASH ARTICLE       # the content hash of the version you read, from `content show`
pinler content publish HASH ARTICLE       # your site shows that version from then on; `unpublish ARTICLE` takes it down
pinler content save-site --article-address "https://example.com/blog/{slug}"   # where your site shows its articles
pinler content add-webhook https://example.com/hooks/pinler   # it hears of every article that goes live or comes down
pinler report overview --days 7            # how the project is found; `portfolio` compares all of them
pinler report dashboard                   # actions, audits, estimates, usage
pinler models choices                     # which model does what; `list` has every connected one, `choose` is for an owner
pinler site-data search --group query     # your own search data, visits, index checks
pinler site-data social --days 7 --sort views --limit 5   # most viewed public posts
pinler do-not-write check ines@example.com   # may somebody be written to
pinler do-not-write add example.org --level workspace --note "They asked us to stop."
pinler visibility figures --days 30       # what answer engines say about your brand
pinler visibility run PROMPT_ID           # asks the engines now, with the price first
pinler visibility add-prompt "best booking app"   # says what asking it costs a day, and asks you first
pinler visibility to-ask                  # pages that answers cite beside a competitor, to ask for a mention
```

- `pinler audit` audits the site by a run of the server when the page belongs to one of your projects and your key may
  start research. Any other page gets the free checks, which need no key. Its JSON is the same in both cases: `mode`
  (`run` or `quick`), `url`, `project`, `run`, and `findings`, each with `severity` (`error`, `warning`, `info`, `ok`),
  `title`, `detail`, `url` and `check`.
- `rank` and `keywords` start one run per keyword with a provider that is set up, a free one first; `--provider` names
  one. A provider that costs money shows the price first and asks; `--yes` agrees.
- Research is followed until it ends, at most 30 minutes or `--wait` seconds; `--no-wait` starts it and writes its id, and
  `pinler runs follow ID` waits for it later. A run that fails ends with exit code 8, the month's limit with 6.
- `mentions`, `submit`, `press`, `content`, `do-not-write`, `models`, `report`, `site-data` and `visibility` list their verbs when called alone. Each verb is one operation of the API
  and takes its values as flags: `pinler submit prepare --help`. Sending, publishing and withdrawing ask first.

## Any operation: `pinler api`

Everything the API can do is reachable by name. The help of each operation is made from the API document of the server,
so it is always the help of the server you talk to.

```sh
pinler api list                   # every operation
pinler api list keyword           # those with the word
pinler api start-run --help       # values, kinds, allowed values, an example
pinler api list-projects --all    # every page
pinler api get-run --project example.com 3f1c2a9e-5b7d-4c1e-9a64-2d8f0b6e7c15
pinler api GET /v1/projects       # by the address, as the document writes it
```

- A name may be written as the document does (`listRuns`), with dashes (`list-runs`) or with underscores; the name of
  its agent tool works too.
- Values are flags: `--max-pages 5`, `--input.url https://example.com` for a member inside another one. A list takes the
  flag once per entry, or a JSON list. `--field name=value` gives a value whose name is also a flag of the program.
- `--document run.json` (or `-` for the standard input) reads all values from a JSON file; flags win over it.
- `--from-file name=notes.md` takes the text of one value from a file.
- Operations inside a project take `--project` with its name, site or id. Without it they use the project chosen with
  `pinler projects use`, or the only one there is.
- `--dry-run` shows the request and sends nothing. A request the server may receive twice gets an `Idempotency-Key`.
- An operation that may cost money, or cannot be undone, asks first. Where no person can answer, `--yes` agrees;
  without it nothing happens and the exit code is 4. For the prompts, engines and names of `pinler visibility` the
  question says what the change costs: a day and a month, or what the judge takes for each answer.

The document is kept in the cache folder and asked for again after an hour, or at once when an operation is unknown.

## The toolbox

```sh
pinler tools search people email     # tools by words
pinler tools jobs find keywords      # jobs: what you want done, and the tools that can do it
pinler tools show search.serp        # what one takes, an example, its price
pinler run search.serp --query "crm for salons" --max-price 1
pinler run seo.keywords.find --input values.json --no-wait
```

`pinler run` takes the values of the tool as `--name value` (a value that reads as JSON is sent as such, so `--limit 5` is
a number) or from a JSON file with `--input FILE`. A tool that costs money shows its price first and asks; `--yes`
agrees, and `--max-price N` refuses anything dearer, or priced only in credits (for a job it is the most the whole
run may cost). A short run answers at once; a long one is followed until its state is no longer `working`.

`pinler toolbox` holds the rest, each verb an operation of the API: `runs` and `show-run ID` (the history), `file ID`
(the result of a run as a file), `price ID`, `budget` and `set-budget`, `recipes`, `recipe ID`, `plan ID`,
`run-recipe ID`, `recipe-runs`, `recipe-run ID`, `own`, `draft-own`, `set-own SERVICE`, `remove-own SERVICE`,
`connections`, `connection SERVICE`, `connect SERVICE`, `check-connection SERVICE`, `disconnect SERVICE`, `people` and
`set-people`. `pinler toolbox` lists them.

```sh
pinler toolbox runs
pinler toolbox set-budget --day-usd 5 --month-usd 50
pinler toolbox connect social --fields '{"server":"https://social.example"}'
pinler toolbox check-connection social
pinler toolbox file RUN --form csv > run.csv
```

`check-connection` asks the service once with the saved connection, with the call its catalog entry names for that,
and says whether it answered. The call is a run like any other: it is in `runs` and counts in the budget at its
catalog price. A service without such a call is not asked, and the answer says so. `file` writes the result of a run
as the server sends it, JSON as it is kept or CSV with `--form csv`, so it can be redirected to a file.
`set-budget` sets a first limit or a lower one. Raising a limit or taking one away is for a person, in the settings of
the toolbox in the app: a key is refused with `person_required`.
A server without a toolbox says so with exit code 5.

Tools and jobs about persons are refused until an owner of the workspace turns people search on and names its purpose:

```sh
pinler tools people                                   # on or off, its purpose, who changed it and when
pinler tools people on --purpose "Find the work addresses of buyers who asked us for a demo."
pinler tools people off
```

## The chat

```sh
pinler chat setup                                   # whether a model is connected, and where the text goes
pinler chat new --title "Keyword ideas"             # begins a conversation and writes its id
pinler chat ask CHAT --text "Find keywords for example.com"
pinler chat decide CHAT STEP --run true             # yes to a step that waits; --run false skips it
pinler chat show CHAT                               # the questions, the answers and their steps
```

The chat answers with the model the workspace connected, and the model works with the tools your key may use, in your
own rights. `ask` waits for the whole answer. A step that may cost money, or cannot be undone, is not run: the answer
ends with the state `waiting`, the step names its price where the toolbox has one, and `decide` runs or skips it, after
which the answer goes on. `ask CHAT --retry true` writes the last answer again, `stop CHAT` stops one being written,
`list` and `delete CHAT` keep the history tidy. `pinler chat` lists the verbs.

## Agents

```sh
pinler mcp install claude-code    # or codex, cursor; --project for the settings of this folder
pinler mcp install json           # the JSON to paste into any other agent
pinler skill install claude-code  # the skill of Pinler, where the agent finds it
```

`pinler mcp install` adds one MCP server to the settings of the agent: the command `pinler mcp`. No key is written there;
the agent starts `pinler mcp`, which uses your sign-in. It shows the file it changes and asks first, changes only the
entry of Pinler, and leaves the rest of the file as it was. A second run changes nothing.

`pinler mcp` speaks MCP on its standard input and output and passes each message to the MCP server of your Pinler
server: `https://mcp.pinler.com/mcp` for the hosted one, port 4312 for a local one on port 4310, otherwise `/mcp` on the
same address. `PINLER_MCP_URL` names another one. A refusal comes back to the agent as an error it can read.

| Agent | `mcp install` writes | `skill install` writes |
|---|---|---|
| `claude-code` | `~/.claude.json`, or `.mcp.json` | `~/.claude/skills/pinler/SKILL.md`, or `.claude/skills/...` |
| `codex` | `~/.codex/config.toml`, or `.codex/config.toml` | `~/.agents/skills/pinler/SKILL.md`, or `.agents/skills/...` |
| `cursor` | `~/.cursor/mcp.json`, or `.cursor/mcp.json` | `~/.cursor/skills/pinler/SKILL.md`, or `.cursor/skills/...` |
| `json` | the snippet, or the file named with `--file` | |

## Output

| Flag | What is written |
|---|---|
| none, on a screen | words and tables |
| none, elsewhere | one JSON document, the answer of the server |
| `--json` | one JSON document |
| `--jsonl` | one JSON document per line, for long lists; with `--all` each page is written when it comes |
| `--quiet` | the ids, one per line |
| `--table` | words and tables, also where no screen is |

The result goes to the standard output, everything else to the standard error. Colours are only used on a screen and
never with `NO_COLOR`. When the output is for a program, a failure is a JSON document on the standard error:

```json
{ "error": { "kind": "not_signed_in", "exitCode": 3, "message": "You are not signed in.", "next": ["Run `pinler login`, ..."] } }
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | done |
| 2 | wrong use: a flag, a value, or input the server refused |
| 3 | not signed in, or the key is not accepted |
| 4 | refused: by the server, or by you when asked |
| 5 | not found |
| 6 | a limit or a budget is used up; `retryAfterSeconds` says when to try again where the server says it |
| 7 | the server or the way to it failed |
| 8 | the work itself started and failed |

## Settings

| Variable | What it does |
|---|---|
| `PINLER_API_KEY` | the key, instead of a sign-in (`PINLER_WORKSPACE_KEY` is read too) |
| `PINLER_SERVER` | the server, instead of `https://api.pinler.com` |
| `PINLER_WORKSPACE` | the sign-in to use; with a key from the environment, the workspace to name |
| `PINLER_PROJECT` | the project, instead of the chosen one |
| `PINLER_MCP_URL` | the MCP server for `pinler mcp` |
| `PINLER_CONFIG_DIR`, `PINLER_CACHE_DIR` | other folders for the settings and the cache |
| `PINLER_KEYCHAIN=off` | keeps keys in the file, not the keychain |
| `PINLER_ALLOW_HTTP=true` | allows a key over a plain line |
| `NO_COLOR` | no colours |

The settings are in `%APPDATA%\pinler` on Windows, `~/Library/Application Support/pinler` on macOS and
`$XDG_CONFIG_HOME/pinler` (or `~/.config/pinler`) elsewhere.

## Completion

```sh
pinler completion bash > ~/.local/share/bash-completion/completions/pinler
pinler completion zsh > "${fpath[1]}/_pinler"
pinler completion fish > ~/.config/fish/completions/pinler.fish
pinler completion powershell >> $PROFILE
```
