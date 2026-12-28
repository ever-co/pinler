---
title: Draft and send a pitch
description: Find who runs a shortlisted page, write a short e-mail asking for the mention, check it, approve its exact text and send it from your own mail app.
---
Marie shortlisted "The 9 best salon booking apps", a page that answer engines cite and that leaves her product out. In **Pitches** she prepares a pitch for it. Pinler reads the page and its site's contact page and lists what they show: the author's name, `editor@` from a mail link, a contact page. She sends the pitch to the editor's address, writes three short paragraphs that quote the page and link her product, and Pinler checks them. Once no check is left to fix, she approves the exact text, opens it in her mail app already filled in, sends it and marks it as sent. Pinler never sends a pitch and never sees her mailbox.

Open a project, choose **Mentions**, then go to **Pitches**, below **Prospects**.

## Say who the pitches are from

**Sender** holds the lines that end every pitch: your name, your company, a postal address and an opt-out line. The opt-out line starts with Pinler's suggestion, "If you would rather not hear from me about this, reply and I will not write again.", and you can change it. A pitch cannot be approved until it says who it is from. A missing postal address or opt-out line is a warning only, because some laws on commercial e-mail ask for them.

Saving the sender puts the new footer on every draft or approved pitch. An approved pitch goes back to draft and needs approving again, and the message after saving says how many changed.

## Prepare a pitch

**New pitch** lists the prospects you [shortlisted](mention-prospects.md#read-shortlist-or-skip). Choose one and **Prepare a pitch**. Pinler reads the page once and keeps its text, so every quote in the pitch can be checked against it. A prospect has one open pitch at a time: preparing it again opens the one you already have, and reads the page again when it could not be read the first time. A site also gets one pitch at a time: while a pitch for one of its pages is in draft or approved, preparing one for another of its pages is refused with the pitch to send or skip first.

The pitch starts with:

- **Kind of request**, chosen from why the page was found: **Turn a mention into a link** when the page names you without a link, **Add to a list** for a ranked list, **Update a page answers cite** for a page answers cite, and **Suggest a resource** otherwise. You can change it.
- **Send to**, an address the page itself shows when Pinler already found one, and **Greeting name**, the name shown next to it.
- **Your page to propose**, the product website from the product profile, or the project's domain. Only a page of your own sites is accepted.

## Find the contacts

**Find contacts** reads the page and, when it links one, a contact page on the same site: two pages at most, on that site only. It lists what they show publicly, each with the page it came from:

- **E-mail**: addresses from mail links and from the page text.
- **Author** and **Author page**: the byline and structured data of the page.
- **Contact page**: the page Pinler also read.

An address such as `editor@`, `info@` or `press@` is marked **Shared mailbox**: a team reads it. Pinler never guesses an address and never checks one with an outside service. **Send to this address** saves an address as the recipient. **Read again** reads both pages again.

## Write the pitch

Write the **Subject** and the **Message**, then **Save the pitch**. Pinler adds the footer from **Sender** and never a line saying how the pitch was written. **The page as Pinler read it** shows the text the quotes are checked against.

You can also let your own agent write it through the API or MCP, or choose **Write it for me** when the workspace has a [writing model](providers.md) connected with your own key. Pinler then writes the subject and message from the page as read and your product profile, which must be saved first. It spends tokens on that account, replaces the current subject and message, and the panel shows when it starts, when it is done, and why when it fails. It is offered until the pitch is approved: an approved pitch is never written over, and approving or skipping a pitch before writing starts drops the write.

When two people save the same pitch at once, the second save is refused and the pitch shows the latest version: make your edits again.

## Checks

Every saved version is checked. Checks marked **To fix** hold the approval:

- the subject or the message is empty,
- a quote of four words or more is not on the page word for word, or the page could not be read when the pitch was prepared (prepare it again to read the page once more),
- the message links none of your pages,
- the message offers money for the link, the mention or the placement, names an amount or a fee for it, or proposes a sponsored post,
- the sender has no name, or the pitch has no footer yet (save the sender again to add it).

Checks marked **Worth a look** are shown and left to you: no address to send to, a figure that neither your product profile nor the page gives, more than 180 words, a link to a third site, no postal address, no opt-out line, and one person's address on a British or Canadian site, where e-mail to one person needs more care.

## Approve and send it yourself

**Approve the pitch** approves exactly the saved version, once no check is left to fix. It stays unavailable while you have unsaved edits. Changing the recipient, the subject, the message, the footer or your page afterwards drops the approval. A pitch whose prospect left the shortlist, or whose site you blocked, cannot be approved, opened to send, written or marked as sent: shortlist the prospect again or unblock the site, or skip the pitch. Skipping a prospect, blocking its site or leaving it out by your targeting skips its open pitch with the same reason.

With two or more drafts ready, **Approve several** under Show lists each one with its full text, footer and checks. Tick the ones you read and approve them together: each is approved exactly as shown, and one that changed since stays a draft with the reason.

The approved pitch shows its recipient, subject and full text with the footer:

- **Open in mail app** opens a new e-mail already filled in. It shows when the pitch has an address and the whole text fits in one mail link, about 1,800 characters.
- **Copy text** copies the subject, a blank line and the text, for a long pitch or a site's contact form.

Send it, then **Mark as sent** with how you sent it: from your mail app, pasted into another tool, or by your agent, and a note if you like. **Skip** closes a draft or approved pitch with a short reason. Under **Show**, sent and skipped pitches keep what went out or the draft that was set aside, and a new pitch can be prepared for the prospect later.

## Use the API and MCP

An agent reads the contacts of a prospect with `list_prospect_contacts` and reads them again with `refresh_prospect_contacts`. `get_outreach_sender` and `save_outreach_sender` read and save the sender. `prepare_pitch` starts a pitch for a shortlisted prospect, `list_pitches` lists them by state or prospect, and `get_pitch` reads one with its checks, its content hash and the page text to quote from. `update_pitch` changes the kind, the recipient, the greeting name, the proposed page, the subject or the message, sending the `revision` read. `submit_pitch_draft` hands over a subject and message the agent wrote, and `write_pitch` asks Pinler to write it with a connected writing model. A **Draft ready** rule under **Alerts** tells you when either one lands, so an agent can draft while you are away. `approve_pitch` approves the version read by its content hash, only on the person's yes to that text, and `approve_pitches` does the same for several pitches at once, skipping with the reason any that changed or still has a blocking check. `get_pitch_handoff` returns the recipient, subject, text, content hash and mail link to send, `record_pitch_sent` records how it was sent, naming the content hash of the hand-off that went out, and `skip_pitch` closes it with a reason.

The API routes are `GET /v1/projects/{id}/prospects/{prospectId}/contacts`, `POST /v1/projects/{id}/prospects/{prospectId}/contacts/refresh`, `GET` and `PUT /v1/projects/{id}/outreach/sender`, `GET` and `POST /v1/projects/{id}/pitches`, `GET` and `PATCH /v1/projects/{id}/pitches/{pitchId}`, `POST /v1/projects/{id}/pitches/{pitchId}/draft`, `POST /v1/projects/{id}/pitches/{pitchId}/write`, `POST /v1/projects/{id}/pitches/{pitchId}/approve`, `POST /v1/projects/{id}/pitches/approve`, `GET /v1/projects/{id}/pitches/{pitchId}/handoff`, `POST /v1/projects/{id}/pitches/{pitchId}/sent` and `POST /v1/projects/{id}/pitches/{pitchId}/skip`. See [Use the API and MCP](api-and-mcp.md).
