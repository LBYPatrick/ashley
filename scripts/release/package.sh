#!/bin/bash
# Build one self-contained release archive. No interpreter or checkout is shipped.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
platform="${1:-$(uname -s | tr '[:upper:]' '[:lower:]')}"
arch="${2:-$(uname -m)}"
case "$arch" in x86_64) arch=amd64 ;; aarch64) arch=arm64 ;; esac
case "$platform/$arch" in
    darwin/arm64 | darwin/amd64 | linux/arm64 | linux/amd64) ;;
    *) echo "Unsupported release platform: $platform/$arch" >&2; exit 1 ;;
esac
version="$(tr -d '[:space:]' < VERSION)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[a-z]+\.[0-9]+)?$ ]] || { echo "Invalid VERSION" >&2; exit 1; }
archive="ashley-$version-$platform-$arch.tar.gz"
mkdir -p dist
staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT
ASHLEY_LINUX_ABI=musl bash scripts/dev/build-rust.sh "$platform" "$arch" "$staging/ash"
# Older Ashley updaters accept only ash and LICENSE in an archive.
{ cat LICENSE; echo; cat LICENSE-Lobe-Icons; } > "$staging/LICENSE"
COPYFILE_DISABLE=1 tar -czf "dist/$archive" -C "$staging" ash LICENSE
(
    cd dist
    if command -v sha256sum >/dev/null; then
        sha256sum "$archive" > "$archive.sha256"
    else
        shasum -a 256 "$archive" > "$archive.sha256"
    fi
)
echo "dist/$archive"
