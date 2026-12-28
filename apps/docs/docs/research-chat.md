---
title: Ask Ever SI
description: Read a project's research in a conversation, start a check from it, and connect a model for questions in your own words.
---

Ever SI answers questions about a project from what Pinler has stored: how visible the site is, what the last checks
found, what to do next. Every answer links to the page it comes from.

Open a project and choose **Ever SI**. The panel can stand on the left or on the right of the page, or fill it. A small
screen shows one of the two at a time. The address `/projects/<project-id>/si` opens a project with the panel.

## Ask without a model

Under **Project research** you choose a question that is ready. No model is needed:

| Question | What you get |
| --- | --- |
| **Summarize visibility** | How visible the project was in the last 30 days. |
| **Find buyer questions with citation gaps** | The questions whose answers cite a competing site and leave yours out, with a cited observation to open, and where a source list is missing or incomplete. |
| **Review recent site audits** | The four latest audits, with what they covered and found. |
| **Review the action plan** | The actions that come first. |
| **Show recent research** | The latest runs. Each offers a button that prepares a brief from it. |
| **Show saved checks**, **Find research briefs** | What you saved, ready to open. |

In the field below, **Find evidence** looks for a text, word by word, in the latest eight runs.

Opening the panel and reading from it never calls a paid supplier. Pinler checks your access again at every question.

## Start a check from the conversation

Choose **Start new research** to pick a provider and an operation in the panel. Enter the values and select
**Estimate run**. You see the units it reserves and what comparable runs cost before; **Edit inputs** changes the
request. **Confirm research run** sends exactly what you saw, and **Open research evidence** opens the run in the
project.

A saved check runs from the conversation as well, once you confirm that it may use credit at the provider.

## Ask in your own words

When the operator connected a model, select **Send my questions to the workspace model** and write your question. The
model gets that question and at most three questions you asked it before. It never sees your credentials or the
evidence: it only chooses which reading fits, and Pinler does the reading with your access. It can open the form for
new research. It cannot start a paid check, publish, or change a setting.

Without a model, the panel says **No workspace model configured**. Open **Set up a workspace model**, copy the workspace
reference and give it to your operator. The reference names the workspace and opens nothing by itself.

The panel also says **Company context is unavailable in this installation**: it reads the records of Pinler and nothing
else about your company.

## What is kept

The panel keeps up to 30 turns, in this browser and for this project only. Reading the page again or changing the
project clears the conversation.

## Connect a model on your own installation

Two settings of the web service say which model answers. The service speaks this [model chat
interface](https://docs.ollama.com/api/chat) with it. Restart the web service after a change.

| Setting | Purpose |
| --- | --- |
| `PINLER_CHAT_WORKSPACES` | A JSON object from the workspace reference that the panel shows to a model. For people who sign in with an account. |
| `PINLER_CHAT_MODELS` | A JSON object from the SHA-256 digest of a workspace access key, in small hex letters, to a model. For people who enter with a key. |

```json
{"<workspace-reference>":{"origin":"https://models.example.org","model":"your-installed-model"}}
```

- `origin` is an HTTPS address without a path. Plain HTTP works on the same machine only (`localhost`, `127.0.0.1`).
  In a container, `localhost` is the container itself.
- Each workspace needs its own entry. People who share a workspace share its model.
- An unknown reference or an entry Pinler cannot read leaves the ready questions and the evidence search working.
- A person who moves to another workspace gets that workspace's model.
