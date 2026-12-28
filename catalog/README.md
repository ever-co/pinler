# The catalog copy

Edit providers, tools, jobs, recipes, skills and destination playbooks in [Pinler Catalog](https://github.com/ever-co/pinler-catalog).
Pinler ships a checked bundle so that installs and builds can read it offline. The
[original 98 playbooks and guide](../LICENSES/CC-BY-SA-4.0-destinations.txt) retain CC BY-SA 4.0. Other catalog content uses Apache 2.0.

| File | What it holds |
| --- | --- |
| `pinler-catalog.json.zst` | the bundle the catalog's own `tools/bundle.mjs` writes: every file of the catalog in one object, compressed with zstd |
| `lock.json` | the commit it was made from, its version, its content hash, the sha256 and size of the file, and its counts |
| `legacy-destinations.json` | IDs and load order for the 98 destinations supported by the TypeScript client and historical test cases. The data comes from the same bundle as the Rust server. |

The Rust server can use the full catalog. The TypeScript client reads only compatible entries.
To change what a destination says, edit the catalog and update the bundle here. Keep this list
stable when updating the bundle so historical ordering is reproducible.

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
