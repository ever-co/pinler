# Implementation plan

Add a typed V1 data contract to the research SDK. Validate built-in and operator JSON definitions against the provider registry at startup. Bind a small allowlist of project fields into declared operation inputs and use project-bound stable check IDs for replay and reconciliation.

Use NestJS and Drizzle to read an authorized project, expose its catalog and preview, and apply all new checks in one transaction. Keep existing saved rows when a definition changes. The existing watchlist table stores runnable measurements. Provider keys stay within the existing connection system.

Mount the pack picker on Watchlist using React and TanStack Query. Use the existing buttons, form controls, list spacing and typography. Show the operation settings and configuration state only after a pack is selected. Document the read and write APIs, the MCP tools and the JSON file format.

Validate with provider contract cases, a tenant-isolated database-backed REST and MCP run, two concurrent applies and a browser flow.