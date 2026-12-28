# Ever Pinler documentation

The public guide is a Docusaurus site hosted at [docs.pinler.com](https://docs.pinler.com). The sidebar, full-text local search, OpenAPI download and research guides work from static assets. The API reference is copied from the platform contract during the production build.

From the repository root, run:

```sh
pnpm install --frozen-lockfile
pnpm --filter @ever-pinler/docs build
pnpm --filter @ever-pinler/docs test
pnpm --filter @ever-pinler/docs start
```

`build` writes two editions. The public edition, from `docs/` and `sidebars.cjs`, goes to `build/`: it is what the docs hosts serve and the only one the image contains. The held edition adds the pages of `held/` over it and goes to `build-held/`: pages about features that are not yet in the product people use. It is built and tested like the public one, every page carries `noindex` and the line "Draft edition, not published", and no host serves it. A held page with the name of a public page replaces it and records the hash of that page in `replaces_hash`; the build stops when the public page changed after that. `held/sidebars.cjs` says where each held page stands. Publishing a held page is one pull request that moves it from `held/` to `docs/` and its sidebar line to `sidebars.cjs`. `build:public` and `build:held` build one edition.

The tests read the built pages:

- A page file outside its sidebar fails them, and so does a held page in the public build.
- `tests/addresses.json` lists the addresses, anchors and files that the product, the website and others link to. Each one has to be served. A page that moves leaves a redirect and keeps its line.
- Every link within the docs opens a page, a place on a page or a file. The build itself stops at a broken link or anchor between two pages.
- The public pages, their search index and the agent skill say nothing listed in `tools/held-phrases.json` at the root of the repository, and link to no repository a reader cannot open. An exception names its file, the phrase and why.
- The foot of every page offers the ways into an account.

`node tools/check-doc-drift.mjs` at the root of the repository checks that every setting, API route and agent tool a page names exists: on a public page in the ledger and the API of the server that runs today, on a held page in the code and the API document of the new server. It also checks that every setting an operator can use stands on a public page. One that nobody sets is listed in `tools/settings-without-page.json` with the reason.

The preview listens on port 8080. For an editing server, run `pnpm --filter @ever-pinler/docs dev` on port 4314. The production output is `apps/docs/build`.

Build the container with `docker build -f apps/docs/Dockerfile -t ever-pinler-docs .` from the repository root. The unprivileged static runtime listens on port 8080 and serves real HTTP 404s for unknown paths. It keeps search engines out of the two hosts that show the docs before a release (`nginx.conf`), by a header and by `robots.txt`. `node scripts/check-docs-hosts.mjs http://127.0.0.1:8080` asks a running container for each host name.
