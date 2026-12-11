# syntax=docker/dockerfile:1.7
#
# ghcr.io/ndnci/codabra: the codabra command in an image of its own static binary, for
# generating projects without installing anything:
#
#   docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" ghcr.io/ndnci/codabra generate
#
# Multi-platform: docker buildx build --platform linux/amd64,linux/arm64 .
# The build runs on the build machine and cross-compiles (pure Rust, linked by rust-lld), never
# under emulation.

ARG RUST_VERSION=1.100

FROM --platform=$BUILDPLATFORM rust:${RUST_VERSION}-alpine AS build
ARG TARGETARCH
WORKDIR /src
RUN set -eux; \
    case "$TARGETARCH" in \
      amd64) echo x86_64-unknown-linux-musl >/target ;; \
      arm64) echo aarch64-unknown-linux-musl >/target ;; \
      *) echo "unsupported architecture $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    rustup target add "$(cat /target)"
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,id=codabra-target-$TARGETARCH \
    set -eux; \
    target="$(cat /target)"; \
    if [ "$target" != "$(rustc -vV | sed -n 's/^host: //p')" ]; then \
      export "CARGO_TARGET_$(echo "$target" | tr a-z- A-Z_)_LINKER=rust-lld"; \
    fi; \
    cargo build --release --locked --target "$target" -p codabra-cli; \
    mkdir -p /out/work; \
    cp "target/$target/release/codabra" /out/

FROM scratch
LABEL org.opencontainers.image.title="Codabra" \
      org.opencontainers.image.description="Describe an application once, in YAML, and generate it in the language you choose" \
      org.opencontainers.image.source="https://github.com/ndnci/codabra" \
      org.opencontainers.image.documentation="https://ndnci.github.io/codabra/guide/installation" \
      org.opencontainers.image.licenses="Elastic-2.0"
COPY --from=build /out/codabra /usr/local/bin/codabra
COPY --from=build /out/work /work
COPY LICENSE /usr/share/doc/codabra/LICENSE
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/codabra"]
CMD ["--help"]
