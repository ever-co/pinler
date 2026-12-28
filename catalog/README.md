# The catalog copy

The services Pinler connects to, what each can do, the destinations a product can be listed on, the recipes and the agent
skills are kept in their own repository, `ever-co/pinler-catalog`, under the Apache License 2.0. This folder holds one
checked copy of it, so a build, a self-hosted install and the desktop app work with no network:

| File | What it holds |
| --- | --- |
| `pinler-catalog.json.zst` | the bundle the catalog's own `tools/bundle.mjs` writes: every file of the catalog in one object, compressed with zstd |
| `lock.json` | the commit it was made from, its version, its content hash, the sha256 and size of the file, and its counts |

The setting `PINLER_CATALOG` takes the path of this file, of a newer one or of a catalog folder. Without it the server
reads `catalog/` in its working folder, so it finds this copy when it runs from the root of the repository.

To take a newer catalog, from a clean checkout of `ever-co/pinler-catalog` at the commit you want:

```sh
node scripts/catalog-update.mjs ../pinler-catalog
node scripts/catalog-update.mjs --check
```

The first command checks and packs the catalog with its own tools and writes both files here; add `--number 2` for a second
copy on the same day. The second proves that the copy is the one the lock names; `pnpm test` runs the same check, and the
tests of `crates/contracts/catalog` read the copy through the Rust reader. Commit both files together, never one by hand.
