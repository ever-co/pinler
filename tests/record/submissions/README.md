# Golden files of submissions (spec 029)

What the old submissions code answers, written by the old code itself from the branch `old`. Nothing in these files is
typed by hand. `node tests/golden/generate.mjs submissions` writes them; `--check` fails when one differs. This README is
copied here from `tests/record/submissions/README.md`, with the helpers and the made-up data.

## Form

One file per old function, in the form `ever-pinler-golden-cases` reads: `{ "from": [...], "cases": [...] }`, each case
`{ "input": [...], "output": ... }` or `{ "input": [...], "error": "..." }`.

- `test` names the old test that asked the question (`<old file>: <test name>`); those cases come first. `note` says what
  a made-up case is about.
- `status` stands next to `error` when the old refusal carries an HTTP status.
- `input` holds the values the old function got. A value the old code got as `undefined` is written `null`: read it as
  "not given". Dates the old code got as `Date` are written as ISO text.
- Lengths are counted the way the old code counts them, in UTF-16 units: a sign of four bytes counts 2. The cases with
  letters of two bytes and signs of four bytes at each limit show it.
- `find-existing-repaired.json` and `insert-entry-repaired.json` hold the old answers that T1220a repairs. The port answers
  otherwise there, and its test says how; every other file is held as it is.

## Orders

- Every order in these files is one the old code defines: by score then name, by goal figure then fit, by citations then
  site, by links then repository, by name. Names and sites are compared with the old code's `localeCompare` (the root
  collation of ICU, accents and case compared after letters), so the Rust side needs a collation that orders the same.
- Rows that a database gives in its own order stand in the order the old query asks for (`order by`); no file holds an
  order that a query leaves open.

## No database

The services run against a stand-in that answers each read with the rows a case gives, by table, and keeps every row
written (`writes`). What the old SQL selects is held by the API recordings in `tests/golden/api`. No database is created,
so there is no server version or collation to name for these files.
