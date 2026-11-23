# The framework's cross image, plus the one tool this app needs on top of it.
#
# flipctl-slint's `ci/cross.Dockerfile` is a Rust toolchain and an aarch64 cross gcc, and
# nothing else: nothing in flipctl links a C library or generates code at build time. This
# app's `radiomodem` crate compiles its protobuf schema in a build script, which wants
# `protoc`, so the image is theirs with that one package added.
#
# `FROM flipctl-cross` rather than the same `FROM rust:latest` upstream: the base is built
# from the framework's own file first, so a change upstream is a change here. Deriving is
# what keeps the two in step, and the tag is what build.sh builds the base as.

FROM flipctl-cross

# protoc: `radiomodem` compiles its schema in a build script.
# cmake and ninja: Codec2's own build, which is a C project and has no cargo in front of it.
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
        protobuf-compiler cmake ninja-build \
 && rm -rf /var/lib/apt/lists/*
