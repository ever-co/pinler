---
title: What a mini-tool can do
description: Read and try the mini-tool of an article before you approve it, and know what its frame stops and what it does not.
---

A [mini-tool](./content-articles.md#add-a-mini-tool) is a small calculator, generator or checker inside an article. It is
code that runs in the browser of your readers, so a person looks at it before it goes out.

## Before you approve

An open article shows its mini-tool above **Approve**: its name, who wrote it, the tool running, and **Code of the tool**
with every character of it. An agent that asks for your approval in a conversation shows the name of the tool and how
many characters it has. To read the code, open the article.

Every change of a tool is a new version of the article and needs a new approval. **Earlier versions** brings an older
version back as the newest one, with its tool. It keeps an approval only when you approved exactly that text before and
no check is marked to fix today.

## What the frame stops

The published page holds the tool in a frame cut off from your site, whatever the code says:

- It cannot read the cookies, the storage or the pages of your site.
- It cannot fetch data or files. Pictures and fonts work only when the tool carries them itself.
- It cannot submit a form, open a popup or show an alert box.
- It cannot keep anything in the browser.

The page of the tool checks its frame first. When your site, or an editor on the way, drops the `sandbox` of the frame,
the page stays empty and nothing of the tool runs.

## What stays possible

**A script can move its own frame to another address and take along what a reader typed.** The page cannot forbid that.
The checks look for the usual ways to write it and hold the approval, but a script that hides it gets past them.

A script can also try to reach another browser directly with WebRTC. The page takes the usual way to do that away, and a
script that is out to do it can still find another.

So approve only a tool whose code you read or whose author you trust, and never let a tool ask readers for a password, a
card number or anything else they would not give away.
