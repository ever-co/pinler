# Implementation plan

Use the V1 page rule contract and the existing per-finding action and evidence writer. Advertise installed opt-in page rules through the audit operation's existing select field type. Bound the number of scripts and nodes inspected, preserve their positions and apply the same local parser to authorized fetched pages and saved HTML. The rule makes no network requests.

Verify the ordinary audit, mixed and incomplete JSON-LD documents, scoped HTTP collection, source pointers and persisted brief evidence. Keep the existing database schema and client protocol.
