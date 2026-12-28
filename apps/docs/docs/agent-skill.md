---
title: Install the agent skill
description: Connect Claude Code, Codex or Cursor to Pinler and teach the agent how its loops work.
---

The Pinler skill connects a coding agent to the [MCP tools](api-and-mcp.md) and teaches it how Pinler works: research and answer tracking, [submissions](submissions.md), [content](content-plan.md), [mention outreach](mention-pitches.md) and alerts. The agent shows you the exact entry, article or pitch before it approves anything. It asks before it sends, publishes, schedules a check, runs a paid one or spends model tokens, and it saves an estimate before a paid research run.

Every client reads the workspace key from the `PINLER_WORKSPACE_KEY` environment variable. [Create the key](workspace-sign-in.md#use-a-client-with-your-account) under **Integration keys** and set the variable where the client starts. A key with **Read-only** or **Research** access reaches research and published articles. Submissions, drafts, schedules and alerts need a machine credential from your installation.

## Claude Code

Add the server and the skill:

```sh
claude mcp add --scope user --transport http pinler https://mcp.pinler.com/mcp --header "Authorization: Bearer $PINLER_WORKSPACE_KEY"
mkdir -p ~/.claude/skills/pinler
curl -fsSL https://docs.pinler.com/skills/pinler/SKILL.md -o ~/.claude/skills/pinler/SKILL.md
```

If you have access to the Pinler repository on GitHub, the plugin adds both in one step:

```sh
claude plugin install pinler --marketplace ever-co/pinler
```

## Codex

Install the skill:

```sh
mkdir -p ~/.agents/skills/pinler
curl -fsSL https://docs.pinler.com/skills/pinler/SKILL.md -o ~/.agents/skills/pinler/SKILL.md
```

Then add the server to `~/.codex/config.toml`. Codex sends the variable as the bearer credential.

```toml
[mcp_servers.pinler]
url = "https://mcp.pinler.com/mcp"
bearer_token_env_var = "PINLER_WORKSPACE_KEY"
```

## Cursor

Install the skill:

```sh
mkdir -p ~/.cursor/skills/pinler
curl -fsSL https://docs.pinler.com/skills/pinler/SKILL.md -o ~/.cursor/skills/pinler/SKILL.md
```

Then add the server to `~/.cursor/mcp.json`, or to `.cursor/mcp.json` in one project. Cursor fills in `${env:PINLER_WORKSPACE_KEY}` from the environment.

```json
{
  "mcpServers": {
    "pinler": {
      "url": "https://mcp.pinler.com/mcp",
      "headers": {
        "Authorization": "Bearer ${env:PINLER_WORKSPACE_KEY}"
      }
    }
  }
}
```

## Self-hosted installations

Replace `https://mcp.pinler.com/mcp` with your installation's MCP address. The Claude Code plugin reads it from `PINLER_MCP_URL` instead. Where your operator enabled OAuth for the MCP server, the client can sign in in place of a key, as described in [Use the API and MCP](api-and-mcp.md).
