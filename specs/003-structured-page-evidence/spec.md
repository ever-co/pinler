# Inspect structured page evidence

An analyst can select an additional page rule in the existing site audit and inspect which Article and FAQ fields the captured HTML actually declares. The same rule runs on saved HTML and on pages accepted by the existing crawler.

- Ordinary audits keep their existing observations. The provider manifest exposes opt-in rules to the form, REST clients and MCP clients.
- An observation identifies the inspected URL, collection method, JSON-LD script ordinal, JSON Pointer and sampled value or explicit field state. A recommendation for a missing or empty field refers to that observation and survives creation of a research brief.
- A malformed block, unsupported context or value, unresolved reference, or inspection limit leaves explicit incomplete coverage. Useful evidence in other blocks survives. A page with no JSON-LD produces no entity recommendation.
- The inspection reads embedded markup. It makes no inference about visibility, search eligibility or whether a user can see the marked-up text.
