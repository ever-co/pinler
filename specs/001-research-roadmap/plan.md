# Implementation plan

**Feature** [Search and answer visibility research](spec.md) · **Baseline** platform revision 2be1f8d.

## Implementation sequence

1. Preserve the existing standalone audit, import, dashboard, planning, REST and MCP baseline. Keep immutable observations and the same tenant authorization entry points. Record pending account verification independently.
2. Add the observed model to the manual answer adapter. Compare persisted observations on the server using a project-authorized read and deterministic capture identity. Paginate and bound evidence. Add the read operation to MCP and OpenAPI and exercise the actual wire protocol.
3. Give the workspace one cohort view using TanStack Query. Show dates, actual denominators, comparable differences and links to existing runs. Exercise populated, missing, empty and denied results and test desktop and mobile navigation.
4. Extend the site audit adapter with optional sitemap discovery. Use the existing guarded fetch and robots policy. Bound XML size, index traversal, URLs and inspected pages. Use the shared manifest for UI and API inputs. Test default behavior, successful discovery and partial coverage.
5. Verify the two paths together through normal user and programmatic entry points. Carry separate acceptance items for additional supplier adapters, licensed runs, property integrations, campaigns, portfolio and local reporting, extension points and distribution. Extend the plan with feature-specific designs as each starts.

## Data and interfaces

Derive cohorts from stored observations and their project context. Capture time and run time have different meanings and remain identifiable. The cohort query accepts four UTC dates and supports paginated groups. It returns evidence IDs and completeness independently for mentions and citations. Read access to the parent project controls every result.

Sitemap discovery uses explicit optional inputs on the existing audit operation. Historical runs and snapshot audits remain readable. Return inspected and discovered counts, rejected inputs and evidence of limits. Each new provider has its own ID, credential shape, cost semantics and recorded-response tests. Record paid acceptance separately from offline contracts.

## Verification and release

Run frozen install, build, type checks and targeted unit, integration, MCP and browser tests. Verify each merged revision against its specification and record exact remaining gaps. Follow the standard branch and release process. Keep paid credentials in ignored operator configuration or encrypted tenant settings. Native checks must work independently of suppliers. A source release also requires the maintainer's publication decision.
