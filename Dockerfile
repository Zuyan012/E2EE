# Relay saja. PWA dipasang di host lain, supaya relay yang diretas tidak bisa mengganti kode kripto.
FROM rust:1.101-slim-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p clip-relay

FROM debian:bookworm-slim
COPY --from=build /src/target/release/clip-relay /usr/local/bin/clip-relay
ENV CLIP_LISTEN=0.0.0.0 PORT=8080 CLIP_DATA_DIR=/data
EXPOSE 8080
CMD ["clip-relay"]
