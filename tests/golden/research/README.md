# What the old research core answers

Written by `generate.mjs` from the branch `old`; never by hand. Each file names the old files it comes from in `from`.

Made with `node tests/golden/generate.mjs research` (`--check` for the second run) beside a built checkout of `old`, on
PostgreSQL 18.7 at `PINLER_TEST_DATABASE_URL`. Each run creates its own database with locale C (byte order of text),
encoding UTF8 and the time zone UTC for every session, and drops it at the end; a server of another major version
is refused. The old SQL orders text by the locale, and the cited pages window counts its days back from `now()` in the
time zone of the session, so across a clock change a day is not always 24 hours. A read with a `zone` in its input ran in
a session of that zone.

A file of cases has `name`, `input` (the values the old function got), and `output`, or `error` with the `status` of the
refusal; a case with neither got `undefined` back. Components of the web app are rendered to markup with their props. In `series-written.json` and `stable-json-written.json` the input is the request body as text, as the old route got
it; the old function got what `JSON.parse` made of it, so `3.0`, `1e3` and `-0` stand in the file as a supplier writes them.
A scenario file (`old-*`, `rule-*`, `seeded-*`) is a list of `steps` in order: `projects`, `runs` and `actions` to
store as the old tables kept them, `remove` to delete runs, `moment` to move the clock, and reads with the `input` they
got and the `output` or refusal of the old code. The clock stands at 2026-06-15T12:00:00Z unless a step moves it; no
made-up date lies between that moment and today, because the old SQL takes `current_timestamp` as the end of a window.
A run with `observationsText` was stored with that text as written, so a number such as `3.0` keeps its form. A scenario
with `coverage` holds the counts its generator checked before writing it. A read of `cited-sites` lists the hosts sorted by
their UTF-8 bytes: the old function gives them in no set order, so their order is not part of the old answer.

The `web-*` files come from the old web app. `web-chat.json` holds requests to the chat route of a project, with what a
stand-in API and model answered (`api`, `model`), the reply, and the calls the route made in order. A reply that holds half
of an emoji pair (the old find cuts at 100 and 180 UTF-16 code units) is kept as `bodyText`, the text the route sent.

| File | Cases or steps |
|---|---:|
| `series.json` | 29 |
| `stable-json.json` | 13 |
| `series-written.json` | 27 |
| `stable-json-written.json` | 17 |
| `page-parameters.json` | 63 |
| `date-window.json` | 39 |
| `share-delta.json` | 14 |
| `compared-group.json` | 8 |
| `project-site.json` | 26 |
| `target-site.json` | 33 |
| `reading-site.json` | 66 |
| `authority-reading.json` | 15 |
| `authority-change.json` | 8 |
| `watch-id.json` | 7 |
| `event-series.json` | 4 |
| `action-plan.json` | 4 |
| `schedule-first-due.json` | 6 |
| `web-sentences.json` | 96 |
| `web-findings-csv.json` | 7 |
| `web-chat-model-profiles.json` | 37 |
| `web-chat.json` | 128 |
| `old-answer-measurements.json` | 6 |
| `old-answer-cohorts.json` | 26 |
| `old-rank-dashboard.json` | 4 |
| `old-site-authority.json` | 7 |
| `old-destination-readings.json` | 11 |
| `rule-what-counts-as-an-answer.json` | 4 |
| `rule-answer-selectors.json` | 4 |
| `rule-older-collectors.json` | 3 |
| `rule-first-capture.json` | 6 |
| `rule-mentioned-and-cited.json` | 4 |
| `rule-question-buckets.json` | 5 |
| `rule-ranks.json` | 5 |
| `rule-site-readings.json` | 6 |
| `rule-site-authority.json` | 23 |
| `rule-cited-pages.json` | 41 |
| `rule-compared-groups.json` | 15 |
| `rule-overview.json` | 22 |
| `rule-cited-sites.json` | 3 |
| `rule-capture-times.json` | 3 |
| `rule-hosts.json` | 7 |
| `rule-numbers.json` | 5 |
| `seeded-2000-runs.json` | 50 |
