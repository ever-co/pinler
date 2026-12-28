FROM node:26.15.0-bookworm-slim AS build
ARG NPM_CONFIG_REGISTRY=https://registry.npmjs.org/
WORKDIR /repo
RUN npm install --global pnpm@12.29.0
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/docs/package.json apps/docs/package.json
RUN pnpm --filter @ever-pinler/docs install --frozen-lockfile
COPY apps/docs apps/docs
COPY apps/api/openapi.yaml apps/api/openapi.yaml
COPY packages/agent-skill/skills packages/agent-skill/skills
COPY scripts/image-notices.mjs scripts/readme-notices.mjs scripts/pinned-notices.mjs scripts/
COPY third-party/package-notices third-party/package-notices
RUN pnpm --filter @ever-pinler/docs build \
    && node scripts/image-notices.mjs documentation /tmp/ever-pinler-notices

FROM nginxinc/nginx-unprivileged:1.31.7-alpine
USER root
COPY --from=build /tmp/ever-pinler-notices /usr/share/doc/ever-pinler
COPY LICENSE NOTICE CREDITS.md /usr/share/doc/ever-pinler/
COPY LICENSES/ /usr/share/doc/ever-pinler/LICENSES/
COPY .specify/UPSTREAM-LICENSE /usr/share/doc/ever-pinler/.specify/UPSTREAM-LICENSE
COPY packages/destinations/catalog/LICENSE /usr/share/doc/ever-pinler/packages/destinations/catalog/LICENSE
COPY scripts/image-os-notices.sh /tmp/pinler-os-notices.sh
RUN sh /tmp/pinler-os-notices.sh /usr/share/doc/ever-pinler
USER 101
COPY apps/docs/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /repo/apps/docs/build /usr/share/nginx/html
EXPOSE 8080
