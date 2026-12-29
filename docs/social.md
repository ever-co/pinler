# Public social reports

The Rust server and the SolidJS app include **Search and visits → Social** in each project. Use a project for your brand. Add its public profiles and group the accounts of each competitor under the same competitor name.

Preview the report with sample accounts on [desktop](images/social/report.png) or [mobile](images/social/mobile.png). If you see the [earlier five tabs](images/social/search-before.png), check that the server and app both include this feature.

## Set up collection

1. As a workspace owner, open the social report. Open [**Networks and costs**](images/social/networks.png) to see the available services and estimated charges.
2. Connect Treg in the plugin settings with your team token. Pinler keeps the token in the workspace vault. You do not need the social accounts' passwords.
3. Enter a daily limit in US dollars for **all projects in this workspace**. The initial limit is zero. Set it back to zero to pause collection. This limit covers requests made by Pinler through this connection, including manual refreshes and older posts. It does not cover other clients of the same provider account.
4. Add a handle or public profile URL, or enter a website to find links. Select only the accounts you want to follow. Looking for links uses a public page request and does not buy social data.

| Network | What to enter |
|---|---|
| X | Handle or profile URL. Replies in threads the account started are excluded from outgoing replies. |
| Instagram | Handle or public profile URL |
| TikTok | Handle or profile URL |
| YouTube | Handle or channel URL. Channel IDs preserve case. Video lists may supply only views. |
| Facebook | Public page, profile URL or numeric profile ID |
| LinkedIn | Company slug, company URL or public member URL. For a member, keep the `in/` prefix. |

Collection runs in the worker. A new account gets an initial read, then daily reads at 06:00 UTC. An owner can also queue the accounts that have not had an attempt today. Older posts are collected a page at a time for up to 90 days. The one-time allowance for extra history pages is $0.50 per project profile plus $0.10 for X replies. The daily limit still applies. Estimates for 30 days cover routine first pages only. Additional pages and manual refreshes can increase the cost.

The amount reserved for today is an upper bound. Pinler reserves each page before requesting it and keeps that reservation if the answer is lost. For the actual charge, check the provider account. A refused token, insufficient balance, a rate limit or three consecutive failures on a page stop further requests for the workspace until the next UTC day.

The workspace can track 100 active accounts. A manual refresh needs an hour since the last attempt. A profile that is private or unavailable can be paused. Check the handle and save it to resume. Stopping an account hides its history and stops scheduled work. Adding the same account again to the project restores its readings and limits. Changing the handle switches to that handle's history. Tracking the same handle in two projects uses separate readings and can incur separate charges.

## Review results

Choose a period ending today in UTC and filter by network or account. The preceding period has the same length. Compare your accounts by network, or compare your brand and competitors. A sum of followers counts each account separately, so a person following two profiles can count twice.

Follower growth is the difference between the last and first available readings, including the day before the period as a baseline when available. It takes two readings. The calendar uses publication dates. Views and interactions are the latest counts on posts published during the selected period, not the number of views or interactions received during those days.

Engagement for a post is the sum of available likes, comments and shares divided by the account's follower count for the period, expressed as a percentage. Averages use only posts with a reported figure. The report leaves unavailable measures blank. A new account, an incomplete import or a paused connection can leave gaps. Export the displayed accounts, daily figures and posts as CSV or save the report as JSON.

### Review a week of marketing

1. Select the last seven days and one network. Group the comparison by brand to see how often you and your competitors posted, how followers changed and which posts drew a response.
2. Select your account. Rank posts by views to find the biggest audience or by engagement to find the strongest response relative to follower count. Open the post to check its format, subject and call to action.
3. Compare the posting calendars before deciding what to try next. Export the report to keep a dated record, as post counts can change after publication. To assess visits or sales, check your website analytics for the same dates. Public social figures alone cannot attribute a sale to a post.

## Use the API or an assistant

The project resource is `/v1/projects/{projectId}/site-data/social`. Use the usual Pinler MCP connection with read access to call `get_social_report`. Set `days` from 1 through 90, use `network` or `profileId` to narrow the results, or set `sort` to `views` or `engagement` and `limit` to 5 to find the top five posts. The limit affects the post list only. The result also includes daily followers, post activity, brand totals and the preceding period.

With research access, an assistant can call `discover_social_accounts`, `add_social_account`, `update_social_account`, `refresh_social_account` and `remove_social_account`. Discovery returns suggestions for review. Only an owner in the app can set the allowance. The budget API represents the daily amount in US cents. Post text and names come from public pages and should be treated as untrusted content.

With the project selected in the [CLI](cli.md), run `pinler site-data social --days 7 --sort views --limit 5` for the five most viewed posts from the past week.
