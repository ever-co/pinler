# Telegram alert sink

Sends each research alert as a plain-text message to one Telegram chat through the Bot API `sendMessage` method. The package has no third-party runtime dependencies.

Create a bot with BotFather, add it to the group or channel that should receive alerts, and note the chat ID (a number such as `-1001234567890`, or `@channelusername` for a public channel). Set these variables on the API:

| Setting | Purpose |
| --- | --- |
| `PINLER_ALERT_TELEGRAM_BOT_TOKEN` | The bot token from BotFather. |
| `PINLER_ALERT_TELEGRAM_CHAT_ID` | The chat that receives every alert. |
| `PINLER_PUBLIC_URL` | The web workspace origin used for links. `PINLER_AUTH_URL` is used when only that one is set. |

List the module in `PINLER_ALERT_SINK_MODULES` and grant the sink ID `telegram` to a tenant through `PINLER_ALERT_SINK_GRANTS`. A project member can then select **Telegram chat** when creating an alert rule. The API refuses to start while the token or chat ID is missing or malformed.

From the repository root, run `npm pack ./packages/plugins/alert-telegram` to create an installable tarball. The repository Compose image also includes the module at `/srv/packages/plugins/alert-telegram/index.mjs`. Set `PINLER_ALERT_SINK_MODULES` to that path to enable it in the API container.

A message says what happened, when it was observed, and links to the run in the workspace. A rank change also links to the earlier run. Opening a link only shows the run. Without a web origin the message names the project and run IDs instead. Link previews are turned off.

Every granted tenant sends to the same chat, so grant the sink only to tenants whose members may all read it. Errors never include the bot token. A failed request goes back to the delivery queue for the worker's retries. A crash between sending and recording the delivery can repeat a message.

When Telegram asks the bot to wait three seconds or less, the sink waits once and sends again within the same delivery. A longer rate limit, or a burst of alerts, can still use up the worker's three attempts and end as failed. A timeout after Telegram accepted a message can repeat it.
