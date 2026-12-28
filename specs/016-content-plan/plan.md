# Implementation plan

The headline queue ships first, with its REST operations, MCP tools, workspace section and guide, because every later step reads from it. Writing, publishing and upkeep follow in that order, each in its own change.

**Data.** `content_settings` holds one revisioned settings row per project. `content_headlines` holds each headline with its slug, brief, origin, evidence and state (`suggested`, `scheduled`, `declined`, `writing`, `written`), unique per project by slug and by text while open. Later steps add articles with versions, blog connections and sync records. Migrations are additive.

**Duplicates.** A headline's text key is its lowercase words without punctuation or four-digit years. Two open headlines cannot share a key or a slug; a declined headline frees both. Suggestions also skip every topic declined before.

**Suggestions.** They read observations of kind `keyword`, `keyword-gap` and `keyword-suggestion` from the project's completed runs. A score of volume against difficulty, raised for gaps, orders them. The first headline wording is a plain rule on the query and its intent; the person, the agent or, once it exists, the writer rewords it.

**Writing.** A writer job runs in the worker on the pace set in the settings, through the workspace model contract from spec 014, and records each step with its sources. The agent route submits a draft through MCP and receives the same checks.

**Publishing.** A publisher contract in the plugin SDK (`publish`, `update`, `read`) with one adapter per blog platform; credentials go through the credential vault, and MCP tools return a workspace link to connect. Webhooks are signed with a per-connection secret and retried with the alert delivery jobs.

**Surfaces.** The workspace gains a Content section. Every REST operation gets its OpenAPI entry and its MCP tool in the same change, and the operator guide gains a page per step.

The order of delivery and the evidence each step needs are in [tasks](tasks.md).
