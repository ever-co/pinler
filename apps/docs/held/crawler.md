---
title: The Pinler crawler
description: What the Pinler crawler is, how it reads a site, and how a site owner can slow it down or keep it out.
---

The Pinler crawler reads the pages of a site when a person in Pinler starts a [site audit](./site-audits.md) of a
project. It does not wander the web: it reads one site, starting from an address of that site, for as many pages as
the person chose.

## How it names itself

Every request carries this user agent:

```text
Mozilla/5.0 (compatible; EverPinler/0.1; +https://docs.pinler.com/crawler)
```

In `robots.txt`, the crawler answers to the name `EverPinler`.

## How it reads a site

- It reads `robots.txt` first and keeps to it. A group for `EverPinler` wins over the group for `*`.
- It honours `Crawl-delay`, up to 60 seconds between two requests. A site that asks for a longer pause is read once a
  minute.
- It sends at most the number of requests at once to one host that the person chose, from 1 to 8, and pauses between
  two requests, at least 100 milliseconds.
- It waits at most 20 seconds for an answer, reads at most 5 MB of a page and follows at most 5 redirects.
- When a host says it is busy, the crawler waits, doubles its pause for that host, up to a minute, and asks again,
  at most twice.
- When the host cannot be reached for its `robots.txt`, the crawler reads nothing from it.

## Keep it out or slow it down

To keep the Pinler crawler out of a whole site, add this to `robots.txt`:

```text
User-agent: EverPinler
Disallow: /
```

To slow it down, add a delay in seconds to its group:

```text
User-agent: EverPinler
Crawl-delay: 10
```
