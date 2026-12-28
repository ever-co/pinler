---
title: Budgets and prices of tools
description: What a tool costs in US dollars, euros, pounds or credits, the highest price before a run, and the budget that holds every run.
---

Every tool of the [toolbox](./toolbox.md) says what it costs, and every run is priced before it starts. A budget sets the
most the workspace, or one of its integration keys, may spend on tools in a day and in a month.

## Prices

A tool counts what it costs per call, per hit (only what was found) or per row of a list, or it is free. Some services
sell a plan or a contract instead. Their tools are paid for anyway, so the toolbox does not count them in a price.

A service sets its price in US dollars, in euros, in pounds or in its own credits:

- A price in credits names the credits, such as "2 credits", and what they cost in US dollars on the cheapest public
  plan of the service, where the catalog knows it.
- A price in euros or pounds keeps its own currency, such as "0.0245 EUR", and is also given in US dollars at the rate
  of the day.

## The rates of the day

To compare and add up prices in one currency, the toolbox turns euros and pounds into US dollars. A task of the server
reads the reference rates of the euro that the European Central Bank publishes each working day, every six hours, and
keeps them for the whole installation.

A rate counts for seven days. A currency without a rate of the last week has no price in US dollars, never a price of
zero: a tool priced in it is left out of a search by highest price, and a run of it cannot be held to a budget.

The operator of a server sets where the rates are read with `PINLER_TOOLBOX_RATES`, an address that answers in the
same form. `off` reads none, and prices in euros and pounds then have no amount in US dollars.

## The highest price of a run

Before a run, the toolbox asks the tool for the most this run can cost with your input: in US dollars, in the
currency of the service, and in what the service counts. A run holds this price against the budget until it ends.
The cost of the run is then what the service counted.

A tool that is paid by the row counts every row the run may give. When neither the tool nor your input says how many that
can be, the price of the run is not known.

For a job you give the most the whole run may cost, in US dollars. A tool whose price is not known is then left out,
and the run stops asking further tools when the next one could pass it. A recipe runs within the highest price of its
plan.

## Budgets

An owner of the workspace sets a budget in US dollars: the most in a day, the most in a month, or both. A budget holds
for the whole workspace, or for one integration key. Leave both amounts out to take a budget away. Days and months
are counted in UTC.

What was spent is what the runs of the period cost, and what the runs that are still going hold: the highest price of
each, until it ends. A run whose outcome is not known keeps what it held.

A run that could pass a budget is refused before it starts, and so is every further call of a run: its next tool after
a miss, and each call of a recipe. The refusal names the budget, such as "This run could pass the budget of the
workspace for today." or "This run could pass the budget of this key for this month."

Where a budget is set, a run whose price is not known is refused with "The price of this run is not known, so it
cannot be held to the budget." Two runs started together are checked one after the other, so together they never pass
a budget.

Every member of the workspace can read the budget, with what the workspace spent today and this month.

Only a person raises a budget or takes it away. An agent, or a program with a key, sets a first limit or a lower one.
Anything more is refused with "Only a person raises a budget or takes a limit away. Ask an owner of the workspace to do
it in the settings of the toolbox."

## From an agent or the command line

`get_tool_budget` and `set_tool_budget` read and set the budget, and `price_tool` prices a run. See the
[list of agent tools](./reference/tools.md).

```sh
pinler toolbox budget
pinler toolbox set-budget --day-usd 5 --month-usd 50
pinler toolbox price example.email-find --input.fullName "Jane Roe" --input.domain example.com
```

`pinler run` shows the price of a run that costs money and asks first. `--max-price N` refuses a run that may cost more
than N US dollars, and a run priced only in credits or in a currency without a rate.
