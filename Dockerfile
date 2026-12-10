# The server and the built web client in one image.

FROM rust:1.97-slim-trixie AS rust
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends build-essential pkg-config ca-certificates curl \
 && rustup target add wasm32-unknown-unknown \
 && cargo install wasm-pack --version 0.15.0 --locked
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY vendor vendor
RUN cargo build --release --locked -p pp-office-server \
 && wasm-pack build crates/wasm --target web --release --out-dir /wasm --out-name pp_office

FROM node:24-trixie-slim AS web
RUN npm install -g bun@1.4.5
WORKDIR /src/web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web ./
# The build checks the editor's schema against these.
COPY crates/text/tests/fixtures ../crates/text/tests/fixtures
COPY --from=rust /wasm src/wasm
RUN bun run build

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 pp && install -d -o pp /data /backups
COPY --from=rust /src/target/release/pp-office-server /usr/local/bin/
COPY --from=web /src/web/dist /srv/web
COPY LICENSE vendor/README.md /usr/share/doc/pp-office/
# The fonts built into the server, for thumbnails.
COPY crates/thumb/fonts/LICENSE.txt /usr/share/doc/pp-office/thumbnail-fonts.txt
COPY deploy/backup.sh /usr/local/bin/pp-office-backup
ENV PP_OFFICE_ADDR=0.0.0.0:8787 PP_OFFICE_DATA=/data PP_OFFICE_WEB_DIR=/srv/web
USER pp
EXPOSE 8787
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=3s CMD curl -fsS http://127.0.0.1:8787/api/health || exit 1
CMD ["pp-office-server"]
