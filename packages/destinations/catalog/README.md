# Destination catalog

Each JSON file describes one place a product can be listed: a curated list on GitHub, a registry, a directory or a
launch platform. Pinler reads these files to recommend destinations, check whether a product qualifies, and prepare
the exact entry in the destination's own format. Nothing about a destination is written in code.

| Folder | ID prefix | Example |
| --- | --- | --- |
| `curated-lists/` | `github:<owner>/<repo>` | a list that takes entries by pull request |
| `registries/` | `registry:<name>` | a registry with a documented publishing API |
| `directories/` | `directory:<name>` | a directory with a submission form |
| `launch-platforms/` | `platform:<name>` | a launch site |

## What a playbook says

- **method**: how the destination takes entries (`github-pull-request`, `github-issue`, `registry-api`, `web-form`
  or `none` when it indexes by itself).
- **automation**: `automatic` (Pinler may send after the person approves the exact content), `prepared` (Pinler
  prepares the entry and the person sends it), or `closed`. A destination that refuses generated or agent-opened
  submissions is never `automatic`.
- **target** and **entry**: the file to change, how its sections and ordering work, and the line format, written with
  profile fields such as `{{name}}`, `{{summary}}` and `{{repositoryUrl}}`. The entry template leaves out the bullet.
- **eligibility** and **requires**: the floors the destination publishes (stars, age, licence) and other listings it
  needs first.
- **policy**: the destination's stance on generated text, its rules page and a short checklist for the person.
- **review** (optional): the review time the destination publishes, in days, with the page that says it and the day it
  was read. Leave it out when the destination publishes none.
- **search**: optional, the destination's public search address, such as
  `https://directory.example.com/search?q={{name|url}}`. Profile fields go in only with `|url`, which encodes them.
  Pinler reads that page to tell whether the product is listed there already, so use an address whose results are in
  the page itself, not one that needs a browser to run scripts. A result counts when the page shows the product's
  website or GitHub repository. When results link only to the destination's own pages, add **match**, the text a result
  shows for the product, written with repository or website fields only, such as `href="/servers/{{fullName}}"`.
- **verifiedAt** and **staleAfterDays**: when someone last read the destination's rules. A playbook past its date is
  treated as `prepared` until it is checked again, and `null` means nobody has checked it yet.

## Proposing a change

1. Read the destination's current contribution rules.
2. Edit or add the JSON file, raise `revision` by one, and set `verifiedAt` to the day you read the rules.
3. Run `pnpm --filter @ever-pinler/destinations test`. It validates every file and fails on the first problem.
4. Open a pull request that links the rules you read.

Operators can add their own playbooks without changing this folder: list absolute file paths in
`PINLER_DESTINATION_FILES`, separated by commas.

The catalog is licensed under CC BY-SA 4.0 (see [LICENSE](LICENSE)). The code that uses it is Apache-2.0.
