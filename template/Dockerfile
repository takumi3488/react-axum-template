FROM oven/bun:1.5 AS web
WORKDIR /app
COPY . /app
RUN --mount=type=cache,id=bun,target=/root/.bun/install/cache bun install --frozen-lockfile
RUN bun run build

FROM rust:1 AS server
WORKDIR /usr/src/app
COPY . .
RUN cargo build --release

FROM gcr.io/distroless/cc-debian12
WORKDIR /app
COPY --from=web /app/dist /app/dist
COPY --from=server /usr/src/app/target/release/{{PROJECT_NAME}} /app/{{PROJECT_NAME}}
ENTRYPOINT ["/app/{{PROJECT_NAME}}"]
