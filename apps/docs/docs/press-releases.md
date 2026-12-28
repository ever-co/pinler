---
title: Write a press release
description: Draft an announcement with everything an editor expects, approve the exact text and copy it where you send it.
---

Choose **Press** in your project. Say what you announce (a launch, a new version, a milestone, a partnership, funding, an event or something else) and choose **Start a release**. The closing paragraph starts from the description in your product profile, and the press contact from the name saved under **Sender** in Mentions, when you have them.

Pinler sends nothing to a newsroom. It helps you get the text right and gives it back to you in the format you need.

## Write it

| Field | What it is for |
|---|---|
| City and release date | The date line every release opens with, such as "LYON, December 15, 2026" |
| Headline | What happened, in up to 120 characters. Outlets cut longer ones |
| Subheading | One more line under the headline, if you need it |
| Text | The announcement itself. Leave a blank line between paragraphs |
| Quotes | The words of a person, with their name and role |
| About the product or company | The paragraph that closes the release |
| Press contact | The name and e-mail address an editor can write to |
| Pages that confirm the news | One address per line. They help you and the editor, and stay out of the text |

A quote goes under **Quotes**, never in the text, so nobody has to guess who said it. Tick **The speaker agreed to be quoted with these words** once they did. Changing the words clears the tick.

## Fix what an editor would send back

Pinler checks the saved release. A line marked **To fix** holds the approval:

- a missing headline, city, date, text, closing paragraph or press contact
- a headline over 120 characters
- a quote in the text, without a speaker, or not confirmed by its speaker
- funding or a partnership without a page that confirms it

A line marked **Worth a look** is advice: a text outside 200 to 800 words, or a claim such as "the leading" with no page behind it.

## Approve and copy

**The release as it reads** shows the whole text as plain text, Markdown or HTML, to copy or download. **Approve the release** approves exactly that version. Any later change puts the release back to draft, so an approved release always is the text you read.

**Archive** puts a release away without deleting it. Show archived releases to restore one, with its approval if its text did not change. A project keeps at most 200 releases.

## Through an agent

An agent uses the same steps: `list_press_releases`, `create_press_release`, `get_press_release`, `update_press_release`, `approve_press_release`, `archive_press_release`, `restore_press_release` and `export_press_release`. It should ask you for the facts and the quotes, show you the whole text, and approve only after you agree. The approval takes the `contentHash` of the version you read, so a text that changed since is refused.
