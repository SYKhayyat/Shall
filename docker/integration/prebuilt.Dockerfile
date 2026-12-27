# **The one place an integration image gets its `shall` from.**
#
# Every image in this directory used to compile this tree in release inside itself — fat LTO,
# one codegen unit — and that compile was the image build, not a part of it. The binary does
# not depend on the distro running the harness when it is static, so it is built once here and
# handed to every image through `docker/integration/prebuilt/`.
#
#   docker build -f docker/integration/prebuilt.Dockerfile -t shall-it-prebuilt .
#   id=$(docker create shall-it-prebuilt)
#   docker cp "$id:/out/shall" docker/integration/prebuilt/shall
#   docker cp "$id:/out/suite" docker/integration/prebuilt/suite
#   docker rm "$id"
#
# `run.sh` does exactly that before its distro loop; CI can stage the same two files from the
# `build` job's `shall-x86_64-unknown-linux-musl` artefact instead of building them again.
#
# **x86_64-unknown-linux-musl because the result is static.** One binary answers for an image
# whose glibc is older than any builder's (Slackware 15.0) and for one with no glibc at all
# (Alpine). The `suite` binary is the same target for the same reason: it is the argv probe.
#
# **Thin LTO and 16 codegen units are deliberate.** These are test artefacts, not the binaries a
# user downloads; Cargo.toml keeps fat LTO and one codegen unit for those.
FROM ubuntu:24.04 AS build
ENV DEBIAN_FRONTEND=noninteractive
ARG RUST_VERSION=1.97.1
RUN apt-get update && apt-get install -y --no-install-recommends \
      curl ca-certificates build-essential pkg-config musl-tools git \
    && rm -rf /var/lib/apt/lists/*
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain "${RUST_VERSION}" \
    && /root/.cargo/bin/rustup target add x86_64-unknown-linux-musl
ENV PATH="/root/.cargo/bin:${PATH}" \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=musl-gcc \
    CC_x86_64_unknown_linux_musl=musl-gcc \
    CARGO_PROFILE_RELEASE_LTO=thin \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
WORKDIR /src
COPY . /src
RUN --mount=type=cache,id=shall-target-prebuilt,target=/src/target \
    --mount=type=cache,id=shall-cargo-prebuilt,target=/root/.cargo/registry \
    set -eu; \
    mkdir -p /out; \
    cargo build --release --locked --target x86_64-unknown-linux-musl; \
    cp target/x86_64-unknown-linux-musl/release/shall /out/shall; \
    chmod 0755 /out/shall; \
    if p="$(cargo test --release --locked --no-run --test suite \
               --target x86_64-unknown-linux-musl --message-format=json 2>/dev/null \
             | grep '"kind":\["test"\]' | grep -o '"executable":"[^"]*"' | tail -1 \
             | cut -d'"' -f4)" && [ -n "$p" ] && [ -x "$p" ]; then \
        cp "$p" /out/suite; \
        chmod 0755 /out/suite; \
    else \
        echo "prebuilt: the suite binary did not build for musl; images compile it in place"; \
    fi

# A stage with a command, because `docker create` refuses an image with none and `docker cp` is
# the only way to read a file out of an image without buildx.
FROM ubuntu:24.04 AS export
COPY --from=build /out/ /out/
CMD ["/bin/true"]
