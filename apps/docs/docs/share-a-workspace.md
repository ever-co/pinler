---
title: Share your workspace
description: Invite people by link as viewers, editors or owners, switch between workspaces and leave one.
---
Marie runs the research for slotwise.example.com and wants her client Tom to follow it without changing anything. She opens **Team**, creates an invitation link for a viewer and sends it to Tom by email. Tom opens it, signs in with his own account and selects **Join workspace**. From then on, the **Workspace** list in his sidebar holds Marie's workspace next to his own.

## Roles

| Role | What they can do |
| --- | --- |
| Viewer | Read projects, research, reports and content. Pinler refuses every change. |
| Editor | Change everything in the workspace: projects, research, content and publishing. Editors cannot invite or remove people, and cannot change provider keys, Google connections or the GitHub account, because those spend the owner's money or act in their name. |
| Owner | Everything, including inviting people, changing roles and removing people. |

The person whose workspace it is always owns it and cannot be removed.

## Invite someone

On **Team**, choose a role and select **Create invitation link**. Pinler shows the link once: copy it and send it any way you like. A link works for one person, once, for seven days. Whoever opens it while signed in can join, so send it only to the person you mean.

The **Invitations** list shows the role of each link and whether it is waiting, used, revoked or expired. **Revoke** stops a link nobody used yet.

The token sits after the `#` of the link. Browsers never send that part to a server, so it stays out of request logs.

## Switch workspace

Once you belong to more than one workspace, the sidebar shows a **Workspace** list above the projects. Choosing one reloads Pinler in that workspace. A viewer sees a reminder under the list that they can read but not change it.

## Change a role, remove someone or leave

Owners change a role from the list on **Team**, or remove a person, who then loses access to every project of the workspace. Anyone who joined can select **Leave workspace** on the same page.

## From an agent or the API

The MCP tool `list_workspace_members` lists the people of a workspace and their roles, and a read-only integration key may use it. Invitations, roles and removals stay in the workspace: an agent cannot invite anyone. An integration key always works in the workspace of the person who made it.

The API routes are under `/v1/workspace/` and `/v1/invitations/`. The web app names the chosen workspace in the `X-Pinler-Workspace` header; Pinler accepts it only from a signed-in member of that workspace. See [Use the API and MCP](./api-and-mcp.md).
