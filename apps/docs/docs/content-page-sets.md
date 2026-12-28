---
title: Make pages from a page set
description: Write one template, add rows of values from a spreadsheet, and get one draft article per row, each checked and waiting for approval.
---
Lea wants a page for every city where Slotwise has barbers taking bookings. In **Content**, under **Page sets**, she chooses **New page set** and calls it "Barbers by city". She adds two fields: `city`, a required text, and `streets`, a list. Her headline template is `Online booking for barbers in {{city}}`, and the page template is the Markdown she wants on every page, with `{{city}}` where the city goes and a list of the streets.

She copies her spreadsheet of cities, pastes it under **Rows to add** and chooses **Add the rows**. She previews the Leeds row, reads the page, then chooses **Make the pages**. Pinler makes one draft article per row. Each one waits in **Articles** with its checks, like any other draft, and nothing is published until she approves it.

## Fields

A field has a name that templates use, a label, a type and whether a row needs it. Names start with a lowercase letter and use lowercase letters, digits and `_`. A page set has at most 20 fields.

- **Text:** up to 2,000 characters.
- **Number:** a number, given as a number or as text such as `12`.
- **Web address:** an address starting with `https://` or `http://`.
- **List:** up to 50 texts. In pasted rows, separate the items with `|`.

## Templates

A page set has three templates: the headline, which also gives the slug, the meta description and the page in Markdown. They use these tags:

- `{{city}}` puts the field's value. A list gives its items separated by commas.
- `{{#each streets}}- {{this}}{{/each}}` repeats the part once per item of a list.
- `{{#if shops}}...{{/if}}` keeps the part only when the field has a value. Zero counts as a value.

A template that names a field the set does not have, or leaves a block open, is refused with the line to fix.

## Add rows

Paste rows copied from a spreadsheet, or comma separated text. The first line names the columns, by field name or label, in any case. A column that matches no field is left out and named. An empty cell counts as no value. A row that does not fit the fields, such as one without a required value, is left out with its line and the reason, and the others are added. A page set holds at most 1,000 rows.

## Make the pages

**Make the pages** makes the draft of every row that has none yet. A row is skipped, with the reason, when its headline would be refused the same way as a headline you add by hand, for example when the writing queue already has it. A skipped row stays without a draft: remove it, then add it again with the fix.

Drafts made from a page set go straight to **Articles** and never take a place in the writing queue. Their versions show "Written by a page set". Changing the templates later changes the drafts still to make, never the ones already made. Deleting a page set deletes its rows and keeps every draft it made.

## From an agent or the API

An agent creates a page set with `create_page_set`, adds up to 200 rows per call with `add_page_rows`, for example rows it collected through research, checks one page with `preview_page`, then calls `make_pages` until `summary.remaining` is zero or nothing more was made. `list_page_sets`, `get_page_set`, `update_page_set`, `delete_page_set`, `list_page_rows` and `delete_page_row` cover the rest. The API routes are under `/v1/projects/{id}/content/page-sets`. See [Use the API and MCP](./api-and-mcp.md).
