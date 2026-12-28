---
title: Start without an account
description: Work in Pinler for seven days before you sign up, and keep the work when you do.
---

You can start working in Pinler without an account. Pinler opens a workspace of your own at once, and you sign up
when you want to keep it.

1. On [pinler.com](https://pinler.com), write what you want to find out and choose **Start**. On the sign-in page of a
   workspace, the same is **Start without an account**.
2. Wait a moment while your browser solves a short calculation. It keeps programs from opening workspaces in bulk.
3. The workspace opens. A line at the top says how long it is kept, with the buttons **Sign up** and **Sign in**.

If you still have a workspace open in this browser, Pinler brings you back to it and opens no second one.

## What you can do

A workspace without an account works like any other, with these limits:

| What | Limit | Beyond it you read |
| --- | --- | --- |
| How long it lasts | 7 days | the workspace and everything in it are deleted |
| Projects | 3 | "Sign up to create more than 3 projects." |
| Research runs | 10 | "Sign up to start more than 10 research runs." |
| Pages in one site audit | 10 | "Sign up to audit more than 10 pages." |

The runs cost nothing: a site audit and an answer you paste in need no provider. These things need an account, and
Pinler says so with a sentence that starts with "Sign up to":

- connecting a provider or a website you publish to, and sending articles to a webhook
- repeating research on a schedule
- inviting people, or joining another workspace
- sharing a report outside the workspace, or publishing a listing badge

## Keep your work

Sign up or sign in in the same browser, with any method the workspace offers. Your projects and everything in them
move into the workspace of your account. This also works when you had an account before.

Pinler finds your work by the session of this browser. In another browser, or after you delete its cookies, the work
cannot be reached any more. Nothing is kept for a visitor who does not sign in within the seven days.

## When it does not open

| You read | What to do |
| --- | --- |
| "Too many new workspaces from this network. Sign in, or try again later." | One network opens at most 3 workspaces an hour and 10 a day. Sign in, or wait. |
| "New workspaces are paused for today. Sign in, or try again tomorrow." | The installation reached its number of new workspaces for the day. |
| "This start link expired. Start again from the home page." | The calculation is good for five minutes. Start again. |

An installation can turn this way in off. Its sign-in page then has no **Start without an account**.

## Settings of a self-hosted server

Starting without an account is on wherever people can [sign in with an account](./workspace-sign-in.md): the server
has `PINLER_AUTH_SECRET` and at least one sign-in method. Set these where the API runs:

| Setting | Purpose |
| --- | --- |
| `PINLER_ANONYMOUS_START` | `false`: nobody starts without an account. The default is `true`. |
| `PINLER_ANONYMOUS_DAILY_LIMIT` | How many workspaces without an account a day allows in all, from 0 to 100000. The default is 200. |
| `PINLER_ANONYMOUS_PROOF_BITS` | How hard the calculation is, from 1 to 24. Each step doubles the work. The default is 16. |
