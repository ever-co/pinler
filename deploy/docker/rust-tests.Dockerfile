# SPDX-License-Identifier: Apache-2.0
# Compiles, lints and tests the Rust workspace on Linux, beside a Postgres of its own, then opens the web app in both
# browser engines. The build is the check: nothing comes out of it, and the first check that fails ends it.
#
# `node scripts/verify-rust.mjs` starts it and hands over the versions, the commits and the history of the repository.
ARG RUST_VERSION
ARG NODE_VERSION

FROM scratch AS tools-amd64
ADD --checksum=sha256:521c5f790ed07ee69d0a88403d9d86a8c8ab27977f12fc73f22aa4e7e14a0f71 https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.152/cargo-nextest-0.9.152-x86_64-unknown-linux-musl.tar.gz /
ADD --checksum=sha256:f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-x86_64-unknown-linux-musl.tar.gz /
ADD --checksum=sha256:aca691abfbfbbe00d482e0ed2249eec3091b65e96a0ce92947fb5b254d48b16d https://github.com/LukeMathWalker/cargo-chef/releases/download/v0.1.78/cargo-chef-x86_64-unknown-linux-musl.tar.xz /
ADD --checksum=sha256:409044617b6f06517c1035e55ca38c8c856ff8b650e41bc2aa1ef82d5903a23e https://github.com/casey/just/releases/download/1.59.0/just-1.59.0-x86_64-unknown-linux-musl.tar.gz /

FROM scratch AS tools-arm64
ADD --checksum=sha256:f168dbfe9c9c3a4b247cf10d9c260f3dac90a1373f5c4b1bfd3b0b8ac8d77095 https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.152/cargo-nextest-0.9.152-aarch64-unknown-linux-musl.tar.gz /
ADD --checksum=sha256:7058ed596d0c395c793f8b9da2a5f9c1701bcf80988bead0e3774b30fc15b68d https://github.com/EmbarkStudios/cargo-deny/releases/download/0.22.3/cargo-deny-0.22.3-aarch64-unknown-linux-musl.tar.gz /
ADD --checksum=sha256:cd59b90fce5fa84c4189648fec33404ec5491791eebdb812df5e7fca8336408d https://github.com/LukeMathWalker/cargo-chef/releases/download/v0.1.78/cargo-chef-aarch64-unknown-linux-musl.tar.xz /
ADD --checksum=sha256:23871b1702bfd550fb5f901778fd4290ecf2ee034a45a889fbe96d89b188086d https://github.com/casey/just/releases/download/1.59.0/just-1.59.0-aarch64-unknown-linux-musl.tar.gz /

FROM tools-${TARGETARCH} AS tools

FROM node:${NODE_VERSION}-trixie-slim AS node-program
RUN npm install --global pnpm@12.29.0

FROM rust:${RUST_VERSION}-slim-trixie AS base
# Readable for everyone, because apt reads it as a user of its own.
ADD --chmod=644 --checksum=sha256:0144068502a1eddd2a0280ede10ef607d1ec592ce819940991203941564e8e76 https://www.postgresql.org/media/keys/ACCC4CF8.asc /usr/share/keyrings/postgresql.asc
RUN echo "deb [signed-by=/usr/share/keyrings/postgresql.asc] https://apt.postgresql.org/pub/repos/apt trixie-pgdg main" \
      > /etc/apt/sources.list.d/postgresql.list \
    && export DEBIAN_FRONTEND=noninteractive \
    && apt-get -o Acquire::Retries=5 update \
    && apt-get -o Acquire::Retries=5 install --yes --no-install-recommends \
         git libatomic1 libstdc++6 postgresql-18 xz-utils \
    && rm -rf /var/lib/apt/lists/*
RUN rustup component add clippy rustfmt
COPY --from=node-program /usr/local/bin/node /usr/local/bin/node
RUN --mount=type=bind,from=tools,target=/tools <<'EOF'
set -eu
mkdir /tmp/tools
for archive in /tools/*; do
  tar --extract --file "$archive" --directory /tmp/tools
done
find /tmp/tools -type f \( -name cargo-nextest -o -name cargo-deny -o -name cargo-chef -o -name just \) \
  -exec install --mode 755 '{}' /usr/local/bin/ ';'
rm -r /tmp/tools
cargo nextest --version
cargo deny --version
just --version
node --version
/usr/lib/postgresql/18/bin/postgres --version
EOF
WORKDIR /src
ARG JOBS
ENV CARGO_TARGET_DIR=/target CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=${JOBS} \
    NEXTEST_PROFILE=ci NEXTEST_TEST_THREADS=${JOBS} \
    PINLER_TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55418/postgres

FROM base AS dependency-list
COPY . .
RUN cargo chef prepare --recipe-path /dependencies.json

FROM base AS rust-checks
# The dependencies in layers of their own, once for clippy and once for the tests. A change of our own code keeps them.
COPY --from=dependency-list /dependencies.json /dependencies.json
RUN cargo chef cook --recipe-path /dependencies.json --locked --workspace --all-targets --check
RUN cargo chef cook --recipe-path /dependencies.json --locked --workspace --all-targets
COPY . .
ARG CHECKED_COMMIT
ARG DEVELOP_COMMIT
RUN --mount=type=bind,from=history,target=/src/.git,rw --mount=type=tmpfs,target=/postgres <<'EOF'
set -eu
# The guards ask Git for the files of this commit and for the test floors on `develop`.
git config --global --add safe.directory /src
git update-ref --no-deref HEAD "$CHECKED_COMMIT"
git update-ref refs/remotes/origin/develop "$DEVELOP_COMMIT"
git read-tree HEAD

sh deploy/docker/start-postgres.sh
just verify
EOF

# The browsers belong to the version of Playwright in the manifest, so only a change there loads them again.
FROM base AS browsers
COPY --from=node-program /usr/local /usr/local
COPY apps/app/package.json /tmp/app.json
RUN version=$(node -p 'require("/tmp/app.json").devDependencies["@playwright/test"]') \
    && npx --yes "playwright@$version" install --with-deps chromium webkit \
    && rm -rf /var/lib/apt/lists/*
COPY . .
ARG NPM_CONFIG_REGISTRY=https://registry.npmjs.org/
RUN pnpm --filter '@ever-pinler/app...' install --frozen-lockfile \
    && pnpm --filter @ever-pinler/app build:fixture

# Everything the browser tests need, the Rust checks included. `scripts/verify-rust.mjs` builds up to here beside the
# checks of the packages, and the stage below only once those are done.
FROM browsers AS before-browser-tests
RUN --mount=type=bind,from=rust-checks,source=/target,target=/target true

# Alone on the processor, because a browser that waits for a busy processor fails tests that are right. The machine is
# shared with other checks all the same, and the tests of Settings in WebKit have waited longer than their limit there:
# what failed runs once more, and only a second failure ends the check. The log keeps the first failure. The tests
# against the real server go on with what the Rust checks built, so their server is ready in a moment.
FROM before-browser-tests
RUN --mount=type=bind,from=rust-checks,source=/target,target=/target,rw --mount=type=tmpfs,target=/postgres <<'EOF'
set -eu
pnpm --filter @ever-pinler/app test:components
if ! pnpm --filter @ever-pinler/app test:e2e; then
  echo 'Browser tests: once more, only those that failed.'
  pnpm --filter @ever-pinler/app exec playwright test --last-failed
fi
sh deploy/docker/start-postgres.sh
just browser
EOF
