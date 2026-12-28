# Submit a product to curated lists, registries and directories

Dana maintains an open-source MCP server for PostgreSQL. To get it listed she reads the contribution rules of every curated list that could carry it, edits each file by hand, opens each pull request herself and keeps a spreadsheet of what went where. Weeks later she cannot tell which entries are live. With Submissions, Pinler prepares each entry to the destination's own rules, sends it from her own account after she approves it, follows it until it is accepted and checks that it stays listed. She can do the same from a coding agent through the MCP server. This feature applies constitution principle 6.

## US1 · Describe the product once (P1)

A project gains a product profile: names, descriptions in several lengths, links, categories, licence, pricing model, assets and maker details. Pinler reads the public repository facts a destination may require (age, stars, licence, latest release) and records when it read them. Each change creates a revision, and a prepared entry names the revision it used.

## US2 · Choose destinations (P1)

Search the destination catalog by kind, topic and accepted product type. Each destination has a playbook: method, target file, entry template, ordering rule, eligibility rules, prerequisite destinations, stance on automation and the date its rules were last checked. A recommendation says why the destination fits, whether the product qualifies today and, if not, what is missing and from which date it would qualify.

- The catalog ships as versioned JSON in `packages/destinations`, licensed CC BY-SA 4.0, with a validator. A tenant can add a private destination.
- A playbook's automation is `automatic`, `prepared` or `closed`. For a destination that bans generated submissions, Pinler prepares the structure and writes no prose.
- A destination that merged no outside contribution in 90 days, or whose rules are past their check date, says so. A stale playbook is handled as `prepared` until someone checks it again.

## US3 · Prepare and review an entry (P1)

For one destination, prepare the exact change: the line or file, its position, the pull request title and body, and the destination's checklist. Look for an existing entry and for earlier pull requests for the same project first. Preparing makes no outbound write. The person can edit the draft, then approves it, and the approval records the hash of the content shown.

## US4 · Send a pull request and follow it (P1)

Three routes, least privilege first:

- The person's own agent receives the prepared change through MCP, opens the pull request with the GitHub login already on that machine and records the result. No GitHub token reaches Pinler.
- The person opens it by hand from a prefilled link.
- Pinler sends from a GitHub connection: an OAuth sign-in with public-repository access, or a classic token for self-hosters, sealed in the credential vault.

By default Pinler opens one new curated-list pull request per GitHub account per day and respects a destination's cap on open pull requests. An interrupted send becomes `uncertain`, and Pinler looks for the pull request before it may send again. Pinler polls the outcome, turns a maintainer's request for changes into a "needs you" item, and can update or withdraw its own pull request. Acceptance is read from the destination's content, because some maintainers add an entry themselves and close the pull request.

## US5 · Publish to registries and directories (P2)

Publish to the official MCP registry through its documented API after the person proves the namespace. Use a launch platform's official API or agent route where it publishes one. For any other directory Pinler prepares the copy and the checklist; the person, or the person's own agent in the person's own browser, submits and records the result.

## US6 · Confirm and keep the listing (P2)

A built-in listing check runs as research and reports found, missing or unknown, with its evidence. It can be scheduled like any check, and a listing that disappears raises an alert. The tracker counts prepared, sent, accepted and listed entries separately.

## US7 · Work from an agent (P1)

Every operation above is an MCP tool with the same permissions as the workspace. A send through a stored connection returns a workspace confirmation link unless a workspace owner allowed agents to send, and that switch is off by default. Ever SI can draft an entry and cannot approve one.

## Acceptance

- For ten real curated lists with different rules, the prepared change passes that list's own checks in a fixture. Eligibility agrees with real accepted and rejected examples. The network log of a full preparation shows only reads.
- Claude Code and Codex, as real MCP clients, each open a pull request from a prepared entry against Ever-owned sandbox lists: a README list, a one-file-per-entry list and an issue-form list. A crash between commit and pull request leaves one pull request.
- Get the submitting account holder’s approval for each pull request to a third-party list. A destination counts as supported only after a real submission through it was observed.
- A listing check finds a real listing and reports a removed one in a fixture.
