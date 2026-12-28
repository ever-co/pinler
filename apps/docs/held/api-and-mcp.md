---
title: Use the API and MCP
description: Call the REST API or connect an agent to the tool server with a workspace key.
replaces_hash: 5d444c022f2677d46f881dc2339758e98369dff1327508b9bc0f79e32ca3817c
---
The hosted API base is `https://api.pinler.com/v1`. The tool server for agents is `https://mcp.pinler.com/mcp`. A
server you run yourself answers the API on port 4310 and the tool server on port 4312, unless its operator chose
other ports. Both enforce the permissions of the workspace the credential belongs to.

## Credentials

Send a key of the workspace as a bearer credential: `Authorization: Bearer <key>`. A key is one of two kinds:

- an integration key that a person [creates in the workspace](./workspace-sign-in.md#use-a-client-with-your-account),
  with **Read-only** or **Research** access. Research access includes read-only access;
- a key the operator of the installation set, which acts as an owner of its workspace.

The web app uses the session of the browser instead. Some operations are for a signed-in person only, such as
creating integration keys, inviting people and changing roles. An integration key cannot call them.

## The API

The server publishes its API document at `/openapi.yaml` and `/openapi.json` on the API address. It lists every
operation with its values, its answers and the credentials it takes. The [API reference](./reference/api.md) lists
the operations with who may call them.

```sh
curl -fsS "https://api.pinler.com/v1/projects" \
  -H "Authorization: Bearer $PINLER_WORKSPACE_KEY"
```

Every refusal and every failure is a problem document with `status`, `code` (a stable word for programs),
`message` (the sentence a person reads) and, when values of the request are wrong, `errors` with one entry per value.
An owner can switch a module off for a workspace. Every operation of that module then answers `403` with the code
`module_off` and the message "This module is switched off here. An owner can switch it on in Settings."

## Connect an agent

Configure a Streamable HTTP server at the tool server's address and send the key as a bearer credential. The
[command line](./command-line.md#agents) can write these settings for you. The client must accept both
`application/json` and `text/event-stream`; the server answers in JSON and keeps no session between requests.

An agent sees only the tools its credential may call, in the modules its workspace has switched on. Start with
`who_am_i` and `list_projects`. The [list of agent tools](./reference/tools.md) names each tool with what it does to
your data and which key may call it. Operations a person does in the browser have no tool: signing in, starting
without an account, integration keys, choosing a workspace, invitations and roles.

A tool calls its operation with the agent's own credential, so the permissions, the limits and the records are those
of the API. Requests to the API and to the tool server count against one limit per key.

When the API refuses a call, the tool error gives the status and the API's own reason, for example
`Research API returned HTTP 403: This module is switched off here. An owner can switch it on in Settings.`, so the
agent can tell the person what to do next. Without a reason it reads
`Research API returned HTTP 403. Check the project, input and access.`

## Sign-in for tool clients

This tool server takes keys only. A client that wants to sign in by itself, without a key, cannot connect to it yet.

A request from a browser page carries the page's origin. The tool server answers it only when that origin is listed in
`PINLER_MCP_ORIGINS`, a setting of the server, and refuses it otherwise.
