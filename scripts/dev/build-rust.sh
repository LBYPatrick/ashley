#!/bin/bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
host="$(rustc -vV | awk '/^host:/ { print $2 }')"
arch="${2:-}"
platform="${1:-}"
case "$arch" in
    "") cpu="${host%%-*}" ;;
    arm64) cpu=aarch64 ;;
    amd64) cpu=x86_64 ;;
    *) echo "Unsupported architecture: $arch" >&2; exit 1 ;;
esac
case "$platform" in
    "") target="$cpu-${host#*-}" ;;
    linux) target="$cpu-unknown-linux-${ASHLEY_LINUX_ABI:-gnu}" ;;
    darwin) target="$cpu-apple-darwin" ;;
    windows) target="$cpu-pc-windows-gnu" ;;
    *) echo "Unsupported platform: $platform" >&2; exit 1 ;;
esac
suffix=""
[[ "$target" != *windows* ]] || suffix=".exe"
output="${3:-build/ash$suffix}"
target_dir="${CARGO_TARGET_DIR:-target}"
if [[ "$target" == "$host" ]]; then
    cargo build --bin ash --release --locked --target-dir "$target_dir"
    executable="$target_dir/release/ash$suffix"
else
    if [[ "$target" == *linux* && ( "$host" != *linux* || "$cpu" != "${host%%-*}" ) ]] && command -v cargo-zigbuild >/dev/null; then
        cargo zigbuild --bin ash --release --locked --target "$target" --target-dir "$target_dir"
    else
        cargo build --bin ash --release --locked --target "$target" --target-dir "$target_dir"
    fi
    executable="$target_dir/$target/release/ash$suffix"
fi
mkdir -p "$(dirname "$output")"
temporary="$(mktemp "$(dirname "$output")/.ash-build-XXXXXX")"
trap 'rm -f "$temporary"' EXIT
install -m 0755 "$executable" "$temporary"
mv -f "$temporary" "$output"
