# What the old mentions code answers

Written by `generate.mjs` from the branch `old`; never by hand. `node tests/golden/generate.mjs mentions` writes the files,
`--check` fails when one differs. Each file names the old files it comes from in `from`.

A file holds `cases`: `input` is the list of values the old function got, then `output`, or `error` with the sentence of
the refusal. `test` names the old unit test that asked the question (236 cases), `note` says what a made-up case
is about. Dates are written as ISO text; where the old function took a date, the note says which value is the clock.

Some files ask a function through a small adapter, said in its note: `request-checks.json` sends a body through the old
validation pipe of `dto.ts` and keeps `accepted` ("as sent" when the pipe changed nothing) or the `status` and body of
the refusal; `page-id.json` runs the old SQL that makes the id of a cited page on the old embedded database;
`outreach-notices.json` writes down the run each record inserts; `placement-check-hours.json` sets the setting first;
`failure-message.json` makes the error from its kind. Files ending in `-limits` or `-names` hold constants.

In `request-checks.json` the body is JSON text, so a number stands as it was written (`5.0`, `1e3`, `-0`) and is read
by `JSON.parse` as in the old server. Every list in these files is in the order the old function gives it; none comes
from a database. The page ids were made on PostgreSQL 19.0 (PGlite 0.6.1),
encoding UTF8, collation C; the generator refuses another.

## Recorded answers of the old API

Files starting with `api-` hold what the old server answered, one case per request in the order they were sent, on one
world built by the cases marked `setup` (a project, a profile, a captured answer, the research queue worked once). A
replay applies each setup case in its turn, by any means, and compares the others. `input` is the request: `name`, `at`
(the clock of the server and of its database), `method`, `path`, `query`, `as` (the key: `alpha` or `beta`, two
workspaces, or `null` for none) and `body` or `bodyText` (sent as written). `output` is the status and body.
Ids the server made read `<id:N>`, numbered in the order the file first shows them; an id written out is made up.
The pages the server reads are in `api-pages.exchanges.json`, in the form of the stand-in's exchanges; the old
server asks for them by path, so no two share one; a page that is not among them is a read that fails. Lists come in
the order of the old SQL, whose ties end on the address; the questions of a cited page are the first ten of them
sorted by the database (`array_agg(distinct ...)`, so by bytes here). The answers were recorded on PostgreSQL
18.7 in a database made with `template template0 locale 'C' encoding 'UTF8'`; the generator refuses
another version.
Where two requests were sent at once (`two confirms at once`) the case keeps only what does not depend on which won.

| File | Cases |
|---|---:|
| `add-older-reasons.json` | 13 |
| `answer-refusal.json` | 9 |
| `answer-title.json` | 6 |
| `api-buyer-questions.json` | 76 |
| `api-cited-pages.json` | 98 |
| `api-demo.json` | 7 |
| `bare-host.json` | 3 |
| `batch-approval.json` | 20 |
| `blocked-by.json` | 7 |
| `brand-terms.json` | 4 |
| `check-rules.json` | 6 |
| `cited-page-days.json` | 14 |
| `cited-page-owner.json` | 7 |
| `cited-page-view.json` | 6 |
| `closed-message.json` | 3 |
| `competitor-host.json` | 23 |
| `consent-region.json` | 17 |
| `contact-points.json` | 72 |
| `contacts-view.json` | 3 |
| `count-of.json` | 4 |
| `day.json` | 3 |
| `default-pitch-kind.json` | 14 |
| `default-recipient.json` | 8 |
| `domain-hosts.json` | 3 |
| `draft-of.json` | 2 |
| `failure-message.json` | 6 |
| `fields-of.json` | 1 |
| `follow-up-cutoff.json` | 14 |
| `follow-up-due.json` | 17 |
| `follow-up-due-at.json` | 17 |
| `follow-up-refusal.json` | 18 |
| `footer-text.json` | 22 |
| `host-matches.json` | 5 |
| `imported-address.json` | 29 |
| `is-open.json` | 6 |
| `is-role-address.json` | 48 |
| `is-site-address.json` | 10 |
| `kept.json` | 5 |
| `later.json` | 4 |
| `leaves-you-out.json` | 8 |
| `left-out-by-targeting.json` | 11 |
| `link-gap-detail.json` | 7 |
| `links-in-text.json` | 10 |
| `lower-or-null.json` | 4 |
| `merge-contacts.json` | 3 |
| `merge-reasons.json` | 18 |
| `merged-prospect.json` | 3 |
| `newer.json` | 7 |
| `outreach-checks.json` | 17 |
| `outreach-notice-names.json` | 1 |
| `outreach-notices.json` | 6 |
| `page-findings.json` | 27 |
| `page-id.json` | 12 |
| `page-language.json` | 17 |
| `page-language-tag.json` | 15 |
| `page-title.json` | 17 |
| `pitch-checks.json` | 133 |
| `pitch-closing.json` | 1 |
| `pitch-from-reply.json` | 22 |
| `pitch-handoff.json` | 22 |
| `pitch-hash.json` | 19 |
| `pitch-limits.json` | 1 |
| `pitch-prompt.json` | 27 |
| `pitch-prospect-filter.json` | 5 |
| `pitch-refusal.json` | 6 |
| `pitch-schema.json` | 1 |
| `pitch-service-names.json` | 1 |
| `pitch-state-filter.json` | 16 |
| `pitch-text.json` | 3 |
| `pitch-view.json` | 6 |
| `placement-check-hours.json` | 14 |
| `placement-result.json` | 61 |
| `present.json` | 1 |
| `product-terms.json` | 4 |
| `profile-text.json` | 3 |
| `prospect-address.json` | 40 |
| `prospect-host.json` | 7 |
| `prospect-limits.json` | 1 |
| `prospect-reason.json` | 8 |
| `prospect-state.json` | 7 |
| `prospect-view.json` | 2 |
| `question-input.json` | 2 |
| `question-limits.json` | 1 |
| `question-text.json` | 3 |
| `quote-source.json` | 24 |
| `quoted-passages.json` | 18 |
| `ranking-detail.json` | 6 |
| `reading-reasons.json` | 13 |
| `reads-as-list.json` | 29 |
| `reads-as-no-answer.json` | 17 |
| `refused-move.json` | 9 |
| `reply-is-latest.json` | 11 |
| `reply-requests.json` | 69 |
| `reply-subject.json` | 20 |
| `reply-view.json` | 1 |
| `report-line.json` | 2 |
| `request-checks.json` | 619 |
| `sender-view.json` | 3 |
| `settings-view.json` | 2 |
| `shortlist-problem.json` | 28 |
| `site-address.json` | 2 |
| `site-host-of.json` | 4 |
| `site-refusal.json` | 8 |
| `state-after-reply.json` | 60 |
| `suggest-questions.json` | 35 |
| `targeted-reasons.json` | 9 |
| `targeting-skip-reasons.json` | 3 |
| `text.json` | 7 |
| `text-lines.json` | 6 |
| `thread-limits.json` | 1 |
| `thread-next-step.json` | 19 |
| `thread-prospect-filter.json` | 5 |
| `thread-state-filter.json` | 16 |
| `thread-view.json` | 4 |
| `unique.json` | 1 |
| `unique-competitors.json` | 2 |
| `unique-questions.json` | 8 |
| `visible-text.json` | 48 |
| `written-subject.json` | 4 |
| all | 2343 |
