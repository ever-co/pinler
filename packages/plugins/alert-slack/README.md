# Slack alert sink

Posts each research alert to one Slack channel through an incoming webhook. The package has no third-party runtime dependencies.

Create a Slack app with incoming webhooks turned on, add a webhook for the channel that should receive alerts, and copy its URL. Set these variables on the API:

| Setting | Purpose |
| --- | --- |
| `PINLER_ALERT_SLACK_WEBHOOK_URL` | The incoming webhook URL. It contains a secret: keep it in the installation's secret store. |
| `PINLER_PUBLIC_URL` | The web workspace origin used for links. `PINLER_AUTH_URL` is used when only that one is set. |

List the module in `PINLER_ALERT_SINK_MODULES` and grant the sink ID `slack` to a tenant through `PINLER_ALERT_SINK_GRANTS`. A project member can then select **Slack channel** when creating an alert rule. The API refuses to start while the webhook URL is missing or does not use HTTPS.

From the repository root, run `npm pack ./packages/plugins/alert-slack` to create an installable tarball. The repository Compose image also includes the module at `/srv/packages/plugins/alert-slack/index.mjs`. Set `PINLER_ALERT_SINK_MODULES` to that path to enable it in the API container.

A message says what happened, when it was observed, and links to the run in the workspace. A rank change also links to the earlier run. Opening a link only shows the run. Without a web origin the message names the project and run IDs instead.

Every granted tenant posts to the same channel, so grant the sink only to tenants whose members may all read it. Errors never include the webhook URL. A refused or unreachable webhook goes back to the delivery queue for the worker's retries. A crash between posting and recording the delivery can repeat a message.

When Slack asks the webhook to wait three seconds or less, the sink waits once and posts again within the same delivery. A longer rate limit, or a burst of alerts, can still use up the worker's three attempts and end as failed. A timeout after Slack accepted a post can repeat it.
