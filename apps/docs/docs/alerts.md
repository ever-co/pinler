---
title: Get alerts
description: Choose what Pinler tells you about a project, read it in the project inbox and send it to a chat, a channel or by mail.
---

An alert tells you that something happened in a project: a check failed, a position moved, a listing disappeared, a
draft waits for you. You choose the kinds you want, one rule each. Without a rule nothing is reported.

## Turn an alert on

1. Open the project and choose **Alerts**.
2. Under **Alert rules**, choose the **Alert condition**. Pinler says below what raises it.
3. Under **Deliver to**, keep **Project inbox**, or choose another destination your operator set up.
4. Choose **Enable rule**.

The rule now stands in the list below. **Pause** stops new alerts of this kind, **Resume** starts them again. For the
same alert in two places, make two rules.

## What you can hear about

| Alert condition | When it comes |
| --- | --- |
| **Failed check** | A research run failed, whether you or a schedule started it. |
| **Organic rank change** | A keyword stands at another position than in the run before. |
| **Listing removed** | A check of a listed entry finds the product gone: a registry deleted the server, or the page of a directory now answers "not found". |
| **Weekly submissions summary** | Once a week, when entries changed state: sent, waiting on you, accepted, listed, declined or removed. |
| **Reply needs you** | An agent recorded a reply that names a price, offers a paid placement, asks for a link back or offers a guest post. |
| **Draft ready** | An agent handed over a pitch, a follow-up or an answer, or Pinler finished writing one, and someone else wrote that draft last. |
| **Mention live** | The daily read of an agreed thread's page finds the product named there. |
| **Mention removed** | The daily read of a live mention's page finds the product gone, or the page answers "not found". |

Every alert links to the run that shows what happened, a rank change also to the earlier run. The two about listings
open **Submissions**, and the last four open **Mentions**, where you act on them.

Some of them stay quiet on purpose:

- A **rank change** needs two completed runs of the same series with different observation times and two measured
  positions. A missing position, a repeated receipt of the supplier, or another locale or device leaves the change
  unknown, and nothing is raised.
- The first **weekly summary** arrives within minutes of enabling the rule and covers the past seven days. Each later
  one covers the time since the one before. A week without changes sends nothing.
- A reply you paste yourself raises no **Reply needs you**, since you have read it.
- An agent that saves its own draft again raises no second **Draft ready**. You hear once per hand-over.
- A page you check yourself with **Check the page** shows the result there and raises no alert.

## Read the inbox

Every alert stands in the **Project inbox**, the newest first, also when its rule sends it somewhere else. **Run
evidence** opens what was measured. **Mark read** marks it read for everybody in the project.

## Send alerts somewhere else

When your operator turned them on, **Deliver to** also offers **Telegram chat**, **Slack channel** or **Email**. Each
message says what happened and when, and links to the run or to the page where you act on it. The operator sets the
one chat, channel or list of addresses: everybody who reads it sees the alert.

A destination that refuses the message or cannot be reached is tried up to three times. Then the inbox shows the
delivery as failed, with **Retry delivery**. The alert itself is never lost: it stays in the inbox. A message can
arrive twice when the destination took it and its answer came too late.

On your own installation, see [Send alerts to Telegram, Slack or
email](./self-host.md#send-alerts-to-telegram-slack-or-email).

## From an agent or the API

| Tool | Route |
| --- | --- |
| `list_alert_sinks` | `GET /v1/projects/{id}/alert-sinks` |
| `list_alert_rules` | `GET /v1/projects/{id}/alert-rules` |
| `create_alert_rule` | `POST /v1/projects/{id}/alert-rules` |
| `set_alert_rule_state` | `POST /v1/projects/{id}/alert-rules/{ruleId}/state` |
| `list_research_alerts` | `GET /v1/projects/{id}/alerts` |
| `mark_research_alert_read` | `POST /v1/projects/{id}/alerts/{alertId}/read` |
| `retry_alert_delivery` | `POST /v1/projects/{id}/alerts/{alertId}/retry` |

See [Use the API and MCP](./api-and-mcp.md) for credentials. An integration key made in the app cannot reach alerts;
use the web app or a machine credential of the installation.
