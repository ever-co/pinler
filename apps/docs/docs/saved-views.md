---
title: Save a report view
description: Reopen an answer comparison or audit history with the same project and applied filters.
---

Choose **Answer comparisons** or **Audit history** in your project. Apply your dates, select any audits you want to compare, then expand **Save this view**. Give it a name and choose **Save view**.

An answer view stores both UTC date windows as explicit dates. An audit view can store an open-ended interval, a baseline and current audit, and the current timeline page. Reopening a saved report reads the project's latest stored research using those settings. New observations can change the results.

## Reopen and revise

Choose **Saved views** in project navigation, then **Open report**. Apply different filters in the report and expand its saved-view control. **Update saved view** replaces the stored settings. **Save as new** keeps a second named version. To change only its name, use **Rename** in the library.

If another session revises the same view, reload the latest version before applying your edit. The library belongs to the selected project. Switching projects opens that project's own library.

## Archive and restore

Choose **Archive** to move a view out of the active list. Select **Archived views** to inspect or restore it. Archiving preserves both the settings and underlying research runs.

MCP clients can use **list_saved_views**, **get_saved_view**, **create_saved_view** and **update_saved_view** with a project ID. Pass the current revision when updating a view. A repeated creation with the same request key and inputs returns the existing view.

## Use a saved view from an integration

Send the same workspace credentials you use for research. Create a view with `POST /v1/projects/{projectId}/saved-views`. For example, this body keeps the January and February windows for an answer comparison.

```json
{
  "name": "Winter citations",
  "report": "answer-cohorts",
  "filters": {
    "baselineFrom": "2025-01-01",
    "baselineTo": "2025-01-31",
    "currentFrom": "2025-02-01",
    "currentTo": "2025-02-28"
  }
}
```

List active views with `GET /v1/projects/{projectId}/saved-views`. Add `state=archived` for archived views. Both lists accept `limit` and `offset` and return `hasMore` when another page is available. Read one view at `/v1/projects/{projectId}/saved-views/{viewId}` to obtain its latest revision. To archive it, send a `PATCH` to that URL with the returned revision and `"archived": true`. A concurrent edit returns HTTP 409 so the caller can read the latest settings before retrying.
