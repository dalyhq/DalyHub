# syntax=docker/dockerfile:1.7
# Сервер, очередь задач и сайт в одном образе. Собирается и на ARM64, и на x86-64.
#   docker build -f infra/Dockerfile -t dalyhub .

FROM oven/bun:1.2.21 AS web
WORKDIR /src/apps/web
COPY apps/web/package.json apps/web/bun.lock ./
RUN bun install --frozen-lockfile --ignore-scripts
COPY apps/web ./
COPY locales /src/locales
RUN bunx nuxt prepare && bun run build

FROM rust:1.100-slim-trixie AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Фразы сервера вшиваются при сборке
COPY locales ./locales
# Зависимости и сборка лежат в кеше docker: правка кода пересобирает только его
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked -p dalyhub-server \
 && install -D -t /out target/release/dalyhub

FROM debian:trixie-slim
LABEL org.opencontainers.image.title="DalyHub" \
      org.opencontainers.image.description="Центр домашней экосистемы Daly" \
      org.opencontainers.image.licenses="PolyForm-Noncommercial-1.0.0"
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tini \
 && rm -rf /var/lib/apt/lists/* \
 && install -d -m 1777 /data
COPY --from=server /out/ /usr/local/bin/
COPY --from=web /src/apps/web/.output/public /srv/web
COPY LICENSE.md /usr/share/doc/dalyhub/
ENV DALYHUB_STATIC_DIR=/srv/web \
    DALYHUB_DATA_DIR=/data \
    DALYHUB_LISTEN=0.0.0.0:8300
USER 1000:1000
EXPOSE 8300
HEALTHCHECK --interval=15s --timeout=5s --start-period=20s --retries=5 CMD ["dalyhub", "healthcheck"]
ENTRYPOINT ["/usr/bin/tini", "--"]
CMD ["dalyhub"]
