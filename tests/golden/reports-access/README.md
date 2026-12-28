# Who may call the operations of audits and reports in the old code

Written by `generate.mjs` from the branch `old`; never by hand. The old API ran over PostgreSQL 18.7 (a
database from `template0`, locale `C`, UTF8, time zone UTC) with sign-in and the demo on.

- `operations.json`: what each old handler declares: route, guard, the `Cache-Control` header, the scope an
  integration key needs (`integrationAccess`, null: no key may call it), the action a visitor without an account may
  not take (`accountRequired`), and the status it answers with when not the default.
- `access.json`: each caller asks the 18 operations in order on the project of its own workspace (`targets`), after
  the project is set back to one agency report with a live invitation, an approval of the project itself and a link,
  so the answers differ only by who asks. Then the owner asks each operation with an id that is no id or that nobody
  has, and each body with a member too many. Sessions, workspaces of people and keys stand as `<session:name>`,
  `<workspace:name>` and `<integration-key:scope>`; what the old code makes at random as in `agency-scenario.json`
  of `tests/golden/reports`. `as` names an operator key, null for none; `authorization` and `headers` are sent as
  written.

| File | Cases |
|---|---:|
| `access.json` | 326 |
