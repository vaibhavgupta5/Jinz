FROM rust:1 AS build
WORKDIR /src
COPY . .
# Cache downloads and build output between builds. Two jobs keeps memory use modest.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p jinz-api -j 2 \
 && cp target/release/jinz-api /jinz-api

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --no-create-home jinz
COPY --from=build /jinz-api /usr/local/bin/jinz-api
USER jinz
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=3s --start-period=10s \
  CMD curl -fsS http://localhost:8080/health || exit 1
CMD ["jinz-api"]
