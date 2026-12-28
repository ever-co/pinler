---
title: Share approved agency coverage
description: Combine citation-coverage counts from independently approved projects in a revocable report.
---

Open **Reports → Agency reports and sharing**. The managing project owns the report. Each source project owns its approval, including when it belongs to another workspace.

## Create the report and invite owners

Enter a public report title and select **Create agency report**. The report starts with zero sources. **Create invitation** returns a code you can send to the intended project owners. The code expires after seven days. Replacing or revoking the invitation immediately closes the old code. Existing project approvals remain active.

In each contributing project, its owner enters the code under **This project’s approvals** and selects **Review invitation**. Confirm the report title and managing project domain, enter the label readers may see, then approve sharing the citation counts. Choose a label appropriate for readers. Each approval covers one project and the version 1 answer-citation evidence dataset.

## Issue a restricted link

Back in the managing project, refresh approved sources, select the exact source approvals and choose a lifetime. The interface offers one, seven or thirty days. The API accepts one to 720 hours. A report supports up to 20 active project sources. **Issue shared link** creates an expiring read-only link and replaces any existing link for that report.

Anyone holding the complete link can read its selected sources. It exposes the public report title, approved source labels and eight all-time citation-coverage counts. These distinguish competing citations with verified project absence, project citations, other sources, explicit empty lists, partial lists, missing lists, unattributed evidence and observations that returned no answer. Identical imported captures count once within each project. The report contains aggregate numbers and excludes underlying answers, questions, source URLs, private project names, run IDs and credentials.

**Download approved counts** checks permission again and exports aggregate JSON. The shared link uses a URL fragment and sends its credential in the authorization header for reads. Pinler stores token hashes and sends private, non-cacheable reporting responses.

## Withdraw access

Source owners can withdraw each project approval. The source disappears from subsequent report reads and exports. A later approval receives a new ID and requires a newly issued link before sharing resumes. A project ownership transfer invalidates its previous approval. Transferring the managing project invalidates the previous report’s links. The report owner can revoke the entire shared link independently. Previously downloaded copies remain with their recipients.

## Programmatic access

The OpenAPI contract describes report creation, invitation preview, project approvals, source selection and revocation under `/v1/projects/{id}`. Read a permitted external summary with `GET /v1/shared/agency-reports/{reportId}` and the share token as a bearer credential. Page source rows with `limit` and `offset`. Totals describe all currently approved sources selected for that link. An expired or revoked link returns HTTP 404. The authenticated MCP tools `list_agency_reports` and `get_agency_coverage` read reports managed by an authorized project.
