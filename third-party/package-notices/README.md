# Release image attribution sources

The image build copies dependency notices to `/usr/share/doc/ever-pinler`. This catalog supplements the notice files found in installed packages. Each entry identifies one published npm version, its archive integrity and its original manifest SHA-256. A changed manifest or notice causes the build to fail. Publication of a new version requires a new review.

## Evidence in the catalog

- `source-notice` identifies a notice recovered from the corresponding upstream source or a publisher clarification for that version.
- `publisher-linked-terms` preserves the release's own attribution alongside the text it names.
- `partial` identifies available material and the outstanding review in `remainingReview`.
- `no-publisher-notice` records a completed lookup where a package-level notice could not be established.

The strong hashes in `packages.json` identify the original bytes. Entries with `packagePath` use inclusive line numbers in the published package. Entries with `url` store the reviewed bytes in `texts/<sha256>.txt`. Native component entries give the component version, source archive digest and member path. A source archive can contain notices covering tools, tests and alternative licensing options. The upstream wording and scope are preserved.

An `adjacent-publisher-notice` identifies the neighboring npm release that supplied the text. Its `matchingFiles` digests identify the exact implementation or attribution files shared with the installed version. The online verifier compares these files in both official archives.

The Node runtime's bundled npm omits some dependency READMEs. Entries marked `publishedArchiveOnly` carry the reviewed excerpt from the original npm tarball. The exported inventory records the tarball, member and original line numbers.

For the three reviewed Linux esbuild binaries, `linkedBinary` records the installed executable path, SHA-256, embedded Go dependency record and a compiled symbol from the module. The exporter verifies these bytes before copying that module's own notice.

`goRuntime` records the Go release and the compiled `runtime.main` symbol for each binary. The 0.18.20 and 0.25.12 binaries retain the standard Go build information. For 0.28.2, the exporter checks the read-only version string and its runtime pointer-and-length header. The publisher's release recipe pins the same version. Each record refers to `go/LICENSE` and `go/PATENTS` from the corresponding official source archive. Other compiled dependencies and Rust/WASM components require their own evidence tying them to the distributed binary.

## Compiled components and data

The Linux documentation builder installs a native jieba binding. Its `compiledArtifact` entry pins the ELF digest, Rust source paths at their original offsets, and byte ranges for its dictionaries, generated Unicode ranges and HMM emission maps. The corresponding `compiled-component-notice` entries identify the published crate archives or source revisions and preserve their original notices. The inventory records the outstanding allocator and build-input evidence under `remainingReview`. The exporter also supports version 1 WebAssembly modules with the same checks.

The Linux Next.js compiler binding retains loaded Rust source paths. Its catalog also identifies a Rust nightly compiler revision, its backtrace submodule and five standard-library dependencies. Four complete stacktrace-parser files match the publishing framework revision in the ELF. Archive notice excerpts use `sourceStartLine` and `sourceEndLine` for inclusive original lines. The package record names the outstanding publisher notice and target-inventory questions.

## Reproducing the checks

Run `node --test scripts/readme-notices.test.mjs` for the offline build checks. To compare the catalog to upstream again, run `python3 scripts/verify-notice-origins.py --online`. This optional verifier reads public archives and publisher sources, checks npm integrity and reproduces the notice hashes. The application and its image notice generator use local files.

After extracting `/usr/share/doc/ever-pinler` from a built image, run `node scripts/verify-image-notices.mjs <directory> runtime` or select `documentation` for the documentation image. The image inventory retains package declarations, notice provenance and outstanding findings for release review.
