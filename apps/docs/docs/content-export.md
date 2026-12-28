---
title: Export your content
description: Download everything Pinler holds about a project's content, as one JSON file or as CSV tables for a spreadsheet.
---
Lea moves the Slotwise blog to a new site builder and wants to keep what Pinler made for it. At the end of the **Content** page she opens **Export content** and selects **Everything (JSON)**: one file holds every headline, every article with all its versions, and everything Pinler sent to her sites. She also takes **Keywords (CSV)** to sort the headlines by monthly searches in a spreadsheet.

Anyone who can open the project can export it, at any time. Each download reads the project again, so the file shows it as it is at that moment.

## What the JSON file holds

- The content settings: audience, topics to cover and avoid, excluded competitors, pace and link rules.
- Every headline in every state, declined ones included, with the search figures it was suggested from.
- Every article at its current text, with every saved version, oldest first, each with its full Markdown.
- Everything sent for each article: webhook deliveries, pull requests to the GitHub repository, posts on WordPress or Ghost, and IndexNow announcements, oldest first, with what each became and any error.
- The Google index checks and the last clicks and impressions Search Console reported for each article.

The file never holds a sealed credential: no WordPress or Ghost sign-in, no webhook signing secret and no IndexNow key. A webhook is named by its site alone, without the path or query of its address, since those often carry a token.

## The CSV tables

- **Articles:** one row per article at its current version, with its keyword, state, published revision, sources, cover and how many versions it has. The text itself is in the JSON file.
- **Keywords:** one row per headline, with its state, monthly searches, difficulty, intent and the research run it came from.
- **Publishing history:** one row per thing sent, with the article, where it went, the revision, the state and the address it became.

A cell that starts like a spreadsheet formula gets a leading apostrophe, so opening the file never runs anything.

## From an agent or the API

The MCP tool `export_content` returns the JSON document. The API route is `GET /v1/projects/{id}/content/export`. The document starts with `"format": "pinler-content-export"` and `"version": 1`. See [Use the API and MCP](./api-and-mcp.md).
