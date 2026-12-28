# Implementation plan

1. Reuse the project's run records and its historical audit scope and page comparison helpers. Select matching run IDs and dates before loading the observation payloads used for a result page. Keep historical ambiguity explicit.
2. Add an authenticated, paginated project read endpoint and publish its OpenAPI response shape. Register the read-only MCP operation and enable it in the native Ever Works research plugin.
3. Link an audit in the existing React history view to a project-specific campaign. Keep date selection and pagination shareable within the signed-in app. Reuse the evidence detail and pair comparison entry points.
4. Verify against persisted multi-run data and an authenticated browser. Compare REST and MCP totals with the per-page comparison. Record actual measured coverage, including skipped pages, in the acceptance evidence.

No new collection job or provider credentials are needed to read the report.
