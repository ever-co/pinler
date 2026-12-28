---
title: Use the command line
description: Install pinler, sign in with an integration key and run audits, research and any API operation from a terminal.
---

`pinler` uses Pinler from a terminal, a script or an agent. It is a client of the public API: it works with the hosted
server at `https://api.pinler.com` and with a server you run yourself. It runs on Windows, Linux and macOS.

`ever-pinler` is the same program under its full name, and `ever pinler` starts it. The install gives you both names.

## Install

On Linux and macOS:

```sh
sh install.sh
```

On Windows, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

The script picks the build for your system, checks it against the release's `SHA256SUMS` file and installs nothing
when the checksum does not match. It installs into `~/.local/bin` on Linux and macOS and into
`%LOCALAPPDATA%\Programs\pinler` on Windows. Three variables change what it does:

| Variable | What it does |
| --- | --- |
| `PINLER_INSTALL_DIR` | installs into another folder |
| `PINLER_INSTALL_FROM` | takes the archives and `SHA256SUMS` from another address or a folder |
| `PINLER_INSTALL_TARGET` | takes another build, when the one chosen for this computer does not fit |

Each archive holds the licence notices of every library in the program. To build it yourself from the source, run
`cargo install --path crates/pinler` in a checkout of Pinler.

Check the install with `pinler --version`.

## Sign in

Create an integration key in the workspace under **Integration keys**, as described in
[Workspace sign-in](./workspace-sign-in.md#use-a-client-with-your-account). Then:

```sh
pinler login      # asks for the key and does not show it
pinler whoami     # the server, the workspace and the access of the key
```

Where no person can type, give the key in a variable or on the standard input:

```sh
PINLER_API_KEY=... pinler whoami
pinler login < key.txt
```

`pinler` never takes a key as a value on the command line, because the shell history would keep it. `pinler login`
checks the key with the server first. Then it keeps the key in the credential store of Windows or in the macOS
keychain. On Linux, or with `PINLER_KEYCHAIN=off`, it keeps the key in a file `keys.json` that only you can read,
beside the settings. The settings file never holds a key.

A key is sent only to the server it was made for, and only over an encrypted connection or within this computer. In a
network you trust, `PINLER_ALLOW_HTTP=true` allows a plain connection.

### Several workspaces

A key belongs to one workspace. To work with several, sign in once per key and give each sign-in a name:

```sh
pinler login --name agency
pinler login --name shop --server http://localhost:4310
pinler use                        # lists the sign-ins
pinler use shop                   # changes to one
pinler --workspace agency whoami  # one command with another sign-in
pinler logout                     # forgets the sign-in in use
pinler logout --all               # forgets every sign-in
```

Without `--name`, a sign-in is named after its workspace, or after the server.

## Everyday work

```sh
pinler audit https://example.com          # audits a page and its site, and follows the run until it ends
pinler audit https://example.org --quick  # the free checks of one page
pinler rank "crm for salons" "salon software"
pinler keywords "salon crm"               # ideas with volume and difficulty
pinler keywords crm --difficulty --market us
pinler projects add https://example.com
pinler runs list
```

### `pinler audit`

When the page belongs to one of your projects and your key may start research, the server audits the site in a run.
Any other page, and every page with `--quick`, gets the free checks of that page: its outline, its canonical address
and its broken links. They need no key.

| Flag | What it does |
| --- | --- |
| `--pages N` | reads at most N pages, from 1 to 50 |
| `--sitemaps` | finds the pages in the sitemaps instead of following links |
| `--quick` | only the free checks of this page |
| `--project P` | the project, by its name, site or id. Without it: the project whose site holds the page |
| `--provider ID` | the provider to ask |

The JSON output is the same in both cases: `mode` (`run` or `quick`), `url`, `project`, `run`, and `findings`. Each
finding has `severity` (`error`, `warning`, `info` or `ok`), `title`, `detail`, `url` and `check`.

### `pinler rank` and `pinler keywords`

Both start one run per keyword, with a provider that is set up in the workspace, a free one first. `--provider` names
another one, and `--project` the project. A provider that costs money shows the price first and asks. `--yes` agrees.

`pinler keywords --difficulty` only says how hard the keywords are, from the free check. It needs no project and no
key. `--market` names the market, such as `us`.

### Following research

Research is followed until it ends, for at most 30 minutes, or for the seconds given with `--wait`. `--no-wait` starts
the run, writes its id and ends; `pinler runs follow ID` waits for it later. A run that fails ends with exit code 8,
and a used-up monthly limit with exit code 6.

### Groups of commands

`projects`, `runs`, `mentions`, `submit`, `press`, `content` and `report` list their verbs when called alone. Each verb is one
operation of the API and takes its values as flags; `pinler submit prepare --help` shows them. A verb whose operation
your server does not offer ends with exit code 5.

| Command | Verbs |
| --- | --- |
| `pinler projects` | `list`, `show`, `add`, `use`, `ownership`, `check-ownership` |
| `pinler runs` | `list`, `show`, `follow`, `compare` |
| `pinler mentions` | `questions`, `suggest-questions`, `track`, `pages`, `check-page`, `prospects`, `prospect`, `find`, `check`, `contacts`, `find-contacts` |
| `pinler submit` | `list`, `summary`, `readiness`, `search`, `recommend`, `candidates`, `found`, `authority`, `local`, `local-business`, `local-add`, `local-check`, `local-remove`, `prepare`, `show`, `approve`, `send`, `check`, `done`, `skip`, `withdraw`, `report`, `profile`, `campaign`, `plan`, `target`, `approve-targets`, `copy-campaign`, `overview` |
| `pinler press` | `list`, `start`, `show`, `change`, `approve`, `export`, `archive`, `restore`, `distribution`, `pickup-add`, `pickups-check`, `pickup-remove`, `journalists` |
| `pinler content` | `settings`, `save-settings`, `queue`, `headlines`, `headline`, `add`, `suggest`, `change`, `schedule`, `decline`, `brief`, `price`, `write`, `writing`, `articles`, `show`, `draft`, `edit`, `versions`, `version`, `restore`, `set-tool`, `remove-tool`, `price-tool`, `write-tool`, `approve`, `publish`, `unpublish`, `published`, `read`, `site`, `save-site`, `webhooks`, `add-webhook`, `change-webhook`, `remove-webhook`, `deliveries`, `resend`, `export`, `writers` |
| `pinler report` | `dashboard`, `list`, `show`, `actions`, `audits`, `estimates`, `usage`, `submissions` |

`pinler projects add https://example.com` takes the site, and `--name`, `--market` and `--language`.
`pinler projects use example.com` chooses the project that later commands use. Sending, publishing and withdrawing ask
first.

## Any operation: `pinler api`

Every operation of the API can be called by its name. The help of each operation is made from the API document of the
server you talk to.

```sh
pinler api list                   # every operation
pinler api list keyword           # the operations with this word
pinler api start-run --help       # the values, their kinds, the allowed values and an example
pinler api list-projects --all    # every page of a list
pinler api GET /v1/projects       # by method and path, as the document writes it
```

- A name may be written as the document writes it (`listRuns`), with dashes (`list-runs`) or with underscores. The
  name of its agent tool works too.
- Values are flags: `--max-pages 5`, or `--input.url https://example.com` for a value inside another one. A list
  takes the flag once per entry, or a JSON list. `--field name=value` gives a value whose name is also a flag of
  `pinler`.
- `--document run.json` reads all values from a JSON file, or from the standard input with `-`. Flags win over it.
- `--from-file name=notes.md` takes the text of one value from a file.
- An operation inside a project takes `--project` with its name, site or id. Without it, `pinler` uses the project
  chosen with `pinler projects use`, or the only one there is.
- `--dry-run` shows the request and sends nothing. A request that the server may receive twice gets an
  `Idempotency-Key`.
- An operation that may cost money or cannot be undone asks first. Where no person can answer, `--yes` agrees.
  Without it nothing happens, and the exit code is 4.

`pinler` reads the document from the server's `/openapi.yaml` or `/openapi.json` and keeps it in its cache folder for
an hour. It asks again at once when an operation is unknown.

## Agents

```sh
pinler mcp install <agent>        # adds Pinler to the MCP servers of an agent
pinler mcp install json           # writes the JSON to paste into any other agent
pinler skill install <agent>      # writes the Pinler skill where the agent finds it
```

`pinler mcp install --help` lists the agents whose settings it knows. `--project` writes the settings of the current
folder instead of your own. With `json`, `--file` names a settings file to change.

`pinler mcp install` adds one MCP server to the settings of the agent: the command `pinler mcp`. No key is written
there; the agent starts `pinler mcp`, which uses your sign-in. It shows the file it changes and asks first, changes
only the entry of Pinler and leaves the rest of the file as it was. A second run changes nothing.

`pinler mcp` speaks MCP on its standard input and output and passes each message to the MCP server of your Pinler
server: `https://mcp.pinler.com/mcp` for the hosted one, port 4312 for a local server on port 4310, and `/mcp` on the
same address for any other. `PINLER_MCP_URL` names another one. A refusal comes back to the agent as an error it can
read. See [Use the API and MCP](./api-and-mcp.md) for what the tools do.

## The toolbox

`pinler tools search`, `pinler tools jobs`, `pinler tools show` and `pinler run` use the toolbox of the server. A
server without a toolbox says so, and the exit code is 5.

Tools and jobs about persons are refused until an owner of the workspace turns people search on and names its purpose
in a sentence: `pinler tools people on --purpose "..."`. `pinler tools people` shows whether it is on, and who changed
it when; `pinler tools people off` turns it off.

`pinler toolbox` holds the rest of the toolbox, each command an operation of the API: the history of runs, the budget,
recipes and their runs, a workspace's own tools, connections to services, and people search. `pinler toolbox` lists
them, and `pinler toolbox VERB --help` shows what one takes. `pinler toolbox check-connection SERVICE` asks the service
once with the saved connection and says whether it answered; the call is kept with the other runs and counts in the
budget at the price the catalog gives it. `pinler toolbox file RUN --form csv > run.csv` keeps the result of a run as a
file, CSV or, without `--form`, JSON as it is kept.

## Output

| Flag | What is written |
| --- | --- |
| none, on a screen | words and tables |
| none, elsewhere | one JSON document: the answer of the server |
| `--json` | one JSON document |
| `--jsonl` | one JSON document per line, for long lists. With `--all`, each page is written when it arrives |
| `--quiet` | the ids, one per line |
| `--table` | words and tables, also where there is no screen |

The result goes to the standard output, everything else to the standard error. Colours are used only on a screen, and
never when `NO_COLOR` is set. When the output is for a program, a failure is a JSON document on the standard error:

```json
{ "error": { "kind": "not_signed_in", "exitCode": 3, "message": "You are not signed in.", "next": ["Run `pinler login`, or set PINLER_API_KEY where no person can type."] } }
```

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | done |
| 2 | wrong use: a flag, a value, or input the server refused |
| 3 | not signed in, or the key is not accepted |
| 4 | refused, by the server or by you when asked |
| 5 | not found |
| 6 | a limit or a budget is used up. Where the server says when to try again, `retryAfterSeconds` holds it |
| 7 | the server, or the way to it, failed |
| 8 | the work started and failed |

## Settings

| Variable | What it does |
| --- | --- |
| `PINLER_API_KEY` | the key, instead of a sign-in. `PINLER_WORKSPACE_KEY` is read too |
| `PINLER_SERVER` | the server, instead of `https://api.pinler.com` |
| `PINLER_WORKSPACE` | the sign-in to use. With a key from the environment, the workspace to name |
| `PINLER_PROJECT` | the project, instead of the chosen one |
| `PINLER_MCP_URL` | the MCP server for `pinler mcp` |
| `PINLER_CONFIG_DIR`, `PINLER_CACHE_DIR` | other folders for the settings and the cache |
| `PINLER_KEYCHAIN=off` | keeps keys in the file, not in the system's store |
| `PINLER_ALLOW_HTTP=true` | allows a key over a plain connection |
| `NO_COLOR` | no colours |

The settings are in `%APPDATA%\pinler` on Windows, in `~/Library/Application Support/pinler` on macOS and in
`$XDG_CONFIG_HOME/pinler`, or `~/.config/pinler`, elsewhere.

## Completion

```sh
pinler completion bash > ~/.local/share/bash-completion/completions/pinler
pinler completion zsh > "${fpath[1]}/_pinler"
pinler completion fish > ~/.config/fish/completions/pinler.fish
pinler completion powershell >> $PROFILE
```
