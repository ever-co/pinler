---
title: Certificates of your company
description: Let your own Pinler call servers whose certificates come from your company's own authority.
---

Pinler checks the certificate of every server it calls over https, against the public authorities. A server inside your
company, such as a language model you run yourself, may show a certificate from your company's own authority instead.
Give Pinler the certificate of that authority, and it believes the servers the authority vouches for.
The same file counts for your mail server, whose address is in `PINLER_AUTH_SMTP_URL` or `PINLER_ALERT_EMAIL_SMTP_URL`.

| Setting | What it is |
| --- | --- |
| `PINLER_EXTRA_CA_CERTS` | The path of a file with one or more certificates in PEM form. Pinler trusts them beside the public ones. |

An installation that already sets `NODE_EXTRA_CA_CERTS` can keep it: Pinler reads that file when
`PINLER_EXTRA_CA_CERTS` is not set.

The file is read once, when the server starts. A file that cannot be read, or that holds no certificate, stops the start
and is named in the log.

Everything else about a certificate is still checked. One that has expired, stands for another name or comes from an
authority nobody told Pinler about is refused.

A server that signed its certificate itself is believed when exactly that certificate is in the file. For your mail
server the certificate must not be marked as an authority (`CA:FALSE`).

One setting turns this check off, for the mail server only: `tls.rejectUnauthorized=false` in its address. Whoever
stands between Pinler and the mail server can then read the mail, and the links that sign people in. Pinler says so in
its log at every start. Use `PINLER_EXTRA_CA_CERTS` instead.
