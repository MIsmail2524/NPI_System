# API server and notification worker. Build: docker build -t npi-server .
FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
COPY . .
# Only the server crates are built; the desktop app is not needed here.
RUN cargo build --release --locked -p npi-server -p npi-worker \
 && install -m 0755 target/release/npi-server target/release/npi-worker /usr/local/bin/

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --no-create-home npi
COPY --from=build /usr/local/bin/npi-server /usr/local/bin/npi-worker /usr/local/bin/
USER npi
ENV NPI_BIND_ADDR=0.0.0.0:8080 RUST_LOG=info
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s CMD ["/bin/sh", "-c", "exec 3<>/dev/tcp/127.0.0.1/8080 && printf 'GET /v1/health HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q '\"ok\"' <&3"]
CMD ["npi-server"]
