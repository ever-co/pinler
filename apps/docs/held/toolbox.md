---
title: Use the toolbox
description: Find, price and run the marketing, sales, people and search tools of the catalog, alone or in recipes.
---

The toolbox runs the tools of the Pinler catalog: finding the work email of a person, the software a site runs, the
companies of a market, the sources AI answers cite, and about two hundred more jobs. The catalog describes each
service and each tool in files. The toolbox searches these files, checks your input, tells you the price before a run
and keeps what each run found.

The toolbox has no page in the web app yet. You use it from an agent, from the API, or with
[the command line](./command-line.md#the-toolbox).

## Jobs and tools

A **job** is what you want done, such as `email.find` (find a work email) or `site.technology` (tell which software a
site runs). Several **tools**, each from a different service, can do the same job: they take the same input and give
the same result. A tool is named by its service and its own name, such as `example.email-find`.

Each job and tool belongs to an **area**, such as `people`, `contacts`, `companies`, `search` or `answers`. Each tool
says:

- whether your workspace needs a key of its own at the service, or the tool works without one;
- what it costs: per call, per hit or per row, in US dollars, euros, pounds or credits of the service;
- whether its results are about persons;
- what it does outside: it reads, writes or spends;
- the terms of its service, and how many days its results may be kept when the terms say so.

Search by words, area, highest price or tools that work without a key. Every word you ask must be found. A word in the
title counts most, then a word people use for it, then a word in the description. The best fits come first.

## Price and run a tool

Before a run, ask for its price with your input. The answer gives the most the run can cost, in US dollars and in the
currency or credits of the service, and says whether the run is long work. Nothing is called. See
[Budgets and prices](./toolbox-budgets.md).

A run checks your input against what the tool takes first. A mistake answers with each field and what is wrong with
it, and nothing is called.

A short run answers with its result while you wait. Long work, and a tool that says one call may take longer than
thirty seconds, goes on in the background: the answer is the run, and you read it again until its state is no longer
`working`. A run is never started twice, because the service may already have counted it.

A run ends in one of three states:

| State | What it means |
| --- | --- |
| `found` | The tool found something. The result is one item or a list. |
| `nothing` | The tool found nothing. This is not a failure. |
| `failed` | The service or the input failed. The error has a stable code, such as "key_refused" or "busy", and a sentence to read. |

## Run a job

You can run a job without choosing a tool. Pinler asks the tools of the job that can run for your workspace, the
cheapest for your input first. After a miss, or a failure of the service, it asks the next tool, as long as the
highest price you gave allows it. A mistake in the input ends the run at once, because the next tool would refuse it as
well.

When the answer of a service is lost or cannot be read, nobody knows whether the service did the work and counted it.
The run then ends as `failed`, what the call can have cost counts against the budget, and no other tool is asked. Run it
again when you want it to be paid a second time.

You can also name the tools to ask, in your order. The run names the tool that answered, the tools it left with why
and what each cost, and the fields of your input that the tool did not take.

When no tool of the job can run with your input and price, the run is refused with "No tool of this job can run with
this input and price yet: connect a service that does it." [Connect a service](./toolbox-connections.md) to add its
tools.

## The history of runs

Every run is kept in the history of the workspace, the newest first, with its input, state, result, cost and whose key
it used: `none`, or `own` when it used the workspace's own key. Results about persons are kept for 30 days, other
results for 90 days. Then the run is erased.

The result of a run can be downloaded as a file: JSON as it is kept, or CSV with one line for each row. A result with
too many columns for a CSV file is refused with "The result has too many columns or is too large for a CSV file.
Download it as JSON."

## Recipes

A recipe runs named steps over jobs, such as a list of people with their work addresses, local businesses with their
contacts, or a watch of companies for signs to reach out. A step runs once, or once for each item of a list that an
earlier step found: at most as many as the step allows, and 100 when it does not say. Each call is a run of a tool, kept in the history like any other.

**Plan** a recipe before it runs. The plan shows the tool each step would ask, whether that tool needs a key of the
workspace, the most calls of each step and the highest price of the whole chain. A plan calls nobody. A run of a
recipe with a step that no tool can do is refused with "A step of this recipe has no tool that can run yet: connect a
service that does its job."

A recipe runs in the background, within the highest price of its plan and the budget of the workspace. Start with a
**sample**: a first run over 5 items of each list, to see a few rows before you pay for all of them. The run writes
where it stands before each call, so it goes on after a restart of the server and never makes a call twice. When it
is done it has its rows, what it cost, the runs of tools it made, and notes on steps that found nothing, failed or
were left out. A step marked optional can fail without stopping the recipe. A lost answer always ends
the recipe, because its call may have been paid.

## Services of your own

An owner of the workspace can describe a service the catalog does not have, in the same files as the catalog: one file
for the service, one for each tool and an example for each. Pinler can draft these files from the OpenAPI document of
the service, one tool for each operation, and says what it did not take. Nothing is kept until you write the files.

Every member of the workspace finds, prices and runs these tools like those of the catalog. Nobody outside the
workspace sees them. A tool of your own calls over HTTP or a tool server, never code of its own. A workspace describes
at most 50 services.

## From an agent

Every step has an agent tool: `find_tools`, `describe_tool`, `price_tool` and `run_tool`; `find_jobs`, `describe_job`
and `run_job`; `list_tool_runs` and `get_tool_run`; `list_recipes`, `describe_recipe`, `plan_recipe`, `run_recipe`,
`list_recipe_runs` and `get_recipe_run`; `list_own_tools`, `draft_own_tools`, `set_own_tools` and `remove_own_tools`.
Running a tool, a job or a recipe needs an integration key with **Research** access; reading needs **Read-only**
access. See the [list of agent tools](./reference/tools.md) and the [API reference](./reference/api.md).

The demo shows the toolbox but does not call outside services. Open your own workspace to run a tool.

## From the command line

`pinler tools search`, `pinler tools jobs` and `pinler tools show` find and explain tools and jobs. `pinler run ID`
runs a tool or a job with your values as flags. A run that costs money shows its price and asks first. `--max-price`
refuses anything dearer, or a price known only in credits.

```sh
pinler tools search work email
pinler tools show email.find
pinler run email.find --fullName "Jane Roe" --domain example.com --max-price 0.05
```

`pinler toolbox` holds the rest. Each verb is an operation of the API:

| Verb | What it does |
| --- | --- |
| `price ID` | the most a run of a tool can cost |
| `run-tool ID`, `run-job ID` | runs a tool or a job, with its input as flags |
| `runs`, `show-run ID` | the history of runs, and one run |
| `budget`, `set-budget` | the budget of the workspace and of its keys |
| `recipes`, `recipe ID` | the recipes, and one recipe |
| `plan ID`, `run-recipe ID` | the plan of a recipe, and a run of it |
| `recipe-runs`, `recipe-run ID` | the runs of recipes, and one run |
| `own`, `draft-own`, `set-own SERVICE`, `remove-own SERVICE` | the services of your own |
| `connections`, `connection SERVICE`, `connect SERVICE`, `disconnect SERVICE` | the connections to services |
| `people`, `set-people` | people search and its switch |

`pinler toolbox VERB --help` shows what a verb takes.
