---
title: API reference
description: Every operation of the API with who may call it and its agent tool.
---

{/* Written by scripts/generate-reference.mjs from contracts/openapi/pinler-api.v1.json. Do not edit. */}

The API has 498 operations. The full document, with every value and every answer, is at
[`/openapi.yaml`](pathname:///openapi.yaml) and on your server at `/openapi.yaml` and `/openapi.json`. See
[Use the API and MCP](../api-and-mcp.md) for credentials and errors.

- **Credential**: `key` is a key of the workspace sent as a bearer credential, `browser` the session of the web
  app, `link` the token of a shared link. `none`: the request needs no key; the operations of signing in read
  the session of the browser on their own where they need one.
- **Key**: the access an integration key needs. `none` means an integration key may not call it.
- **For**: who in a workspace may call it.
- **Tool**: the agent tool that calls it.

## Site audit

Crawls the site of a project, finds its problems and says how to fix each.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/audit-rules` | List the rules of the site audit | key, browser | read-only or research | members | `list_audit_rules` |
| `GET /v1/crawls/{crawlId}` | Read one crawl | key, browser | read-only or research | members | `get_crawl` |
| `DELETE /v1/crawls/{crawlId}` | Delete a crawl that is over | key, browser | none | members | `delete_crawl` |
| `GET /v1/crawls/{crawlId}/issues` | List the issues a crawl found | key, browser | read-only or research | members | `list_crawl_issues` |
| `GET /v1/crawls/{crawlId}/issues/fix` | How to fix one issue | key, browser | read-only or research | members | `get_issue_fix` |
| `GET /v1/crawls/{crawlId}/link-ideas` | Ideas for links within the site | key, browser | read-only or research | members | `list_internal_link_ideas` |
| `GET /v1/crawls/{crawlId}/pages` | List the pages a crawl read | key, browser | read-only or research | members | `list_crawl_pages` |
| `GET /v1/crawls/{crawlId}/pages/{place}` | Read one page of a crawl with its links and issues | key, browser | read-only or research | members | `get_crawl_page` |
| `POST /v1/crawls/{crawlId}/pause` | Pause a crawl | key, browser | none | members | `pause_crawl` |
| `POST /v1/crawls/{crawlId}/resume` | Resume a paused crawl | key, browser | none | members | `resume_crawl` |
| `POST /v1/crawls/{crawlId}/stop` | Stop a crawl | key, browser | none | members | `stop_crawl` |
| `GET /v1/projects/{id}/audit-campaign` | Read the campaign of an audit | key, browser | read-only or research | members | `get_audit_campaign` |
| `GET /v1/projects/{id}/audit-history` | List a project's saved audits | key, browser | read-only or research | members | `list_audit_history` |
| `GET /v1/projects/{id}/audit-history/{baselineId}/compare/{currentId}` | Compare two audits of the same scope | key, browser | read-only or research | members | `compare_audit_findings` |
| `GET /v1/projects/{id}/crawls` | List the crawls of a project | key, browser | read-only or research | members | `list_crawls` |
| `POST /v1/projects/{id}/crawls` | Start a crawl of a project's site | key, browser | none | members | `start_crawl` |
| `GET /v1/projects/{id}/site-health` | Read the health of a project's site | key, browser | read-only or research | members | `get_site_health` |

## Chat

Ask in plain words, and a model does the work with the tools of Pinler, asking first before anything that costs money.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/chat/panel` | Where you keep the chat | key, browser | none | members | none |
| `PUT /v1/chat/panel` | Keep where the chat stands | key, browser | none | members | none |
| `GET /v1/chat/setup` | What the chat can do here | key, browser | read-only or research | members | `get_chat_setup` |
| `GET /v1/chats` | List your conversations | key, browser | read-only or research | members | `list_chats` |
| `POST /v1/chats` | Begin a conversation | key, browser | research | members | `create_chat` |
| `GET /v1/chats/{id}` | Read one conversation | key, browser | read-only or research | members | `get_chat` |
| `DELETE /v1/chats/{id}` | Delete one conversation | key, browser | research | members | `delete_chat` |
| `POST /v1/chats/{id}/messages` | Ask a question | key, browser | research | members | `send_chat_message` |
| `POST /v1/chats/{id}/steps/{step}` | Say yes or no to a step that waits | key, browser | research | members | `decide_chat_step` |
| `POST /v1/chats/{id}/stop` | Stop the answer being written | key, browser | research | members | `stop_chat` |

## Connections

The accounts this workspace connects at research suppliers, answer engines, writing models, site data sources and code hosts.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/models` | List the connected models | key, browser | read-only or research | members | `list_models` |
| `GET /v1/models/choices` | Read which model does what | key, browser | read-only or research | members | `get_model_choices` |
| `PUT /v1/models/choices` | Choose which model does what | key, browser | none | owners | none |
| `GET /v1/providers` | Discover operations and tenant configuration | key, browser | read-only or research | members | `list_providers` |
| `POST /v1/providers/{providerId}/check` | Check the saved keys of a provider | key, browser | none | owners | `check_provider` |
| `GET /v1/providers/{providerId}/settings` | Read tenant provider configuration metadata | key, browser | none | members | `get_provider_settings` |
| `PATCH /v1/providers/{providerId}/settings` | Change active state or credential fields | key, browser | none | owners | `update_provider_settings` |
| `DELETE /v1/providers/{providerId}/settings` | Disable a tenant connection and forget its stored credentials | key, browser | none | owners | `disconnect_provider` |

## Content

Plans the articles of a project: what they cover, which headlines come next and in which order.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/content/articles` | List articles | key, browser | none | members | `list_content_articles` |
| `GET /v1/projects/{id}/content/articles/{articleId}` | Read an article with its body, checks and structured data | key, browser | none | members | `get_content_article` |
| `PATCH /v1/projects/{id}/content/articles/{articleId}` | Save a new version of an article | key, browser | none | members | `update_content_article` |
| `POST /v1/projects/{id}/content/articles/{articleId}/approve` | Approve the article content that was read | key, browser | none | members | `approve_content_article` |
| `POST /v1/projects/{id}/content/articles/{articleId}/publish` | Publish the approved version that was read | key, browser | none | members | `publish_content_article` |
| `POST /v1/projects/{id}/content/articles/{articleId}/restore` | Bring an earlier version of an article back | key, browser | none | members | `restore_content_article_version` |
| `PUT /v1/projects/{id}/content/articles/{articleId}/tool` | Set the mini-tool of an article | key, browser | none | members | `set_article_tool` |
| `DELETE /v1/projects/{id}/content/articles/{articleId}/tool` | Remove the mini-tool of an article | key, browser | none | members | `remove_article_tool` |
| `GET /v1/projects/{id}/content/articles/{articleId}/tool/page` | Open the page the mini-tool of an article runs in | key, browser | none | members | none |
| `GET /v1/projects/{id}/content/articles/{articleId}/tool/price` | Read what writing the mini-tool of an article uses | key, browser | none | members | `price_article_tool` |
| `POST /v1/projects/{id}/content/articles/{articleId}/tool/write` | Ask Pinler to write the mini-tool of an article | key, browser | none | members | `write_article_tool` |
| `POST /v1/projects/{id}/content/articles/{articleId}/unpublish` | Take a published article off the site | key, browser | none | members | `unpublish_content_article` |
| `GET /v1/projects/{id}/content/articles/{articleId}/versions` | List the saved versions of an article | key, browser | none | members | `list_content_article_versions` |
| `GET /v1/projects/{id}/content/articles/{articleId}/versions/{revision}` | Read one saved version of an article | key, browser | none | members | `get_content_article_version` |
| `POST /v1/projects/{id}/content/deliveries/{deliveryId}/retry` | Send an event again | key, browser | none | members | `retry_content_delivery` |
| `GET /v1/projects/{id}/content/headlines` | List headlines | key, browser | none | members | `list_content_headlines` |
| `POST /v1/projects/{id}/content/headlines` | Add headlines to the writing queue | key, browser | none | members | `add_content_headlines` |
| `GET /v1/projects/{id}/content/headlines/{headlineId}` | Read one headline | key, browser | none | members | `get_content_headline` |
| `PATCH /v1/projects/{id}/content/headlines/{headlineId}` | Reword, brief or prioritize a suggested or scheduled headline | key, browser | none | members | `update_content_headline` |
| `POST /v1/projects/{id}/content/headlines/{headlineId}/article` | Submit the article for a scheduled headline | key, browser | none | members | `submit_article_draft` |
| `GET /v1/projects/{id}/content/headlines/{headlineId}/brief` | Read what an article for this headline must follow | key, browser | none | members | `get_article_brief` |
| `POST /v1/projects/{id}/content/headlines/{headlineId}/decline` | Take a suggested or scheduled headline out of the plan | key, browser | none | members | `decline_content_headline` |
| `POST /v1/projects/{id}/content/headlines/{headlineId}/schedule` | Put a suggested or declined headline in the writing queue | key, browser | none | members | `schedule_content_headline` |
| `POST /v1/projects/{id}/content/headlines/{headlineId}/write` | Ask Pinler to write the article for a scheduled headline | key, browser | none | members | `write_content_article` |
| `GET /v1/projects/{id}/content/headlines/{headlineId}/writing` | Read how Pinler's writing of this headline is going | key, browser | none | members | `get_content_writing` |
| `GET /v1/projects/{id}/content/headlines/{headlineId}/writing/price` | Read what writing the article of a headline uses | key, browser | none | members | `price_content_article` |
| `GET /v1/projects/{id}/content/published` | List what is published | key, browser | read-only or research | members | `list_published_content` |
| `GET /v1/projects/{id}/content/published/{slug}` | Read a published article by its slug | key, browser | read-only or research | members | `get_published_content` |
| `GET /v1/projects/{id}/content/queue` | Read the writing queue in the order articles will be written | key, browser | none | members | `get_content_queue` |
| `GET /v1/projects/{id}/content/settings` | Read what articles cover, what they avoid and how often they are written | key, browser | none | members | `get_content_settings` |
| `PUT /v1/projects/{id}/content/settings` | Save the content settings | key, browser | none | members | `save_content_settings` |
| `GET /v1/projects/{id}/content/site` | Read where the site shows its articles | key, browser | none | members | `get_content_site` |
| `PATCH /v1/projects/{id}/content/site` | Save where the site shows its articles | key, browser | none | members | `update_content_site` |
| `POST /v1/projects/{id}/content/suggestions` | Suggest headlines from the project's keyword research | key, browser | none | members | `suggest_content_headlines` |
| `GET /v1/projects/{id}/content/webhooks` | List the webhooks | key, browser | none | members | `list_content_webhooks` |
| `POST /v1/projects/{id}/content/webhooks` | Add a webhook | key, browser | none | members | `create_content_webhook` |
| `PATCH /v1/projects/{id}/content/webhooks/{webhookId}` | Turn a webhook on or off | key, browser | none | members | `update_content_webhook` |
| `DELETE /v1/projects/{id}/content/webhooks/{webhookId}` | Remove a webhook | key, browser | none | members | `remove_content_webhook` |
| `GET /v1/projects/{id}/content/webhooks/{webhookId}/deliveries` | List what a webhook heard | key, browser | none | members | `list_content_deliveries` |
| `GET /v1/writers` | List the writing models a workspace can connect | key, browser | none | members | `list_content_writers` |

## Delivery

Who writes to the people of a project, from which domain, and whom nobody writes to.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `PUT /v1/projects/{id}/delivery/separate-clients` | Say whether projects are separate clients | key, browser | delivery.write | owners | none |
| `GET /v1/projects/{id}/delivery/settings` | Get how a project sends mail | key, browser | delivery.read | members | `get_delivery_settings` |
| `PUT /v1/projects/{id}/delivery/settings` | Change how a project sends mail | key, browser | none | owners | none |
| `POST /v1/projects/{id}/do-not-write` | Put people or companies on the list | key, browser | delivery.write | members | `add_do_not_write` |
| `POST /v1/projects/{id}/do-not-write/check` | Ask whether somebody may be written to | key, browser | delivery.read | members | `check_do_not_write` |
| `POST /v1/projects/{id}/do-not-write/search` | List whom nobody writes to | key, browser | delivery.read | members | `list_do_not_write` |
| `POST /v1/projects/{id}/do-not-write/{entryId}/lift` | Take one entry off the list | key, browser | delivery.write | members | none |

## Accounts

Accounts and the ways to sign in, visitors without an account, and the roles of a demo.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /api/auth/anonymous` | Read a short computation the browser solves before opening a workspace without an account | none | none | anyone | none |
| `POST /api/auth/anonymous` | Open a workspace without an account | none | none | anyone | none |
| `GET /api/auth/callback/{provider}` | Complete the registered provider callback | none | none | anyone | none |
| `GET /api/auth/error` | Return to the sign-in screen | none | none | anyone | none |
| `POST /api/auth/link-social` | Connect a provider to the current verified account | none | none | anyone | none |
| `GET /api/auth/list-accounts` | List the signed-in user's connected methods | none | none | anyone | none |
| `GET /api/auth/magic-link/verify` | Consume the single-use email sign-in token | none | none | anyone | none |
| `POST /api/auth/request-password-reset` | Request a password reset | none | none | anyone | none |
| `POST /api/auth/reset-password` | Choose the new password | none | none | anyone | none |
| `GET /api/auth/reset-password/{token}` | Open the password reset form | none | none | anyone | none |
| `POST /api/auth/sign-in/email` | Sign in with a verified email and password | none | none | anyone | none |
| `POST /api/auth/sign-in/magic-link` | Request a single-use sign-in link | none | none | anyone | none |
| `POST /api/auth/sign-in/social` | Start provider sign-in | none | none | anyone | none |
| `POST /api/auth/sign-out` | Revoke the current browser session | none | none | anyone | none |
| `POST /api/auth/sign-up/email` | Register a local account and request verification | none | none | anyone | none |
| `POST /api/auth/unlink-account` | Disconnect an owned federated sign-in method | none | none | anyone | none |
| `GET /api/auth/verify-email` | Confirm ownership of the email address | none | none | anyone | none |
| `GET /v1/auth/methods` | Read the configured browser sign-in methods | none | none | anyone | none |
| `GET /v1/auth/session` | Read the active browser account and its workspace assignment | none | none | anyone | none |
| `GET /v1/demo` | Read the roles a visitor can open on a demo installation | none | none | anyone | none |

## Mentions

The questions buyers ask answer engines, the pages their answers cite, and the pitches to the pages worth asking for a mention.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/buyer-questions` | Read the buyer questions | key, browser | none | members | `get_buyer_questions` |
| `PUT /v1/projects/{id}/buyer-questions` | Save the buyer questions | key, browser | none | members | `save_buyer_questions` |
| `POST /v1/projects/{id}/buyer-questions/suggestions` | Suggest buyer questions | key, browser | none | members | `suggest_buyer_questions` |
| `POST /v1/projects/{id}/buyer-questions/track` | Track the buyer questions | key, browser | none | members | `track_buyer_questions` |
| `GET /v1/projects/{id}/cited-pages` | List cited pages | key, browser | none | members | `list_cited_pages` |
| `POST /v1/projects/{id}/cited-pages/{pageId}/check` | Read a cited page | key, browser | none | members | `check_cited_page` |
| `GET /v1/projects/{id}/outreach` | List outreach threads | key, browser | none | members | `list_outreach` |
| `GET /v1/projects/{id}/outreach/blocked-domains` | List blocked domains | key, browser | none | members | `list_blocked_domains` |
| `POST /v1/projects/{id}/outreach/blocked-domains` | Block domains | key, browser | none | members | `block_domains` |
| `POST /v1/projects/{id}/outreach/blocked-domains/unblock` | Unblock domains | key, browser | none | members | `unblock_domains` |
| `GET /v1/projects/{id}/outreach/follow-up-settings` | Read the follow-up settings | key, browser | none | members | `get_follow_up_settings` |
| `PUT /v1/projects/{id}/outreach/follow-up-settings` | Save the follow-up settings | key, browser | none | members | `save_follow_up_settings` |
| `GET /v1/projects/{id}/outreach/report` | List every outreach thread for a results report, oldest first | key, browser | none | members | `get_outreach_report` |
| `GET /v1/projects/{id}/outreach/sender` | Read who pitches are from | key, browser | none | members | `get_outreach_sender` |
| `PUT /v1/projects/{id}/outreach/sender` | Save who pitches are from | key, browser | none | members | `save_outreach_sender` |
| `GET /v1/projects/{id}/outreach/targeting` | Read the outreach targeting | key, browser | none | members | `get_outreach_targeting` |
| `PUT /v1/projects/{id}/outreach/targeting` | Save the outreach targeting | key, browser | none | members | `save_outreach_targeting` |
| `GET /v1/projects/{id}/outreach/{threadId}` | Read an outreach thread | key, browser | none | members | `get_outreach_thread` |
| `PATCH /v1/projects/{id}/outreach/{threadId}` | Change an outreach thread | key, browser | none | members | `update_outreach_thread` |
| `POST /v1/projects/{id}/outreach/{threadId}/check` | Check the placement page | key, browser | none | members | `check_placement` |
| `POST /v1/projects/{id}/outreach/{threadId}/follow-up` | Prepare a follow-up | key, browser | none | members | `prepare_follow_up` |
| `POST /v1/projects/{id}/outreach/{threadId}/redirect` | Redirect a thread to another address | key, browser | none | members | `redirect_outreach_thread` |
| `POST /v1/projects/{id}/outreach/{threadId}/replies` | Record a reply in a thread | key, browser | none | members | `record_outreach_reply` |
| `DELETE /v1/projects/{id}/outreach/{threadId}/replies/{replyId}` | Delete a pasted reply | key, browser | none | members | `delete_outreach_reply` |
| `POST /v1/projects/{id}/outreach/{threadId}/reply-draft` | Prepare an answer to a reply | key, browser | none | members | `draft_outreach_reply` |
| `GET /v1/projects/{id}/pitches` | List pitches | key, browser | none | members | `list_pitches` |
| `POST /v1/projects/{id}/pitches` | Prepare a pitch | key, browser | none | members | `prepare_pitch` |
| `POST /v1/projects/{id}/pitches/approve` | Approve several pitches at once | key, browser | none | members | `approve_pitches` |
| `GET /v1/projects/{id}/pitches/{pitchId}` | Read a pitch | key, browser | none | members | `get_pitch` |
| `PATCH /v1/projects/{id}/pitches/{pitchId}` | Change a pitch | key, browser | none | members | `update_pitch` |
| `POST /v1/projects/{id}/pitches/{pitchId}/approve` | Approve a pitch | key, browser | none | members | `approve_pitch` |
| `POST /v1/projects/{id}/pitches/{pitchId}/draft` | Hand over a pitch an agent wrote | key, browser | none | members | `submit_pitch_draft` |
| `GET /v1/projects/{id}/pitches/{pitchId}/handoff` | Get the approved pitch to send | key, browser | none | members | `get_pitch_handoff` |
| `POST /v1/projects/{id}/pitches/{pitchId}/sent` | Record a pitch as sent | key, browser | none | members | `record_pitch_sent` |
| `POST /v1/projects/{id}/pitches/{pitchId}/skip` | Skip a pitch | key, browser | none | members | `skip_pitch` |
| `POST /v1/projects/{id}/pitches/{pitchId}/write` | Ask Pinler to write a pitch | key, browser | none | members | `write_pitch` |
| `GET /v1/projects/{id}/prospects` | List mention prospects | key, browser | none | members | `list_prospects` |
| `POST /v1/projects/{id}/prospects/import` | Import mention prospects | key, browser | none | members | `import_prospects` |
| `POST /v1/projects/{id}/prospects/refresh` | Find mention prospects | key, browser | none | members | `refresh_prospects` |
| `GET /v1/projects/{id}/prospects/{prospectId}` | Read a mention prospect | key, browser | none | members | `get_prospect` |
| `PATCH /v1/projects/{id}/prospects/{prospectId}` | Shortlist or skip a mention prospect | key, browser | none | members | `update_prospect` |
| `POST /v1/projects/{id}/prospects/{prospectId}/check` | Read a mention prospect | key, browser | none | members | `check_prospect` |
| `GET /v1/projects/{id}/prospects/{prospectId}/contacts` | List the contact points of a prospect | key, browser | none | members | `list_prospect_contacts` |
| `POST /v1/projects/{id}/prospects/{prospectId}/contacts/refresh` | Read the contact points of a prospect | key, browser | none | members | `refresh_prospect_contacts` |

## Overview

How each project is found: search, answers and keyword positions, side by side.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/portfolio` | Compare the projects of the workspace | key, browser | read-only or research | members | `get_portfolio` |
| `GET /v1/projects/{id}/overview` | Read how a project is found | key, browser | read-only or research | members | `get_project_overview` |

## People

The people a project knows or may write to, what it knows about them, and where that comes from.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `POST /v1/projects/{id}/companies` | Add a company | key, browser | people.write | members | `add_company` |
| `POST /v1/projects/{id}/companies/search` | Find companies of a project | key, browser | people.read | members | `find_companies` |
| `GET /v1/projects/{id}/companies/{companyId}` | Get a company | key, browser | people.read | members | `get_company` |
| `PATCH /v1/projects/{id}/companies/{companyId}` | Change a company | key, browser | people.write | members | `update_company` |
| `PUT /v1/projects/{id}/companies/{companyId}/facts` | Write what is known about a company | key, browser | people.write | members | `save_company_facts` |
| `GET /v1/projects/{id}/companies/{companyId}/notes` | List the notes about a company | key, browser | people.read | members | `list_company_notes` |
| `POST /v1/projects/{id}/companies/{companyId}/notes` | Write a note about a company | key, browser | people.write | members | `add_company_note` |
| `PUT /v1/projects/{id}/companies/{companyId}/tags` | Set the tags of a company | key, browser | people.write | members | `set_company_tags` |
| `POST /v1/projects/{id}/people` | Add a person | key, browser | people.write | members | `add_person` |
| `GET /v1/projects/{id}/people/duplicates` | List duplicates | key, browser | people.read | members | `list_duplicates` |
| `POST /v1/projects/{id}/people/duplicates/{pairId}/different` | Keep two apart | key, browser | people.write | members | `keep_apart` |
| `GET /v1/projects/{id}/people/fields` | List the fields a project has of its own | key, browser | people.read | members | `list_people_fields` |
| `POST /v1/projects/{id}/people/fields` | Add a field to a project | key, browser | people.write | members | `add_people_field` |
| `PATCH /v1/projects/{id}/people/fields/{field}` | Change a field of a project | key, browser | people.write | members | `update_people_field` |
| `DELETE /v1/projects/{id}/people/fields/{field}` | Remove a field from a project | key, browser | people.write | members | `remove_people_field` |
| `POST /v1/projects/{id}/people/merge` | Merge two people | key, browser | people.write | members | `merge_people` |
| `POST /v1/projects/{id}/people/merge/preview` | Preview a merge | key, browser | people.read | members | `preview_merge` |
| `GET /v1/projects/{id}/people/merges` | List merges | key, browser | people.read | members | `list_merges` |
| `POST /v1/projects/{id}/people/merges/{mergeId}/undo` | Undo a merge | key, browser | people.write | members | `undo_merge` |
| `PATCH /v1/projects/{id}/people/notes/{noteId}` | Change a note | key, browser | people.write | members | `update_note` |
| `DELETE /v1/projects/{id}/people/notes/{noteId}` | Remove a note | key, browser | people.write | members | `remove_note` |
| `GET /v1/projects/{id}/people/numbers` | Count the people of a project | key, browser | people.read | members | `get_people_numbers` |
| `POST /v1/projects/{id}/people/search` | Find people of a project | key, browser | people.read | members | `find_people` |
| `POST /v1/projects/{id}/people/sources/{sourceId}/strike` | Strike a source | key, browser | people.write | members | `strike_person_source` |
| `GET /v1/projects/{id}/people/tags` | List the tags of a project | key, browser | people.read | members | `list_people_tags` |
| `PATCH /v1/projects/{id}/people/tags/{tagId}` | Rename or join a tag | key, browser | people.write | members | `update_people_tag` |
| `DELETE /v1/projects/{id}/people/tags/{tagId}` | Remove a tag | key, browser | people.write | members | `remove_people_tag` |
| `GET /v1/projects/{id}/people/{personId}` | Get a person | key, browser | people.read | members | `get_person` |
| `PATCH /v1/projects/{id}/people/{personId}` | Change a person | key, browser | people.write | members | `update_person` |
| `GET /v1/projects/{id}/people/{personId}/facts` | List what is known about a person | key, browser | people.read | members | `list_person_facts` |
| `PUT /v1/projects/{id}/people/{personId}/facts` | Write values into the fields of a person | key, browser | people.write | members | `save_person_facts` |
| `GET /v1/projects/{id}/people/{personId}/notes` | List the notes about a person | key, browser | people.read | members | `list_person_notes` |
| `POST /v1/projects/{id}/people/{personId}/notes` | Write a note about a person | key, browser | people.write | members | `add_person_note` |
| `PUT /v1/projects/{id}/people/{personId}/positions` | Write where a person works and worked | key, browser | people.write | members | `save_person_positions` |
| `PUT /v1/projects/{id}/people/{personId}/relations` | Write what a person looks after and who introduced them | key, browser | people.write | members | `save_person_relations` |
| `POST /v1/projects/{id}/people/{personId}/sources` | Add a source to a person | key, browser | people.write | members | `add_person_source` |
| `PUT /v1/projects/{id}/people/{personId}/tags` | Set the tags of a person | key, browser | people.write | members | `set_person_tags` |

## Modules and plugins

Shows what runs here and lets you switch it on and off.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/platform/me` | Who calls. | key | read-only or research | members | `who_am_i` |
| `GET /v1/platform/modules` | Lists the modules that run here. | key, browser | read-only or research | members | `list_modules` |
| `PATCH /v1/platform/modules/{id}` | Switches a module on or off for the workspace. Its data stays. | key, browser | none | owners | `switch_module` |
| `GET /v1/platform/plugins` | Lists the plugins that run here. | key, browser | read-only or research | members | `list_plugins` |
| `PATCH /v1/platform/plugins/{id}` | Switches a plugin on or off for the workspace. Its settings and its account stay. | key, browser | none | owners | `switch_plugin` |
| `PATCH /v1/platform/plugins/{id}/account` | Saves fields of the account of a plugin. One that is not named keeps its value, and null empties one. | key, browser | none | owners | `connect_plugin` |
| `DELETE /v1/platform/plugins/{id}/account` | Removes the account of a plugin. | key, browser | none | owners | `disconnect_plugin` |
| `POST /v1/platform/plugins/{id}/accounts` | Adds an account of a plugin beside the first one, such as the account of another client. | key, browser | none | owners | none |
| `PATCH /v1/platform/plugins/{id}/accounts/{accountId}` | Saves the label and fields of an account of a plugin beside the first one | key, browser | none | owners | none |
| `DELETE /v1/platform/plugins/{id}/accounts/{accountId}` | Removes an account of a plugin saved beside the first one | key, browser | none | owners | `disconnect_plugin_account` |
| `PUT /v1/platform/plugins/{id}/settings` | Saves every setting of a plugin. One that is missing goes back to its default. | key, browser | none | owners | `save_plugin_settings` |
| `GET /v1/platform/seams` | Lists what runs here, what fills each contract, and what does nothing and why. | key | none | the operator | `list_seams` |
| `GET /v1/platform/tools` | Lists the agent tools this caller may use, of the modules that are on. | key | read-only or research | members | none |

## Projects

The sites a workspace works on, and the proof that they are its own.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects` | List accessible projects | key, browser | read-only or research | members | `list_projects` |
| `POST /v1/projects` | Create a research project | key, browser | none | members | `create_project` |
| `GET /v1/projects/{id}` | Read one project | key, browser | read-only or research | members | `get_project` |
| `PATCH /v1/projects/{id}` | Rename a project | key, browser | none | members | `rename_project` |
| `GET /v1/projects/{id}/ownership` | Read whether the site's owner proved they set it up in this project | key, browser | none | members | `get_site_ownership` |
| `POST /v1/projects/{id}/ownership/check` | Look for the ownership record and tag again | key, browser | none | members | `check_site_ownership` |
| `GET /v1/projects/{id}/time-zone` | Read the time zone of a project | key, browser | read-only or research | members | `get_project_time_zone` |
| `PUT /v1/projects/{id}/time-zone` | Choose the time zone of a project | key, browser | none | members | `set_project_time_zone` |

## Free tools

Checks of texts and pages that anyone can run without an account.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/public-tools` | List the free tools, whether each is set up on this installation, and their limits | key | read-only or research | members | `list_public_tools` |
| `GET /v1/public-tools/broken-links` | Check the links on one page, or on up to 10 pages of a site | key | read-only or research | members | `check_broken_links` |
| `GET /v1/public-tools/canonical` | Check a page's canonical declarations and follow the canonical chain | key | read-only or research | members | `check_canonical` |
| `GET /v1/public-tools/crawler` | Read the user agent and robots.txt token Pinler's crawler sends, and its published addresses | key | read-only or research | members | `get_crawler_identity` |
| `POST /v1/public-tools/keyword-difficulty` | Read difficulty, search volume and competition for up to 10 keywords with the operator's keyword data account | key | read-only or research | members | `check_keyword_difficulty` |
| `POST /v1/public-tools/meta-descriptions` | Suggest meta descriptions for a page with the operator's writing model | key | read-only or research | members | `suggest_meta_descriptions` |
| `GET /v1/public-tools/outline` | Read the H1 to H6 outline of a public page as text, Markdown and HTML, with heading problems | key | read-only or research | members | `extract_page_outline` |
| `POST /v1/public-tools/readability` | Score English text with the Flesch-Kincaid grade and reading ease, with tips | key | read-only or research | members | `analyze_readability` |
| `POST /v1/public-tools/robots-txt` | Validate a robots.txt and test which crawlers may fetch which paths | key | read-only or research | members | `check_robots_txt` |
| `GET /v1/public-tools/sitemap-urls` | List the page addresses in a sitemap, a sitemap index, or the sitemaps a site declares | key | read-only or research | members | `extract_sitemap_urls` |
| `POST /v1/public-tools/structured-data` | Build Article, FAQPage or QAPage JSON-LD and list missing or invalid fields | key | read-only or research | members | `build_structured_data` |
| `POST /v1/public-tools/title-ideas` | Suggest title tags for a keyword with the operator's writing model | key | read-only or research | members | `suggest_titles` |

## Reports

Reports of a project made of its classified answers, each with the evidence behind it, the views of reports people saved, and the reports of an agency over the counts its clients approved.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/agency-approvals` | Read active approvals issued by this project | key, browser | none | members | `list_agency_approvals` |
| `POST /v1/projects/{id}/agency-approvals` | Authorize this project's counts under an explicit shareable label | key, browser | none | members | `approve_agency_source` |
| `DELETE /v1/projects/{id}/agency-approvals/{approvalId}` | Revoke this project's approval and remove its counts from live reports | key, browser | none | members | `withdraw_agency_approval` |
| `POST /v1/projects/{id}/agency-invitations/preview` | Review the report title and dataset before approving a source | key, browser | none | members | `preview_agency_invitation` |
| `GET /v1/projects/{id}/agency-reports` | List agency reports managed by this authorized project | key, browser | none | members | `list_agency_reports` |
| `POST /v1/projects/{id}/agency-reports` | Create a report without any source approvals | key, browser | none | members | `create_agency_report` |
| `POST /v1/projects/{id}/agency-reports/{reportId}/invitation` | Issue or replace the seven-day source invitation | key, browser | none | members | `issue_agency_invitation` |
| `DELETE /v1/projects/{id}/agency-reports/{reportId}/invitation` | Withdraw the ability to accept new approvals with the current invitation | key, browser | none | members | `revoke_agency_invitation` |
| `POST /v1/projects/{id}/agency-reports/{reportId}/share` | Issue a time-limited bearer link for explicitly selected active approval IDs | key, browser | none | members | `issue_agency_share` |
| `DELETE /v1/projects/{id}/agency-reports/{reportId}/share` | Revoke the live link for this report | key, browser | none | members | `revoke_agency_share` |
| `GET /v1/projects/{id}/agency-reports/{reportId}/sources` | List active, individually approved sources for this report | key, browser | none | members | `list_agency_sources` |
| `GET /v1/projects/{id}/agency-reports/{reportId}/summary` | Read aggregate coverage for active project approvals | key, browser | none | members | `get_agency_coverage` |
| `GET /v1/projects/{id}/answer-cohorts` | Compare observed answer cohorts across two UTC date windows | key, browser | read-only or research | members | `compare_answer_cohorts` |
| `GET /v1/projects/{id}/dashboard` | Read aggregate project evidence | key, browser | read-only or research | members | `get_dashboard` |
| `GET /v1/projects/{id}/estimates` | Read saved cost estimates for the project, newest first | key, browser | read-only or research | members | `list_estimates` |
| `POST /v1/projects/{id}/estimates` | Save a project estimate of the planned supplier usage | key, browser | research | members | `estimate_research` |
| `GET /v1/projects/{id}/reports` | List the reports of a project | key, browser | read-only or research | members | `list_reports` |
| `GET /v1/projects/{id}/reports/{reportId}` | Read a report of a project | key, browser | read-only or research | members | `get_report` |
| `GET /v1/projects/{id}/saved-views` | List a project's named active or archived report views | key, browser | read-only or research | members | `list_saved_views` |
| `POST /v1/projects/{id}/saved-views` | Save a named report with validated filters | key, browser | none | members | `create_saved_view` |
| `GET /v1/projects/{id}/saved-views/{viewId}` | Read saved filters and their project-scoped audit references | key, browser | read-only or research | members | `get_saved_view` |
| `PATCH /v1/projects/{id}/saved-views/{viewId}` | Rename, revise, archive or restore a named view | key, browser | none | members | `update_saved_view` |
| `GET /v1/shared/agency-reports/{reportId}` | Read approved aggregate counts with a current scoped share bearer | link | none | members | none |

## Usage

Counts the metered runs of a workspace by month, and keeps them under the limit of the operator.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/usage` | Read the current monthly execution allowance | key, browser | none | members | `get_usage` |

## Workspaces

The people of a workspace, their roles and invitations, and keys for other programs.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `POST /api/auth/create-integration-key` | Issue a scoped key for REST and MCP research | none | none | anyone | none |
| `POST /api/auth/integration-key-approval` | Let a key approve, or take that back | none | none | anyone | none |
| `GET /api/auth/integration-keys` | List the verified account's integration keys | none | none | anyone | none |
| `POST /api/auth/revoke-integration-key` | Revoke a key issued by the current account | none | none | anyone | none |
| `POST /v1/invitations/accept` | Join a workspace with an invitation link | key, browser | none | members | none |
| `POST /v1/invitations/preview` | Read what an invitation link offers before joining | key, browser | none | members | none |
| `GET /v1/workspace/invitations` | List the invitations of the current workspace | key, browser | none | members | none |
| `POST /v1/workspace/invitations` | Make a one-time link to join the current workspace | key, browser | none | members | none |
| `DELETE /v1/workspace/invitations/{invitationId}` | Revoke an invitation that nobody used yet | key, browser | none | members | none |
| `GET /v1/workspace/members` | List the people in the current workspace | key, browser | read-only or research | members | `list_workspace_members` |
| `PATCH /v1/workspace/members/{userId}` | Change the role of someone who joined the current workspace | key, browser | none | members | none |
| `DELETE /v1/workspace/members/{userId}` | Remove someone from the current workspace, or leave it | key, browser | none | members | none |
| `GET /v1/workspaces` | List the workspaces the signed-in person can work in | key, browser | none | members | none |

## Visibility in answers

How answer engines speak of your brand, beside whom, and from which pages.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `DELETE /v1/projects/{id}/visibility` | Delete what a project tracked | key, browser | none | owners | none |
| `GET /v1/projects/{id}/visibility/answers` | List the answers behind the figures | key, browser | read-only or research | members | `list_visibility_answers` |
| `GET /v1/projects/{id}/visibility/answers/{answer}` | Read one answer | key, browser | read-only or research | members | `get_visibility_answer` |
| `GET /v1/projects/{id}/visibility/brand` | Read the brand a project tracks | key, browser | read-only or research | members | `get_visibility_brand` |
| `PUT /v1/projects/{id}/visibility/brand` | Set the brand of a project | key, browser | research | members | `save_visibility_brand` |
| `GET /v1/projects/{id}/visibility/breakdown` | Read the brand's figures by prompt, tag, persona, intent, country or engine | key, browser | read-only or research | members | `get_visibility_breakdown` |
| `GET /v1/projects/{id}/visibility/comments` | List the comments of a project | key, browser | read-only or research | members | `list_visibility_comments` |
| `POST /v1/projects/{id}/visibility/comments` | Write a comment on a prompt or an answer | key, browser | research | members | `add_visibility_comment` |
| `PUT /v1/projects/{id}/visibility/comments/{commentId}` | Change a comment | key, browser | research | members | `change_visibility_comment` |
| `DELETE /v1/projects/{id}/visibility/comments/{commentId}` | Take a comment away | key, browser | research | members | `remove_visibility_comment` |
| `GET /v1/projects/{id}/visibility/companies` | List the competitors a project tracks | key, browser | read-only or research | members | `list_visibility_companies` |
| `POST /v1/projects/{id}/visibility/companies` | Add or change a competitor | key, browser | research | members | `save_visibility_company` |
| `GET /v1/projects/{id}/visibility/companies/found` | Find companies that answers name and the project does not track | key, browser | read-only or research | members | `find_visibility_competitors` |
| `POST /v1/projects/{id}/visibility/companies/merge` | Merge competitors into another company | key, browser | research | members | `merge_visibility_companies` |
| `DELETE /v1/projects/{id}/visibility/companies/{companyId}` | Stop tracking a competitor | key, browser | research | members | `remove_visibility_company` |
| `GET /v1/projects/{id}/visibility/cost` | Read what a project spent on a day | key, browser | read-only or research | members | `get_visibility_cost` |
| `GET /v1/projects/{id}/visibility/engines` | List the engines of a project | key, browser | read-only or research | members | `list_visibility_engines` |
| `PUT /v1/projects/{id}/visibility/engines` | Choose the engines of a project | key, browser | research | members | `save_visibility_engines` |
| `POST /v1/projects/{id}/visibility/engines/projection` | Work out what a choice of engines costs | key, browser | read-only or research | members | `project_visibility_cost` |
| `GET /v1/projects/{id}/visibility/export` | Export the answers of a project | key, browser | read-only or research | members | `export_visibility_answers` |
| `GET /v1/projects/{id}/visibility/extras` | Read the product cards and the sponsored blocks inside the answers | key, browser | read-only or research | members | `get_visibility_extras` |
| `GET /v1/projects/{id}/visibility/feed` | Read the answers as a data feed | key, browser | read-only or research | members | `read_visibility_feed` |
| `GET /v1/projects/{id}/visibility/feed/days` | Read the daily counts as a data feed | key, browser | read-only or research | members | `read_visibility_day_feed` |
| `GET /v1/projects/{id}/visibility/gaps` | List the prompts that lead to competitors and never to the brand | key, browser | read-only or research | members | `list_visibility_gaps` |
| `GET /v1/projects/{id}/visibility/imports` | The sources a project imports answers asked before from | key, browser | read-only or research | members | `list_visibility_imports` |
| `POST /v1/projects/{id}/visibility/imports` | Start to import the answers a source keeps of a project | key, browser | research | members | `add_visibility_import` |
| `DELETE /v1/projects/{id}/visibility/imports/{importId}` | Stop importing from a source | key, browser | research | members | `remove_visibility_import` |
| `GET /v1/projects/{id}/visibility/judge-report` | The judge of a project and its report on the labelled set. | key, browser | read-only or research | members | `get_judge_report` |
| `GET /v1/projects/{id}/visibility/markets` | List the markets of a project | key, browser | read-only or research | members | `list_markets` |
| `PUT /v1/projects/{id}/visibility/markets` | Set the markets of a project | key, browser | research | members | `save_markets` |
| `GET /v1/projects/{id}/visibility/overview` | Read the figures of a project in a period | key, browser | read-only or research | members | `get_visibility_overview` |
| `POST /v1/projects/{id}/visibility/pause` | Pause the tracking of a project | key, browser | research | members | `pause_visibility` |
| `GET /v1/projects/{id}/visibility/personas` | List the personas of a project | key, browser | read-only or research | members | `list_personas` |
| `POST /v1/projects/{id}/visibility/personas` | Add a persona to a project, or write one anew | key, browser | research | members | `save_persona` |
| `GET /v1/projects/{id}/visibility/prompts` | List the prompts of a project | key, browser | read-only or research | members | `list_visibility_prompts` |
| `POST /v1/projects/{id}/visibility/prompts` | Add a prompt to a project | key, browser | research | members | `add_visibility_prompt` |
| `POST /v1/projects/{id}/visibility/prompts/paste` | Add many prompts to a project at once | key, browser | research | members | `add_visibility_prompts` |
| `POST /v1/projects/{id}/visibility/prompts/suggestions` | Suggest new prompts | key, browser | research | members | `suggest_visibility_prompts` |
| `PATCH /v1/projects/{id}/visibility/prompts/{promptId}` | Change a prompt | key, browser | research | members | `update_visibility_prompt` |
| `GET /v1/projects/{id}/visibility/prompts/{promptId}/run` | Read what asking a prompt now costs | key, browser | read-only or research | members | `price_visibility_run` |
| `POST /v1/projects/{id}/visibility/prompts/{promptId}/run` | Ask a prompt now | key, browser | research | members | `run_visibility_now` |
| `GET /v1/projects/{id}/visibility/prompts/{promptId}/slots` | List the slots of a prompt | key, browser | read-only or research | members | `list_visibility_slots` |
| `POST /v1/projects/{id}/visibility/prompts/{promptId}/translations` | Translate a prompt into other languages | key, browser | research | members | `translate_visibility_prompt` |
| `POST /v1/projects/{id}/visibility/prompts/{promptId}/variants` | Add a variant to a prompt | key, browser | research | members | `add_visibility_variant` |
| `GET /v1/projects/{id}/visibility/prompts/{promptId}/volume` | Read the rough volume of a prompt | key, browser | read-only or research | members | `get_prompt_volume` |
| `POST /v1/projects/{id}/visibility/resume` | Resume the tracking of a project | key, browser | research | members | `resume_visibility` |
| `GET /v1/projects/{id}/visibility/searches` | Read what engines searched for | key, browser | read-only or research | members | `get_visibility_searches` |
| `GET /v1/projects/{id}/visibility/settings` | Read what a project sets for its answers | key, browser | read-only or research | members | `get_visibility_settings` |
| `PUT /v1/projects/{id}/visibility/settings` | Choose how long a project keeps its answers | key, browser | none | owners | none |
| `GET /v1/projects/{id}/visibility/settings/leaving` | Ask which answers would leave under a number of months | key, browser | read-only or research | members | none |
| `GET /v1/projects/{id}/visibility/setup` | Read the newest set-up research | key, browser | read-only or research | members | `get_visibility_setup` |
| `POST /v1/projects/{id}/visibility/setup` | Start set-up research | key, browser | research | members | `start_visibility_setup` |
| `GET /v1/projects/{id}/visibility/setup/models` | List the writing models for set-up research | key, browser | read-only or research | members | `list_visibility_setup_models` |
| `GET /v1/projects/{id}/visibility/sources` | Read what the answers cite | key, browser | read-only or research | members | `get_visibility_sources` |
| `GET /v1/projects/{id}/visibility/sources/changes` | List the sources that are new and those that are gone | key, browser | read-only or research | members | `list_visibility_source_changes` |
| `GET /v1/projects/{id}/visibility/sources/channels` | Read which kinds of sources stand behind answers that name each company | key, browser | read-only or research | members | `get_visibility_channels` |
| `GET /v1/projects/{id}/visibility/sources/communities` | List the communities the answers cite | key, browser | read-only or research | members | `list_visibility_communities` |
| `GET /v1/projects/{id}/visibility/sources/stability` | Read how settled the sources of each prompt are | key, browser | read-only or research | members | `get_visibility_source_stability` |
| `GET /v1/projects/{id}/visibility/sources/to-ask` | List the pages worth asking for a mention | key, browser | read-only or research | members | `list_visibility_pages_to_ask` |
| `PUT /v1/projects/{id}/visibility/sources/{domain}` | Mark a domain as the brand's or a competitor's | key, browser | research | members | `mark_visibility_domain` |
| `GET /v1/projects/{id}/visibility/sources/{domain}/flow` | Read the way from the engines to the pages of a domain | key, browser | read-only or research | members | `get_visibility_source_flow` |
| `PUT /v1/projects/{id}/visibility/sources/{domain}/kind` | Say what kind of site a domain is | key, browser | research | members | `set_visibility_source_kind` |
| `GET /v1/projects/{id}/visibility/sources/{domain}/pages` | List the cited pages of a domain | key, browser | read-only or research | members | `list_visibility_cited_pages` |
| `GET /v1/projects/{id}/visibility/spend` | Read what a project spent in a month | key, browser | read-only or research | members | `get_visibility_spend` |
| `GET /v1/projects/{id}/visibility/statements` | List what the engines say of the brand again and again | key, browser | read-only or research | members | `list_visibility_statements` |
| `GET /v1/projects/{id}/visibility/status` | How the schedule of a project is doing. | key, browser | read-only or research | members | `get_visibility_status` |
| `GET /v1/projects/{id}/visibility/tone` | Read how answers speak of the brand | key, browser | read-only or research | members | `get_visibility_tone` |
| `GET /v1/projects/{id}/visibility/trend` | Read a measure over time | key, browser | read-only or research | members | `get_visibility_trend` |

## Site data

Daily search, visit and public social figures for your projects.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{projectId}/site-data/brand-terms` | Read the brand terms of a project | key, browser | read-only or research | members | `get_site_data_brand_terms` |
| `PUT /v1/projects/{projectId}/site-data/brand-terms` | Save the brand terms of a project | key, browser | none | owners | `save_site_data_brand_terms` |
| `PUT /v1/projects/{projectId}/site-data/connections/{pluginId}` | Connect a property of a source to a project | key, browser | none | owners | `connect_site_data` |
| `DELETE /v1/projects/{projectId}/site-data/connections/{pluginId}` | Disconnect a source from a project | key, browser | none | owners | `disconnect_site_data` |
| `POST /v1/projects/{projectId}/site-data/imports` | Read days of a source again | key, browser | none | owners | `start_site_data_import` |
| `GET /v1/projects/{projectId}/site-data/index` | List the index states of pages | key, browser | read-only or research | members | `list_index_states` |
| `POST /v1/projects/{projectId}/site-data/index/inspections` | Check pages in the index | key, browser | research | members | `inspect_pages` |
| `GET /v1/projects/{projectId}/site-data/search` | Read the search performance of a project | key, browser | read-only or research | members | `list_search_performance` |
| `GET /v1/projects/{projectId}/site-data/search/movers` | List what won or lost clicks | key, browser | read-only or research | members | `list_search_movers` |
| `GET /v1/projects/{projectId}/site-data/search/opportunities` | List what to do next | key, browser | read-only or research | members | `list_search_opportunities` |
| `POST /v1/projects/{projectId}/site-data/search/opportunities/send` | Send rows of the opportunities | key, browser | research | members | `send_search_opportunities` |
| `GET /v1/projects/{projectId}/site-data/social` | Read the social accounts, daily followers, post activity, latest post metrics and brand comparisons for a project. Filter by network or account and rank posts by engagement or views. | key, browser | read-only or research | members | `get_social_report` |
| `POST /v1/projects/{projectId}/site-data/social` | Track a public profile for the project or a named competitor. Starts paid daily reads within the workspace limit. | key, browser | research | owners | `add_social_account` |
| `POST /v1/projects/{projectId}/site-data/social/budget` | Set the workspace daily spending limit for public profile reads in US cents. Zero pauses collection. | key, browser | none | owners | none |
| `POST /v1/projects/{projectId}/site-data/social/discover` | Find candidate social profiles on a public website without starting tracking. | key, browser | research | owners | `discover_social_accounts` |
| `POST /v1/projects/{projectId}/site-data/social/refresh-due` | Read project accounts that have not had an attempt today | key, browser | none | owners | `refresh_due_social_accounts` |
| `POST /v1/projects/{projectId}/site-data/social/{profileId}` | Edit a social profile or its competitor. Saving reactivates a paused account. A different handle has its own history. | key, browser | research | owners | `update_social_account` |
| `POST /v1/projects/{projectId}/site-data/social/{profileId}/refresh` | Request new public figures for this account, at most once an hour and within the daily spending limit. | key, browser | research | owners | `refresh_social_account` |
| `POST /v1/projects/{projectId}/site-data/social/{profileId}/remove` | Stop reading a social account and hide it in reports. Adding it again restores its history. | key, browser | research | owners | `remove_social_account` |
| `GET /v1/projects/{projectId}/site-data/sources` | The sources of a project, by plugin | key, browser | read-only or research | members | `list_site_data_sources` |
| `GET /v1/projects/{projectId}/site-data/sources/{pluginId}/properties` | The properties the account of a source can read | key, browser | none | members | none |
| `GET /v1/projects/{projectId}/site-data/status` | Read how far each source of a project read | key, browser | read-only or research | members | `get_site_data_status` |
| `GET /v1/projects/{projectId}/site-data/visits` | Read the visits of a project | key, browser | read-only or research | members | `list_visits` |
| `GET /v1/projects/{projectId}/site-data/visits/answer-engines` | Read the visits from answer engines | key, browser | read-only or research | members | `list_answer_engine_visits` |

## Submissions

Lists, registries, directories and launch sites for a product: the entry is prepared from its profile, and a person approves and sends it.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/destination-proposals` | List the destinations this workspace proposed for the catalog | key, browser | none | members | `list_destination_proposals` |
| `POST /v1/destination-proposals` | Propose a destination for the catalog | key, browser | none | members | `propose_destination` |
| `DELETE /v1/destination-proposals/{id}` | Remove a proposed destination | key, browser | none | members | `remove_destination_proposal` |
| `GET /v1/destinations` | Search the destination catalog | key, browser | none | members | `search_destinations` |
| `GET /v1/destinations/lookup` | Read one destination with its full playbook | key, browser | none | members | `get_destination` |
| `GET /v1/github-connection` | Read which GitHub account sends this workspace's approved entries | key, browser | none | members | `get_github_connection` |
| `PUT /v1/github-connection` | Connect a GitHub account with a classic token | key, browser | none | owners | none |
| `DELETE /v1/github-connection` | Forget the connected GitHub account | key, browser | none | owners | `disconnect_github` |
| `GET /v1/projects/{id}/destination-candidates` | List cited sites the catalog has no playbook for | key, browser | none | members | `list_destination_candidates` |
| `GET /v1/projects/{id}/destination-candidates/found` | List the destinations found on the weekly look | key, browser | none | members | `list_found_destinations` |
| `GET /v1/projects/{id}/destination-candidates/lists` | List GitHub lists that prepared lists link to | key, browser | none | members | `list_linked_lists` |
| `GET /v1/projects/{id}/destination-recommendations` | Rank destinations for the product profile | key, browser | none | members | `recommend_destinations` |
| `POST /v1/projects/{id}/journalists` | Find the journalists of news articles | key, browser | none | members | `find_journalists` |
| `GET /v1/projects/{id}/local-listings` | Show the business on local directories | key, browser | none | members | `get_local_listings` |
| `POST /v1/projects/{id}/local-listings` | Add a local listing of the business | key, browser | none | members | `add_local_listing` |
| `PUT /v1/projects/{id}/local-listings/business` | Save the business details for local directories | key, browser | none | members | `save_business_details` |
| `POST /v1/projects/{id}/local-listings/check` | Check the local listings of the business | key, browser | none | members | `check_local_listings` |
| `DELETE /v1/projects/{id}/local-listings/{listingId}` | Stop following a local listing | key, browser | none | members | `remove_local_listing` |
| `GET /v1/projects/{id}/press-releases` | List press releases | key, browser | none | members | `list_press_releases` |
| `POST /v1/projects/{id}/press-releases` | Start a press release | key, browser | none | members | `create_press_release` |
| `GET /v1/projects/{id}/press-releases/{releaseId}` | Read a press release and its checks | key, browser | none | members | `get_press_release` |
| `PATCH /v1/projects/{id}/press-releases/{releaseId}` | Change a press release | key, browser | none | members | `update_press_release` |
| `POST /v1/projects/{id}/press-releases/{releaseId}/approve` | Approve the exact release that was read | key, browser | none | members | `approve_press_release` |
| `POST /v1/projects/{id}/press-releases/{releaseId}/archive` | Archive a press release | key, browser | none | members | `archive_press_release` |
| `GET /v1/projects/{id}/press-releases/{releaseId}/distribution` | Show where a press release goes | key, browser | none | members | `get_press_distribution` |
| `GET /v1/projects/{id}/press-releases/{releaseId}/export` | Export a press release as Markdown, HTML or plain text | key, browser | none | members | `export_press_release` |
| `POST /v1/projects/{id}/press-releases/{releaseId}/pickups` | Follow a page where a press release went live | key, browser | none | members | `add_press_pickup` |
| `POST /v1/projects/{id}/press-releases/{releaseId}/pickups/check` | Check the pages where a press release went live | key, browser | none | members | `check_press_pickups` |
| `DELETE /v1/projects/{id}/press-releases/{releaseId}/pickups/{pickupId}` | Stop following a page where a press release went live | key, browser | none | members | `remove_press_pickup` |
| `POST /v1/projects/{id}/press-releases/{releaseId}/restore` | Restore an archived press release | key, browser | none | members | `restore_press_release` |
| `GET /v1/projects/{id}/profile` | Read the product profile that submissions are built from | key, browser | none | members | `get_product_profile` |
| `PUT /v1/projects/{id}/profile` | Create or replace the product profile | key, browser | none | members | `save_product_profile` |
| `POST /v1/projects/{id}/profile/facts` | Read public facts about the product's GitHub repository | key, browser | none | members | `refresh_repository_facts` |
| `GET /v1/projects/{id}/submission-campaign` | Read the product's campaign, its targets and the entries due now | key, browser | none | members | `get_submission_campaign` |
| `PUT /v1/projects/{id}/submission-campaign` | Create or replace the product's campaign | key, browser | none | members | `save_submission_campaign` |
| `POST /v1/projects/{id}/submission-campaign/approve-all` | Approve every proposed target of the campaign | key, browser | none | members | `approve_campaign_targets` |
| `POST /v1/projects/{id}/submission-campaign/copies` | Copy the product's campaign to other projects | key, browser | none | members | `copy_submission_campaign` |
| `POST /v1/projects/{id}/submission-campaign/targets` | Approve or drop one campaign target | key, browser | none | members | `decide_campaign_target` |
| `GET /v1/projects/{id}/submissions` | List prepared and sent submissions | key, browser | none | members | `list_submissions` |
| `POST /v1/projects/{id}/submissions` | Prepare an entry for one destination | key, browser | none | members | `prepare_submission` |
| `GET /v1/projects/{id}/submissions/badge` | Say whether the product's public listing badge is on | key, browser | none | members | `get_listing_badge` |
| `POST /v1/projects/{id}/submissions/badge` | Turn on the public listing badge, or replace its address | key, browser | none | members | `enable_listing_badge` |
| `DELETE /v1/projects/{id}/submissions/badge` | Turn off the public listing badge at once | key, browser | none | members | `disable_listing_badge` |
| `GET /v1/projects/{id}/submissions/campaign/authority` | Follow the product site since the campaign started | key, browser | none | members | `get_campaign_authority` |
| `GET /v1/projects/{id}/submissions/readiness` | Check the product site before submitting | key, browser | none | members | `get_submission_readiness` |
| `GET /v1/projects/{id}/submissions/report` | List every entry for a results report, oldest first | key, browser | none | members | `get_submission_report` |
| `GET /v1/projects/{id}/submissions/report/share` | Say whether a read-only link to the report is live, and until when | key, browser | none | members | `get_submission_report_share` |
| `POST /v1/projects/{id}/submissions/report/share` | Issue a read-only link to the results report | key, browser | none | members | `share_submission_report` |
| `DELETE /v1/projects/{id}/submissions/report/share` | Stop the read-only link to the report at once | key, browser | none | members | `revoke_submission_report_share` |
| `GET /v1/projects/{id}/submissions/summary` | Count submissions by stage | key, browser | none | members | `get_submission_summary` |
| `GET /v1/projects/{id}/submissions/{submissionId}` | Read one submission with its latest events | key, browser | none | members | `get_submission` |
| `PATCH /v1/projects/{id}/submissions/{submissionId}` | Choose the section or rewrite the entry of a draft | key, browser | none | members | `update_submission_draft` |
| `POST /v1/projects/{id}/submissions/{submissionId}/approve` | Approve the exact version a person reviewed | key, browser | none | members | `approve_submission` |
| `POST /v1/projects/{id}/submissions/{submissionId}/check` | Check where a sent entry stands on GitHub, on the MCP registry or on a listing page | key, browser | none | members | `check_submission` |
| `GET /v1/projects/{id}/submissions/{submissionId}/handoff` | Read what an agent needs to send an approved entry | key, browser | none | members | `get_submission_handoff` |
| `POST /v1/projects/{id}/submissions/{submissionId}/link-back` | Read the product's own page for the badge or link back a destination wants | key, browser | none | members | `check_submission_link_back` |
| `PUT /v1/projects/{id}/submissions/{submissionId}/plan` | Keep which plan of the destination the person picked | key, browser | none | members | `choose_submission_plan` |
| `POST /v1/projects/{id}/submissions/{submissionId}/refresh` | Prepare a draft again against the destination as it is now | key, browser | none | members | `refresh_submission` |
| `GET /v1/projects/{id}/submissions/{submissionId}/replacements` | Suggest destinations in place of a removed or declined entry | key, browser | none | members | `list_submission_replacements` |
| `POST /v1/projects/{id}/submissions/{submissionId}/result` | Record where an approved submission was sent | key, browser | none | members | `record_submission_result` |
| `POST /v1/projects/{id}/submissions/{submissionId}/send` | Send an approved entry with the workspace's GitHub account | key, browser | none | members | none |
| `POST /v1/projects/{id}/submissions/{submissionId}/skip` | Skip a draft submission | key, browser | none | members | `skip_submission` |
| `POST /v1/projects/{id}/submissions/{submissionId}/summary-suggestion` | Ask the workspace's writing model for a summary that fits the destination | key, browser | none | members | `suggest_submission_summary` |
| `POST /v1/projects/{id}/submissions/{submissionId}/withdraw` | Withdraw a submission that was not sent | key, browser | none | members | `withdraw_submission` |
| `GET /v1/shared/listing-badges/{badgeId}` | Read the live listings behind a public listing badge | none | none | anyone | none |
| `GET /v1/shared/listing-badges/{badgeId}/badge.svg` | Draw the public listing badge | none | none | anyone | none |
| `GET /v1/shared/submission-reports/{projectId}` | Read a submissions report with its current share token | link | none | members | none |
| `GET /v1/submissions/overview` | Read one report for all the projects | key, browser | none | members | `get_submissions_overview` |

## Templates

Keeps the texts of e-mails and letters: their drafts, their versions and who approved them.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/templates` | List the templates of a project | key, browser | read-only or research | members | `list_templates` |
| `POST /v1/projects/{id}/templates` | Make an empty template | key, browser | research | members | `create_template` |
| `POST /v1/projects/{id}/templates/archive` | Take templates out of the list | key, browser | research | members | `archive_templates` |
| `POST /v1/projects/{id}/templates/copy-from` | Copy templates of another project into this one | key, browser | research | members | `copy_templates_from_project` |
| `GET /v1/projects/{id}/templates/fields` | List the fields a text may name | key, browser | read-only or research | members | `list_template_fields` |
| `POST /v1/projects/{id}/templates/restore` | Bring archived templates back into the list | key, browser | research | members | `restore_templates` |
| `GET /v1/projects/{id}/templates/{templateId}` | Read one template | key, browser | read-only or research | members | `get_template` |
| `PATCH /v1/projects/{id}/templates/{templateId}` | Rename a template or change its description, goal or main language | key, browser | research | members | `update_template` |
| `DELETE /v1/projects/{id}/templates/{templateId}` | Delete a template with its drafts | key, browser | research | members | `delete_template` |
| `GET /v1/projects/{id}/templates/{templateId}/approval` | Read what waits for approval in a template | key, browser | read-only or research | members | `read_template_for_approval` |
| `POST /v1/projects/{id}/templates/{templateId}/approve` | Approve the versions of a template that were read | key, browser | research | members | `approve_template` |
| `POST /v1/projects/{id}/templates/{templateId}/copy` | Copy a template in its project | key, browser | research | members | `copy_template` |
| `POST /v1/projects/{id}/templates/{templateId}/stop-asking` | Ask no more for approval of saved versions | key, browser | research | members | `stop_asking_for_template_approval` |
| `GET /v1/projects/{id}/templates/{templateId}/texts/{language}` | Read the text of a template in one language | key, browser | read-only or research | members | `get_template_text` |
| `PUT /v1/projects/{id}/templates/{templateId}/texts/{language}` | Save the text of a template in one language | key, browser | research | members | `save_template_text` |
| `DELETE /v1/projects/{id}/templates/{templateId}/texts/{language}` | Discard the draft of a template in one language | key, browser | research | members | `discard_template_text` |
| `POST /v1/projects/{id}/templates/{templateId}/texts/{language}/check` | Check the text of a template in one language | key, browser | read-only or research | members | `check_template_text` |
| `POST /v1/projects/{id}/templates/{templateId}/texts/{language}/try-links` | Try the links of a template in one language | key, browser | research | members | `try_template_links` |
| `GET /v1/projects/{id}/templates/{templateId}/versions` | List the saved versions of a template | key, browser | read-only or research | members | `list_template_versions` |
| `POST /v1/projects/{id}/templates/{templateId}/versions` | Save the drafts of a template as versions | key, browser | research | members | `save_template_version` |
| `GET /v1/projects/{id}/templates/{templateId}/versions/{versionId}` | Read a saved version with its words | key, browser | read-only or research | members | `get_template_version` |
| `GET /v1/projects/{id}/templates/{templateId}/versions/{versionId}/compare` | Compare a version of a template with an older one | key, browser | read-only or research | members | `compare_template_versions` |
| `POST /v1/projects/{id}/templates/{templateId}/versions/{versionId}/reuse` | Write the words of a version into the draft again | key, browser | research | members | `reuse_template_version` |
| `POST /v1/projects/{id}/templates/{templateId}/versions/{versionId}/withdraw` | Stop using an approved version | key, browser | research | members | `withdraw_template_approval` |
| `POST /v1/templates/remove-old-versions` | Remove the old versions that nobody approved | key, browser | research | members | `remove_old_template_versions` |
| `GET /v1/templates/room` | Read how much room the texts and their saved versions take | key, browser | read-only or research | members | `read_template_room` |

## Toolbox

Finds, prices and runs tools for marketing, sales, people and search work, with the workspace's own keys or none.

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/toolbox/budget` | Read the budget of tools | key, browser | read-only or research | members | `get_tool_budget` |
| `PUT /v1/toolbox/budget` | Set the budget of tools | key, browser | none | owners | `set_tool_budget` |
| `GET /v1/toolbox/connections` | List the connections to services | key, browser | read-only or research | members | `list_tool_connections` |
| `GET /v1/toolbox/connections/{service}` | Read the connection to a service | key, browser | read-only or research | members | `get_tool_connection` |
| `PUT /v1/toolbox/connections/{service}` | Connect a service | key, browser | none | owners | `set_tool_connection` |
| `DELETE /v1/toolbox/connections/{service}` | Remove the connection to a service | key, browser | none | owners | `remove_tool_connection` |
| `POST /v1/toolbox/connections/{service}/check` | Check the connection to a service | key, browser | research | members | `check_tool_connection` |
| `GET /v1/toolbox/jobs` | Find jobs | key, browser | read-only or research | members | `find_jobs` |
| `GET /v1/toolbox/jobs/{id}` | Read one job | key, browser | read-only or research | members | `describe_job` |
| `POST /v1/toolbox/jobs/{id}/runs` | Run a job | key, browser | research | members | `run_job` |
| `GET /v1/toolbox/own-tools` | List the services of the workspace | key, browser | read-only or research | members | `list_own_tools` |
| `PUT /v1/toolbox/own-tools/{service}` | Describe a service of the workspace | key, browser | none | owners | `set_own_tools` |
| `DELETE /v1/toolbox/own-tools/{service}` | Take away a service of the workspace | key, browser | none | owners | `remove_own_tools` |
| `POST /v1/toolbox/own-tools/{service}/draft` | Draft the files of a service from its OpenAPI document | key, browser | none | owners | `draft_own_tools` |
| `GET /v1/toolbox/people-search` | Read the switch of people search | key, browser | read-only or research | members | `get_people_search` |
| `PUT /v1/toolbox/people-search` | Turn people search on or off | key, browser | none | owners | `set_people_search` |
| `GET /v1/toolbox/recipe-runs` | List the runs of recipes | key, browser | read-only or research | members | `list_recipe_runs` |
| `GET /v1/toolbox/recipe-runs/{id}` | Read one run of a recipe | key, browser | read-only or research | members | `get_recipe_run` |
| `GET /v1/toolbox/recipes` | List the recipes | key, browser | read-only or research | members | `list_recipes` |
| `GET /v1/toolbox/recipes/{id}` | Read one recipe | key, browser | read-only or research | members | `describe_recipe` |
| `POST /v1/toolbox/recipes/{id}/plan` | Plan a recipe | key, browser | read-only or research | members | `plan_recipe` |
| `POST /v1/toolbox/recipes/{id}/runs` | Run a recipe | key, browser | research | members | `run_recipe` |
| `GET /v1/toolbox/runs` | List the runs of tools | key, browser | read-only or research | members | `list_tool_runs` |
| `GET /v1/toolbox/runs/{id}` | Read one run of a tool | key, browser | read-only or research | members | `get_tool_run` |
| `GET /v1/toolbox/runs/{id}/file` | Download the result of a run | key, browser | read-only or research | members | none |
| `GET /v1/toolbox/tools` | Find tools | key, browser | read-only or research | members | `find_tools` |
| `GET /v1/toolbox/tools/{id}` | Read one tool | key, browser | read-only or research | members | `describe_tool` |
| `POST /v1/toolbox/tools/{id}/price` | Price a run of a tool | key, browser | read-only or research | members | `price_tool` |
| `POST /v1/toolbox/tools/{id}/runs` | Run a tool | key, browser | research | members | `run_tool` |

## Plans

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/actions` | List prioritized project recommendations | key, browser | read-only or research | members | `list_actions` |
| `PATCH /v1/projects/{id}/actions/{actionId}` | Record a decision or attach a verification run | key, browser | none | members | `update_action` |
| `GET /v1/projects/{id}/alert-rules` | List enabled and paused project rules | key, browser | none | members | `list_alert_rules` |
| `POST /v1/projects/{id}/alert-rules` | Opt into future qualifying checks for a trigger and sink | key, browser | none | members | `create_alert_rule` |
| `POST /v1/projects/{id}/alert-rules/{ruleId}/state` | Enable or pause a project rule | key, browser | none | members | `set_alert_rule_state` |
| `GET /v1/projects/{id}/alert-sinks` | List alert destinations granted to the tenant | key, browser | none | members | `list_alert_sinks` |
| `GET /v1/projects/{id}/alerts` | Read project alerts and their source run identifiers | key, browser | none | members | `list_research_alerts` |
| `POST /v1/projects/{id}/alerts/{alertId}/read` | Mark an alert read for the project | key, browser | none | members | `mark_research_alert_read` |
| `POST /v1/projects/{id}/alerts/{alertId}/retry` | Retry a failed delivery using the same event identifier | key, browser | none | members | `retry_alert_delivery` |
| `GET /v1/projects/{id}/briefs` | Retrieve project briefs for planning and handoff | key, browser | read-only or research | members | `list_briefs` |
| `POST /v1/projects/{id}/briefs` | Save an evidence-linked brief from a completed run | key, browser | research | members | `create_brief` |
| `GET /v1/projects/{id}/packs` | List available packs and project compatibility | key, browser | read-only or research | members | `list_research_packs` |
| `GET /v1/projects/{id}/packs/{packId}` | Preview resolved input, connection status and existing checks | key, browser | read-only or research | members | `preview_research_pack` |
| `POST /v1/projects/{id}/packs/{packId}/apply` | Save missing watch checks without running a measurement | key, browser | none | members | `apply_research_pack` |
| `GET /v1/projects/{id}/runs/{runId}/observations/{index}/rank-watch` | Prepare a rank watch | key, browser | read-only or research | members | `prepare_keyword_rank_watch` |
| `POST /v1/projects/{id}/runs/{runId}/observations/{index}/rank-watch` | Save a rank watch | key, browser | none | members | `save_keyword_rank_watch` |

## Runs

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/runs` | List research runs | key, browser | read-only or research | members | `list_runs` |
| `POST /v1/projects/{id}/runs` | Queue a research operation | key, browser | research | members | `run_research` |
| `POST /v1/projects/{id}/runs/price` | Price a research run | key, browser | read-only or research | members | `price_research` |
| `GET /v1/projects/{id}/runs/{runId}` | Read a research run | key, browser | read-only or research | members | `get_run` |
| `GET /v1/projects/{id}/runs/{runId}/compare/{baselineId}` | Compare two completed measurements | key, browser | read-only or research | members | `compare_runs` |

## Schedules

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/schedules` | List schedules | key, browser | none | members | `list_schedules` |
| `POST /v1/projects/{id}/schedules` | Schedule a research operation | key, browser | none | members | `create_schedule` |
| `PATCH /v1/projects/{id}/schedules/{scheduleId}` | Pause or resume a schedule | key, browser | none | members | `update_schedule` |

## Watchlist

| Operation | What it does | Credential | Key | For | Tool |
| --- | --- | --- | --- | --- | --- |
| `GET /v1/projects/{id}/watchlist` | List the watchlist | key, browser | read-only or research | members | `list_watchlist` |
| `POST /v1/projects/{id}/watchlist` | Save a check to the watchlist | key, browser | none | members | `save_watch` |
| `POST /v1/projects/{id}/watchlist/{itemId}/runs` | Run a saved check | key, browser | research | members | `run_watch` |
| `POST /v1/projects/{id}/watchlist/{itemId}/schedules` | Schedule a saved check | key, browser | none | members | `schedule_watch` |
