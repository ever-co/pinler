---
title: People search
description: Tools and jobs about persons stay off until an owner turns people search on and names its purpose. Each change is kept.
---

Some tools of the [toolbox](./toolbox.md) find or give facts about persons: a work email, a phone number, a profile, the
people who hold a role at a company. People search keeps them off until an owner of the workspace decides the
workspace needs them, and says what for.

## Off until an owner turns it on

People search is off in a new workspace. While it is off, every tool and job about persons is refused before anything
is called:

> People search is off in this workspace. An owner turns it on once and names its purpose.

A recipe leaves out a step about persons that may fail, and its notes say "people search is off in this workspace". A
recipe whose step about persons must run is refused. A job leaves out its tools about persons.

A tool is about persons when the catalog says so of the tool or of its job. Each tool and job the toolbox finds says
whether it is.

## Turn it on with a purpose

Only an owner of the workspace can turn people search on or off. An integration key never can, whatever its access.
Turning it on needs the purpose in one sentence of 10 to 500 characters, such as "Find the buyers of our plans at the
companies that asked for a demo." Without one, it is refused with "Name the purpose of people search." Turning it off
needs no purpose.

Each change is kept with who made it, when, and the purpose named then. Reading people search shows whether it is on,
its purpose, and the latest 50 changes. Saying the same again changes nothing. Each change is also an entry in the
audit of the workspace, without the purpose.

Every member of the workspace, and an integration key with **Read-only** access, can read whether it is on.

## What is kept about persons

Results about persons are kept for 30 days, other results for 90 days, and then erased with their run. When a
workspace moves to another one, its changes of people search go along only when the workspace it moves to has none:
an owner there may have decided otherwise.

## From an agent or the command line

`get_people_search` reads it and `set_people_search` turns it on or off. See the
[list of agent tools](./reference/tools.md).

```sh
pinler tools people
pinler tools people on --purpose "Find the buyers of our plans at the companies that asked for a demo."
pinler tools people off
```

`pinler toolbox people` and `pinler toolbox set-people` do the same through the operations of the API.
