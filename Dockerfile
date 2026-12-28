ARG PINLER_RUNTIME_TREE=srv
FROM node:26.15.0-bookworm-slim AS source-input
ARG PINLER_RUNTIME_TREE
WORKDIR /srv
COPY . .
RUN case "$PINLER_RUNTIME_TREE" in \
      srv) test ! -e apps/web/public/source || { echo "Source downloads require the redistribution profile." >&2; exit 1; } ;; \
      redistribution) node scripts/prepare-source-offer.mjs ;; \
      *) echo "Unknown runtime tree: $PINLER_RUNTIME_TREE" >&2; exit 1 ;; \
    esac

FROM node:26.15.0-bookworm-slim AS build
ARG PINLER_RUNTIME_TREE
ARG NPM_CONFIG_REGISTRY=https://registry.npmjs.org/
WORKDIR /srv
RUN npm install --global pnpm@12.29.0
COPY --from=source-input /${PINLER_RUNTIME_TREE}/ /srv/
RUN pnpm install --frozen-lockfile && pnpm build

FROM build AS runtime-files
ARG PINLER_RUNTIME_TREE
RUN case "$PINLER_RUNTIME_TREE" in \
      srv) ;; \
      redistribution) bash scripts/prepare-redistribution.sh ;; \
      *) echo "Unknown runtime tree: $PINLER_RUNTIME_TREE" >&2; exit 1 ;; \
    esac

FROM node:26.15.0-bookworm-slim
ARG PINLER_RUNTIME_TREE
ENV NODE_ENV=production NEXT_TELEMETRY_DISABLED=1
WORKDIR /srv
COPY --from=runtime-files --chown=node:node /${PINLER_RUNTIME_TREE}/ /srv/
RUN node scripts/image-notices.mjs runtime /usr/share/doc/ever-pinler \
    && sh scripts/image-os-notices.sh /usr/share/doc/ever-pinler \
    && cp LICENSE NOTICE CREDITS.md /usr/share/doc/ever-pinler/ \
    && cp -R LICENSES /usr/share/doc/ever-pinler/ \
    && cp --parents .specify/UPSTREAM-LICENSE packages/destinations/catalog/LICENSE /usr/share/doc/ever-pinler/
USER node
CMD ["node", "apps/api/dist/main.js"]
