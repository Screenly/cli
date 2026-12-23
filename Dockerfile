# syntax=docker/dockerfile:1

# Multi-arch image (linux/amd64 and linux/arm64), built natively per
# architecture. The binary is not compiled or downloaded here: the workflow
# that builds the image first puts the static musl binary for the target
# architecture at dist/<TARGETARCH>/screenly, so the image ships exactly the
# binary that was published (and signed/attested) on the GitHub release.
#
# To build locally, e.g. for arm64:
#   mkdir -p dist/arm64
#   gh release download <tag> -R Screenly/cli \
#     -p screenly-cli-aarch64-unknown-linux-musl.tar.gz -O - | tar xz -C dist/arm64
#   docker buildx build --platform linux/arm64 -t screenly/cli:local .
FROM alpine:3

ARG TARGETARCH
COPY dist/${TARGETARCH}/screenly /usr/bin/screenly

ENTRYPOINT ["/usr/bin/screenly"]
