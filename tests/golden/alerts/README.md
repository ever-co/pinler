# What the old alerts area answers

Written by `generate.mjs` from the branch `old`; never by hand. `node tests/golden/generate.mjs alerts` writes the files,
`--check` fails when one differs. Each file names the old files it comes from in `from` and says how to read it in `notes`.

A file of cases has `name`, `input` (what the old code got), and `output`, or `error` with the sentence of the old
error. Ids, keys and times that change from run to run are numbered marks such as `<id:3>`; equal values keep equal marks.
Nothing reached another machine while they were written: every outside call of the old code went to a stand-in. The
parts that need a database ran on the shared test PostgreSQL 18.7, in a database of their own made from
template0 with locale 'C' and dropped after; the generator refuses a server of another major version.
Where an old read gives rows in no defined order, the file sorts them and its notes say so.

| File | Cases |
|---|---:|
| `email-messages.json` | 69 |
| `email-event-check.json` | 35 |
| `slack-messages.json` | 69 |
| `slack-event-check.json` | 35 |
| `telegram-messages.json` | 69 |
| `telegram-event-check.json` | 35 |
| `email-start.json` | 41 |
| `email-failures.json` | 17 |
| `slack-start.json` | 22 |
| `slack-failures.json` | 42 |
| `telegram-start.json` | 33 |
| `telegram-failures.json` | 37 |
| `local-file-deliveries.json` | 31 |
| `local-file-on-disk.json` | 1 |
| `loader.json` | 89 |
| `web-texts.json` | 21 |
| `rank-position.json` | 59 |
| `rank-pairs.json` | 56 |
| `delivery.json` | 16 |
| `routes.json` | 116 |
| `routes-access.json` | 65 |
| `old-test-checks.json` | 44 |
