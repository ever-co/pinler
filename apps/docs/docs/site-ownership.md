---
title: Prove you run your site
description: Add a TXT record or a meta tag so a project records that whoever runs it also runs its site.
---
Lea set up a project for slotwise.example.com, and her client asks how anyone can tell the project belongs to the people who run the site. Lea adds one DNS record, selects **Check now** on the project overview, and the **Site ownership** panel shows **Proven** with the date.

Each project has its own token. Either of these proves it:

- A TXT record on the project's domain, with the value `pinler-site-verification=<token>`.
- A meta tag in the head of the home page: `<meta name="pinler-site-verification" content="<token>">`.

The **Site ownership** panel shows both with the project's token filled in and a button to copy each. Add one of them to the site, then select **Check now**.

## What a check reads

Pinler reads the TXT records of the domain first. When none of them holds the project's value, it reads `https://<domain>/`, follows up to three redirects that stay on the domain, and looks for the meta tag there. When neither proves it, the panel lists what each read found: a missing record, a home page that did not answer, or a tag with another token.

A new DNS record can take an hour to reach every resolver. A check made before then finds no record, so check again later.

## Keep the proof in place

Each check reads the proof again. While it holds, the panel keeps the date it was first proven. When the record and the tag are both gone, the check clears the proof and the panel shows **Not proven** again. Leave the record or the tag on the site.

Nothing in Pinler requires the proof today.

## From an agent or the API

The MCP tool `get_site_ownership` returns the token, the record, the meta tag and the result of the last check. `check_site_ownership` runs a check and returns the new result. The matching API routes are `GET /v1/projects/{id}/ownership` and `POST /v1/projects/{id}/ownership/check`. See [Use the API and MCP](./api-and-mcp.md).
