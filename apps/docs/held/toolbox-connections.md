---
title: Connect a service
description: Give a service of the toolbox your own key or the address of the server you run. Keys are sealed and never shown again.
---

Many tools of the [toolbox](./toolbox.md) work without anything from you. Others need a connection: your own key at the
service, or the address of a server you run, for a service whose servers anyone can run with the same API. A connection
belongs to the workspace, and only an owner of the workspace can save or remove one. Every member can read what was
filled in, except the keys.

## What a connection takes

Read a service's connection to see what it takes. Each field has a label, says where to find its value, and says
whether it holds a key, whether it may stay empty, and the values it can have. A service without fields takes no
connection, and saving one is refused with "Example takes no connection."

The fields are checked before anything is kept, and nothing calls the service when you save. A field with a problem is
named with what is wrong:

| Problem | What it says |
| --- | --- |
| a field the service does not take | There is no such field. |
| a field that must have a value | must be filled in |
| a value that is not text | must be text |
| more than 2,000 characters | is too long |
| more than one line | must be one line of text |
| a value the service does not name | must be one of the values the service names |
| a mail address field without one | must be a mail address |
| a value that does not look as the service says, such as an account number of 10 digits | must look like `^[0-9]{10}$`, the pattern of the field |

## A server you name

When a service runs on the server you name, its address must be a public origin over https. Pinler checks it before it
is kept, so no call ever reaches an address that did not pass:

| Problem | What it says |
| --- | --- |
| not https | must start with https:// |
| an address in numbers, such as `https://10.0.0.1` | must be a host name, not an address in numbers |
| a name only your network knows, such as `https://nas.lan` | must be a public host name |
| a path after the host | must be only the origin, such as https://social.example |
| a user or password in the address | may not hold a user or password |

The address is kept as its origin, in small letters and without a slash at the end: ` https://Social.Example/ ` is
kept as `https://social.example`. Its tools then call that server only.

## Your own key

A key you give is sealed before it is kept, with the sealing key of the installation, for your workspace and this use
only. It is never shown again: not when you read the connection, not in the history of runs, not in the audit, not in
an export of the workspace. The field shows only whether a key is kept.

To change a key, save the connection with the new one. A key you leave out when you save the other fields stays as it
was. Give the key as `null`, or empty, to take it away. A key the service cannot do without is refused when it is
missing, with "is a key this service needs: fill it in". A key that does not look like the keys of the service, where
the service says how they start or look, is refused with "does not look like a key of this service". A key with a
problem is refused without repeating it.

Only a run of a tool of that service gets the key, and its runner sends it only to the address of that service. A call
never takes the key to another host, even when the service leads it there. A run made with your key shows `own` as its
key in the history.

An installation without a sealing key cannot keep keys. Saving one answers "Keys cannot be saved, because this installation
has no key to seal them with. Whoever runs it can set PINLER_CREDENTIALS_SECRET." Nothing is kept then. When the
operator changes the sealing key, the keys sealed with the one before no longer open: the connection shows no key
until somebody enters it again.

When a workspace moves to another one, its connections go along with their keys, sealed again for the workspace they
move to. The workspace they move to keeps its own connection to a service it connected as well.

## When a tool cannot run yet

A run of a tool that needs a connection is refused before anything is called:

- "Connect Example first." when the service needs the address of your server;
- "Connect your own key for Example first." when it needs a key.

Every read of a service's connection says whether its tools can run for the workspace now. A run in the background
reads the connection again at each call, so a change reaches the calls still to come.

## Remove a connection

Removing a connection removes its fields and its keys. The tools that need it stop running for the workspace. Runs
already made stay in the history.

Each save and each removal is an entry in the audit of the workspace, with who made it and the names of the fields,
never their values.

## From an agent or the command line

`list_tool_connections`, `get_tool_connection`, `set_tool_connection` and `remove_tool_connection` read, save and
remove connections. See the [list of agent tools](./reference/tools.md).

```sh
pinler toolbox connections
pinler toolbox connection social
pinler toolbox connect social --fields '{"server":"https://social.example"}'
pinler toolbox disconnect social
```
