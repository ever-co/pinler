---
title: What writing with a model costs
description: What Pinler shows before a model writes an article or a mini-tool, and how each attempt counts in the month.
---

Pinler writes an article, or the mini-tool of an article, with a [writing model](./content-articles.md#let-pinler-write-it) your workspace connected with its own key. The service behind the model charges your account there. Before an attempt starts, the page shows:

- the most the answer can use, and what that costs at most when an owner entered the prices of the model;
- the service the text goes to;
- how many metered runs were used this month, and the limit if there is one.

Reading this asks no model. An agent reads the same with `price_content_article` and `price_article_tool`.

## Metered runs of the month

An attempt counts as one metered run, in the same count as the runs of research. The operator of the server can limit the runs of a month for each workspace with `PINLER_METERED_RUN_LIMITS`. An attempt that would pass the limit does not start: no model is asked, and the headline or the article stays as it was. Months begin in UTC.

- The run is counted when the attempt is queued. A repeated click on the same request starts no second attempt and counts nothing more.
- An attempt that fails stays counted, because the model may have been asked and paid.
- A model on your own computer costs nothing, so it does not count.

## When an answer does not arrive

If the model takes longer than ten minutes, or the connection ends in the middle of its answer, nobody knows whether your account was charged. The attempt fails, and its sentence sends you to the usage page of your account. Pinler never asks a second time by itself.
