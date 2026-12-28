# Email alert sink

Emails each research alert to a fixed recipient list through an SMTP sender. Its only runtime dependency is `nodemailer`, the mail library of the API, at the same version.

Set these variables on the API:

| Setting | Purpose |
| --- | --- |
| `PINLER_ALERT_EMAIL_SMTP_URL`, `PINLER_ALERT_EMAIL_FROM` | The SMTP transport, such as `smtps://user:password@mail.example.com:465`, and the sender address for alerts. |
| `PINLER_ALERT_EMAIL_TO` | One or more comma-separated addresses that receive every alert. |
| `PINLER_PUBLIC_URL` | The web workspace origin used for links. `PINLER_AUTH_URL` is used when only that one is set. |

The alert settings leave workspace sign-in untouched. When both alert sender settings are unset, the sink reuses the sign-in sender in `PINLER_AUTH_SMTP_URL` and `PINLER_AUTH_EMAIL_FROM`. Setting those two on the API also offers email sign-up, password sign-in and magic links, which need the auth origin and signing secret from the workspace sign-in guide. To keep both methods off while using the sign-in sender, also set `PINLER_AUTH_EMAIL_PASSWORD=false` and `PINLER_AUTH_MAGIC_LINK=false`.

List the module in `PINLER_ALERT_SINK_MODULES` and grant the sink ID `email` to a tenant through `PINLER_ALERT_SINK_GRANTS`. A project member can then select **Email** when creating an alert rule. The API refuses to start while the sender or the recipient list is missing or malformed. Setting only one of the two alert sender settings counts as malformed.

From the repository root, run `npm pack ./packages/plugins/alert-email` to create an installable tarball and install it beside the API. The repository Compose image also includes the module at `/srv/packages/plugins/alert-email/index.mjs`. Set `PINLER_ALERT_SINK_MODULES` to that path to enable it in the API container. Compose passes the alert settings to the API, and leaves the sign-in settings to the operator.

A message says what happened, when it was observed, and links to the run in the workspace. A rank change also links to the earlier run. Opening a link only shows the run. Without a web origin the message names the project and run IDs instead. Every recipient sees the others in the `To` line.

Every granted tenant mails the same list, so grant the sink only to tenants whose members may all read those messages. Errors never include the SMTP URL or the server's reply. A refused or unreachable server goes back to the delivery queue for the worker's retries. A message sent again after a crash keeps its Message-ID.
