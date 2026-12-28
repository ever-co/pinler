# SPDX-License-Identifier: Apache-2.0
# The one image of Ever Pinler: the server for Linux with the web app and the notices of everything inside it. The
# program is started once before the image is finished, and an image whose program does not answer is not built.
FROM scratch AS tools-amd64
ADD --checksum=sha256:aca691abfbfbbe00d482e0ed2249eec3091b65e96a0ce92947fb5b254d48b16d https://github.com/LukeMathWalker/cargo-chef/releases/download/v0.1.78/cargo-chef-x86_64-unknown-linux-musl.tar.xz /cargo-chef.tar.xz

FROM scratch AS tools-arm64
ADD --checksum=sha256:cd59b90fce5fa84c4189648fec33404ec5491791eebdb812df5e7fca8336408d https://github.com/LukeMathWalker/cargo-chef/releases/download/v0.1.78/cargo-chef-aarch64-unknown-linux-musl.tar.xz /cargo-chef.tar.xz

FROM tools-${TARGETARCH} AS tools

FROM node:26.15.0-trixie-slim AS node

FROM node AS web
ARG NPM_CONFIG_REGISTRY=https://registry.npmjs.org/
WORKDIR /src
RUN npm install --global pnpm@12.29.0
COPY . .
RUN pnpm --filter '@ever-pinler/app...' install --frozen-lockfile \
    && pnpm --filter @ever-pinler/app build \
    && node scripts/image-notices.mjs web /notices

FROM rust:1.100.1-slim-trixie AS rust
RUN export DEBIAN_FRONTEND=noninteractive \
    && apt-get -o Acquire::Retries=5 update \
    && apt-get -o Acquire::Retries=5 install --yes --no-install-recommends libatomic1 libstdc++6 xz-utils \
    && rm -rf /var/lib/apt/lists/*
RUN --mount=type=bind,from=tools,target=/tools \
    tar --extract --file /tools/cargo-chef.tar.xz --directory /usr/local/bin --strip-components 1 --wildcards '*/cargo-chef'
COPY --from=node /usr/local/bin/node /usr/local/bin/node
WORKDIR /src

FROM rust AS dependency-list
COPY . .
RUN cargo chef prepare --recipe-path /dependencies.json

FROM rust AS server
ENV CARGO_TARGET_DIR=/target CARGO_INCREMENTAL=0
COPY --from=dependency-list /dependencies.json /dependencies.json
RUN cargo chef cook --recipe-path /dependencies.json --locked --release --package ever-pinler-server
COPY . .
RUN cargo build --locked --release --package ever-pinler-server \
    && node scripts/crate-notices.mjs ever-pinler-server "$(rustc --print host-tuple)" /notices

FROM debian:trixie-slim AS runtime
RUN export DEBIAN_FRONTEND=noninteractive \
    && apt-get -o Acquire::Retries=5 update \
    && apt-get -o Acquire::Retries=5 install --yes --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --user-group --home-dir /data --no-create-home --shell /usr/sbin/nologin pinler \
    && install --directory --owner pinler --group pinler /data /data/files /run/pinler/server \
    && install --directory /run/pinler/db
COPY --from=server /target/release/ever-pinler-server /usr/local/bin/ever-pinler-server
COPY --from=web /src/apps/app/dist /usr/share/ever-pinler/web
COPY --from=web /notices /usr/share/doc/ever-pinler
COPY --from=server /notices /usr/share/doc/ever-pinler
COPY LICENSE NOTICE CREDITS.md /usr/share/doc/ever-pinler/
COPY LICENSES/ /usr/share/doc/ever-pinler/LICENSES/
COPY .specify/UPSTREAM-LICENSE /usr/share/doc/ever-pinler/.specify/UPSTREAM-LICENSE
COPY packages/destinations/catalog/LICENSE /usr/share/doc/ever-pinler/packages/destinations/catalog/LICENSE
COPY scripts/image-os-notices.sh /tmp/image-os-notices.sh
RUN sh /tmp/image-os-notices.sh /usr/share/doc/ever-pinler && rm /tmp/image-os-notices.sh
ENV PINLER_WEB_DIR=/usr/share/ever-pinler/web PINLER_DATA_DIR=/data \
    PINLER_WEB_HOST=0.0.0.0 PINLER_API_HOST=0.0.0.0 PINLER_MCP_HOST=0.0.0.0
USER 10001
EXPOSE 4310 4311 4312
HEALTHCHECK --interval=10s --timeout=5s --start-period=60s --start-interval=2s --retries=3 \
    CMD ["ever-pinler-server", "healthcheck"]
CMD ["ever-pinler-server"]

FROM runtime AS started
USER root
ADD --chmod=644 --checksum=sha256:0144068502a1eddd2a0280ede10ef607d1ec592ce819940991203941564e8e76 https://www.postgresql.org/media/keys/ACCC4CF8.asc /usr/share/keyrings/postgresql.asc
RUN echo "deb [signed-by=/usr/share/keyrings/postgresql.asc] https://apt.postgresql.org/pub/repos/apt trixie-pgdg main" \
      > /etc/apt/sources.list.d/postgresql.list \
    && export DEBIAN_FRONTEND=noninteractive \
    && apt-get -o Acquire::Retries=5 update \
    && apt-get -o Acquire::Retries=5 install --yes --no-install-recommends postgresql-18
COPY deploy/docker/start-postgres.sh deploy/docker/first-start.sh /
RUN --mount=type=tmpfs,target=/postgres <<'EOF'
set -eu
sh /start-postgres.sh
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55418/postgres
if ! setpriv --reuid 10001 --regid 10001 --clear-groups bash /first-start.sh > /started; then
  cat /started
  exit 1
fi
EOF

FROM runtime
COPY --from=started /started /usr/share/doc/ever-pinler/started
