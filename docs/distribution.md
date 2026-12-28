# Inspect a built image

The workspace image runs the API, application and MCP service. The documentation image serves the static guides. Each contains a distribution inventory at `/usr/share/doc/ever-pinler`.

## Check the distribution prerequisites

The current notice catalog covers older versions of the Linux compiler and native image libraries.
Compare `pnpm-lock.yaml` with `third-party/package-notices/packages.json` before building a release.
Keep redistribution on hold until the exact packages, compiler and corresponding notices have been
verified. A source archive that passes the manifest check still needs a clean image build and restore test.

## Build the Linux amd64 redistribution image

From the repository root, use Node.js, Git and Docker to build the committed revision. Run the binary pipe in a POSIX shell. On other shells use `node scripts/redistribution-context.mjs --output context.tar` and redirect that file to Docker's standard input.

```sh
node scripts/redistribution-context.mjs | docker build --platform linux/amd64 --build-arg PINLER_RUNTIME_TREE=redistribution -t ever-pinler:redistribution -
```

This profile compiles the workspace with Next's Linux GNU compiler. It verifies the installed compiler against the pinned manifest and compiled-artifact record, then omits the package and its optional dependency links when assembling the final filesystem. The image retains the application sources, built services, Drizzle migrations, plugin SDK and installable extensions. It uses the same API, web and MCP commands as the default image. The notice inventory is generated from the selected files.

The default Docker build includes the full workspace and compiler. Its release review includes the outstanding package-specific notice for the compiler's embedded `parcel_sourcemap` dependency. The separate nginx documentation image serves static assets and records its build dependencies in its own inventory.

## Download and rebuild the running workspace

The redistribution workspace offers **Download source code** on the sign-in screen and in the signed-in workspace header. Anyone who can reach that web service can download `/source/ever-pinler-source.tar.gz`. The default workspace keeps its existing private configuration.

The archive contains the API, MCP and web applications, provider and extension sources, migration SQL, lockfile, notices, operator guides and build scripts. The build reads the selected regular files from the Git commit and verifies their Git blob IDs before compilation. The archive's `SOURCE-MANIFEST.json` records the commit, full repository tree ID and the selected file paths, modes and blob IDs. The IDs identify source content. An operator can independently compare them with a trusted copy of the commit. Workspace credentials, research records, local edits, installed dependencies and generated web assets are outside the source selection. The nginx documentation site is built separately.

Download the archive from the workspace, then rebuild it directly. No repository login is required. Docker retrieves the Node base image and pinned dependencies from their registries.

```sh
docker build --platform linux/amd64 --build-arg PINLER_RUNTIME_TREE=redistribution -t ever-pinler:redistribution - < ever-pinler-source.tar.gz
```

## Verify the inventory

| File | Contents |
| --- | --- |
| `LICENSE` | The project license included with the image. |
| `packages.json` | Package versions, manifest license declarations and the source paths of collected notice files. The runtime inventory reads the installed Linux workspace and the Node base image’s global packages. The documentation inventory describes its Linux build inputs and the notices in its generated site. |
| `texts/` | Copies of the collected files, named by SHA-256. Identical files share one copy. |
| `os-packages.tsv` | Installed operating-system packages and versions from the final image. Debian entries point to packaged copyright files when present. Alpine entries record their package database’s license declarations. |

To inspect an image locally, replace `IMAGE` with its immutable image reference. This command creates a stopped container. Choose an empty destination directory for each image so that the exported files describe one build.

```sh
container=$(docker create IMAGE)
mkdir image-notices
docker cp "$container:/usr/share/doc/ever-pinler/." image-notices/
docker rm "$container"
```

Use a package’s `notices` array to locate its files. An empty array means the inventory found no separate notice file for that package. Inspect its manifest, documentation and upstream source for the installed version when preparing redistribution. License declarations and the presence of a file are separate facts. The documentation build includes tools and dependencies that contribute to the site build; the final nginx image serves the compiled output.

Run `node scripts/verify-image-notices.mjs image-notices runtime` from the corresponding source revision to verify each referenced notice digest, operating-system inventory and project license. Use `documentation` for the docs image. The runtime inventory also includes the license and third-party notices supplied by the Node distribution in `/usr/local/LICENSE`.

The inventories describe the image that produced them. Record its image digest alongside exported evidence. Keep private workspace credentials and database archives outside distribution artifacts.
