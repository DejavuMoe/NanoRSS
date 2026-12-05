# syntax=docker/dockerfile:1
#
# Builder: mise installs the exact toolchain from mise.toml (rust, node, pnpm,
# zig, cargo-zigbuild), so local, CI and image builds use identical versions.
# It runs on the build platform and cross-compiles a static musl binary for
# the target platform; no QEMU emulation is needed.
#
# Runtime: distroless static (Debian 13), nonroot, no shell.
# Both base images are pinned by digest and written straight into their FROM
# lines: Dependabot does not update images given through ARG defaults.
#
# BINARY_SOURCE=prebuilt skips compilation and packages binaries that CI
# already built (dist/<arch>/nanorss plus an empty dist/<arch>/data/).

ARG BINARY_SOURCE=build

FROM --platform=$BUILDPLATFORM jdxcode/mise:2026.11.15-debian@sha256:4b05b10dd18507d895a0e8eb6db1a0bd160809dbb288b04914ce1b22dbdd40a9 AS build
ENV MISE_YES=1 \
    MISE_FETCH_REMOTE_VERSIONS_TIMEOUT=60s \
    CARGO_TERM_COLOR=never
WORKDIR /src

# 0. Host C toolchain: cargo links build scripts and proc-macros for the build
#    platform with `cc`; the musl target itself is linked by zig.
RUN apt-get update \
 && apt-get install -y --no-install-recommends gcc libc6-dev \
 && rm -rf /var/lib/apt/lists/*

# 1. Toolchain (cached until mise.toml changes)
COPY mise.toml ./
RUN mise trust ./mise.toml && mise install

# 2. Frontend dependencies, then build
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml web/
RUN mise exec -- pnpm -C web install --frozen-lockfile
COPY web/ web/
RUN mise exec -- pnpm -C web build

# 3. Backend: static binary for the target architecture
COPY .cargo/ .cargo/
COPY Cargo.toml Cargo.lock build.rs ./
COPY migrations/ migrations/
COPY src/ src/
ARG TARGETARCH
RUN case "${TARGETARCH}" in \
      amd64) target=x86_64-unknown-linux-musl ;; \
      arm64) target=aarch64-unknown-linux-musl ;; \
      *) echo "unsupported TARGETARCH=${TARGETARCH}" >&2; exit 1 ;; \
    esac \
 && mise exec -- cargo zigbuild --release --locked --target "${target}" \
 && install -D -m 0755 "target/${target}/release/nanorss" /out/nanorss \
 && install -d -m 0700 /out/data

FROM scratch AS prebuilt
ARG TARGETARCH
COPY dist/${TARGETARCH}/ /out/

FROM ${BINARY_SOURCE} AS binary

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5
COPY --from=binary --chmod=0755 /out/nanorss /nanorss
# Pre-create /data owned by nonroot so a fresh named volume inherits it.
COPY --from=binary --chown=65532:65532 /out/data /data
ENV NANORSS_LISTEN=0.0.0.0:8080 \
    NANORSS_DATA_DIR=/data
USER 65532:65532
EXPOSE 8080
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD ["/nanorss", "healthcheck"]
ENTRYPOINT ["/nanorss"]
CMD ["serve"]
