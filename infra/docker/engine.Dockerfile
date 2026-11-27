FROM rust:1 AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p jinz-wa-engine -j 2 \
 && cp target/release/jinz-wa-engine /jinz-wa-engine

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --no-create-home jinz \
 && mkdir -p /data/wa && chown jinz /data/wa
COPY --from=build /jinz-wa-engine /usr/local/bin/jinz-wa-engine
USER jinz
VOLUME /data/wa
CMD ["jinz-wa-engine"]
