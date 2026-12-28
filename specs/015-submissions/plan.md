# Implementation plan

Start with MCP coverage of the existing workspace operations and a test that keeps every OpenAPI operation matched to a tool or to a stated exemption. Submissions then reuses the patterns already in the service, and nothing about a destination is compiled into code.

**Data.** `product_profiles` holds one revisioned profile per project. `destinations` indexes the packaged catalog and holds tenant-added entries. `submissions` records the project, destination, playbook and profile revisions, the prepared content and its hash, the approval, the receipt and the state, unique per project and destination while open. `submission_events` keeps every state change, maintainer comment and check with redacted details. Migrations are additive.

**Catalog.** `packages/destinations` carries the playbook schema, the validator and the seed, with its own CC BY-SA 4.0 licence file; the code is Apache-2.0. The seed starts from `ever-works/awesome-data`. A read-only health job refreshes what a machine can read: whether the repository is archived, how many outside pull requests merged in 90 days, and whether the rules file changed since the check date.

**Preparation and sending.** A `SubmissionAdapter` contract (version 1) joins the plugin SDK: `prepare` makes no outbound write, `send` makes one outbound action, `check` only reads, and a pure `planOutboundActions` is shown before approval. Preparing and approving follow the estimate and confirm pattern with an idempotency key and a request hash. A `SubmissionWorker` sends from the database queue with leases and attempts, rechecks the approval on every claim, and derives the branch name from the project so a replay finds the existing pull request.

**GitHub.** A `github` connection follows the Google one: hashed state, sealed verifier, `provider_connections` and the credential vault. The agent route and the by-hand route ship first and store no token. Outcomes are polled with conditional requests.

**Verification.** A built-in `listing-check` provider produces ordinary observations, so run history, schedules, comparison and alerts apply. An action can carry a submission and be verified by its listing check.

**Surfaces.** The workspace gains Submissions, Destinations and Product profile sections and a GitHub card in Providers. Every REST operation gets its OpenAPI entry and its MCP tool in the same change. The operator guide gains pages for the profile, curated lists, registries, directories and the tracker.

The order of delivery and the evidence each step needs are in [tasks](tasks.md).
