# What the old public tools answer (spec 028)

Written by `generate.mjs` from the old code (branch `old`, checkout passed via `--old`); never by hand.
`node tests/golden/generate.mjs public-tools` writes the files, `--check` fails when one differs.

## The text tools

| File | What it holds | Cases |
|---|---|---|
| `text-old-tests.json` | every call the old `apps/api/test/public-tools-text.test.mjs` made, by test name and step: the function, what it got, what it answered | 164 calls of 31 tests |
| `robots-report.json` | `robotsReport({ text, paths, crawlers })`, the function behind the route | 194 with the next four files |
| `robots-verdict.json` | `isAllowed(parseRobots(text), crawler, path)` | |
| `robots-generate.json` | `generateRobots(config)` and `parseRobots` of what it wrote | |
| `robots-templates.json` | the default crawlers, the five templates, and that the templates are frozen | |
| `robots-large.json` | `parseRobots` of texts around the limit of 500 KiB, given as pieces (below) | |
| `schema-*.json` | `structuredData(kind, fields)`, as the route calls it: kinds, article, dates, FAQ, Q&A | 197 |
| `readability-syllables.json` | `countSyllables(word)` | 231 with the next two files |
| `readability-texts.json` | `analyzeReadability(text)` on made-up texts | |
| `readability-edges.json` | texts chosen because the old figures land at the edge of a band, a tip or a rounding | |
| `text-member-order.json` | the JSON text of seven answers, so the order of members is pinned byte for byte | 7 |
| `text-sentences.json` | every literal of the three old files that holds a letter and a space, with the first case whose answer holds it | 85 |

Edges the search found no made text for: a negative ease halfway between two tenths.

## The writing tools

`writing.json` holds 42 cases: a tool, its input and the answer of a made-up model on this computer; then the
request the old service sent to that model and what it read in the answer. The files are `apps/api/src/public-tools.service.ts` and `apps/api/src/public-tools-model.ts`.

## How to read a case

- A case is `{ name, input, output }` or `{ name, input, error }`; `input` is the list of arguments. The checks of the crate
  `golden-cases` read these files: extra members such as `name` are ignored.
- Inputs are the values after a body was parsed: a number in a body is already a number here. The written form of
  numbers in a body is proven by the recorded answers of the routes.
- A text longer than 1,000 UTF-16 units is written as `{ length, sha256, starts, ends }` (the digest of its UTF-8
  bytes); a list or object whose JSON text is still longer than 20,000 is written as `{ jsonLength, sha256 }` of the
  old JSON text. The Rust test makes the same input and compares what it can.
- `robots-large.json` gives its text as pieces: a piece is a text, `[text, times]`, or
  `{ "count": n, "before": text, "between": text }`; the text is the pieces one after the other.
- The checks of `golden-cases` do not look at the order of members; `text-member-order.json` does, as JSON text.
- Crawler names are invented, except the tokens the old code names itself: its 14 default crawlers, the three that fall
  back to the `Googlebot` group and `Applebot-Extended`, and those the old tests used.
- The old code cuts texts in UTF-16 units and can leave half of an emoji at the end of a sentence. A file in UTF-8 cannot
  hold that half, so it holds the six signs of its escape: a backslash, the letter u and four hexadecimal digits from
  d800 to dfff. The Rust code that cuts the same text writes these six signs where it would leave half a character.

## The page checks

| File | What it holds | Cases |
|---|---|---|
| `pages-old-tests.json` | every call the old `packages/providers/test/public-checks.test.mjs` made, by test name and step; `web` lists what the test's own made-up web was asked and answered, sorted | 35 calls of 14 tests |
| `page-web.json` | the made-up web: 1390 addresses with their answers, and the names that fail or have other addresses | |
| `pages-outline.json` | `pageOutline(publicTarget(typed), web)`, with the robots rules of the crawler, redirects, sizes and failures | 82 |
| `pages-sitemaps.json` | `sitemapUrls(publicTarget(typed), web)` | 31 |
| `pages-canonical.json` | `canonicalCheck(publicTarget(typed), web)` | 41 |
| `pages-robots-file.json` | `readRobotsTxt(publicTarget(typed), web)` | 17 |
| `pages-robots-site.json` | what the robots tool answers for a site: `{ source, ...robotsReport({ text, paths, crawlers }) }` | 6 |
| `pages-broken-links.json` | `brokenLinks(publicTarget(typed), { scope, maxPages }, web)` | 17 |
| `pages-targets.json` | `publicTarget(typed).href`: what a person types becomes an address | 33 |
| `pages-failures.json` | `describeFailure(error)`: the sentence a person reads for each kind of failure | 44 |
| `pages-addresses.json` | the addresses the old reader refuses (`pinnedAgent`), typed or given by a name | 34 |
| `pages-scope.json` | `checkScope(address, domain)`: what a crawl of one site may read | 13 |
| `pages-sentences.json` | every literal of `packages/providers/src/public-checks.ts` with a letter and a space, with the first case that holds it | 90 |

Every finding code of the old file (no-h1, several-h1, empty-heading, skipped-level, outline-ok, missing, conflicting, repeated, invalid, in-body, relative, cross-domain, insecure, self, target-unreachable, target-status, target-redirects, target-noindex, loop, chain, noindex-conflict) and every outcome of a link (ok, redirected, broken, blocked, error, not checked) is
reached; the generator stops when one is not.

### The made-up web

- `routes` maps a full address to `{ status, headers, body }` or to `{ failure }`; any other address answers
  `otherwise` (404). `headers` is an object, or a list of pairs when a name comes twice. `body` is a text, pieces as in
  `robots-large.json` (`{ "pieces": [...] }`), or bytes (`{ "base64": ... }`).
- A request goes the way of the old reader: the address must be in the scope of the site the check reads
  (`checkScope`), then its name is looked up, then the address answers. `names` gives a name its addresses (a private
  one is refused) or a failure: `not found` (ENOTFOUND), `name server failure` (EAI_FAIL), or `no answer`, which ends after 10 seconds with the
  EAI_AGAIN of the old lookup gate. Every other name has one public address.
- `failure` is a connection that fails after the name was found: `connection refused` (ECONNREFUSED), `connection reset` (ECONNRESET), `connect timeout` (UND_ERR_CONNECT_TIMEOUT), `headers timeout` (UND_ERR_HEADERS_TIMEOUT), `certificate expired` (CERT_HAS_EXPIRED), `certificate for another name` (ERR_TLS_CERT_ALTNAME_INVALID), `certificate not verified` (UNABLE_TO_VERIFY_LEAF_SIGNATURE), `self-signed certificate` (DEPTH_ZERO_SELF_SIGNED_CERT), `self-signed certificate in the chain` (SELF_SIGNED_CERT_IN_CHAIN), `socket closed` (UND_ERR_SOCKET). The old reader gets these as a
  `TypeError` whose cause carries the code.
- `delayMs` is how long the answer takes. The clock of a check stands still between requests and moves only by these
  delays and by a name server that does not answer. An answer that takes 12 seconds or more fails
  as a timeout after 12 seconds. A check ends after 40 seconds (page and sitemap) or 75 seconds
  (site) of that clock.
- A body is read in pieces of 16384 bytes, and the transfer limit of a check counts them. A page or robots file
  over 2,000,000 bytes fails, a sitemap over 10,000,000 bytes fails; both count bytes, not signs. A request for the
  status only gets no body.
- Each case has `asked`: the requests the check sent, sorted, as `GET <address> | accept: <header>`, with
  `| status only` and `| at most <n> bytes` when the check asked so. The order of requests that run at once is not
  part of the answer.
- Links are checked eight at a time. Which links go unchecked when the 50 requests to one other site or the requests of
  the check run out depends on that order. In the old order each of the eight takes the next link of the page and the
  answers come back in the order they were asked. A Rust test that runs them in another order compares the counts, the
  notes and the reasons.
- The old test of the lookup gate and two old cases about private addresses use the real reader of the old code. None
  of them sends anything: the addresses are refused before a connection, and the name server of the gate is a function
  of the test.
