# Larger individual site audits

An analyst running a live site audit can explicitly request between one and fifty attempted pages. Leaving the field empty still selects one. The same input works in the research form, scheduled checks, REST and MCP. An invalid limit is rejected before a new job enters the queue.

Each live run records attempted and inspected pages, the remaining discovered queue and any reason the recorded scope was incomplete. Reaching a time, transfer, evidence or discovery boundary preserves the completed page evidence. An unsuccessful first link fetch retains its existing failed-run semantics. Saved HTML remains a single offline observation. Historical rows with no recorded coverage stay unknown.

Acceptance uses deterministic project-owned test fixtures. It covers both links and sitemap discovery, incomplete and unavailable pages, resource limits, stored recommendations and exact evidence indexes, tenant scoping and an idempotent replay.
