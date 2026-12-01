#!/bin/bash
# Run the workflow validator without installing a development toolchain.
set -euo pipefail
if command -v actionlint >/dev/null 2>&1; then
    exec actionlint -shellcheck= -pyflakes=
fi

version=1.7.7
case "$(uname -s)/$(uname -m)" in
    Darwin/arm64) target=darwin_arm64; digest=2693315b9093aeacb4ebd91a993fea54fc215057bf0da2659056b4bc033873db ;;
    Darwin/x86_64) target=darwin_amd64; digest=28e5de5a05fc558474f638323d736d822fff183d2d492f0aecb2b73cc44584f5 ;;
    Linux/aarch64) target=linux_arm64; digest=401942f9c24ed71e4fe71b76c7d638f66d8633575c4016efd2977ce7c28317d0 ;;
    Linux/x86_64) target=linux_amd64; digest=023070a287cd8cccd71515fedc843f1985bf96c436b7effaecce67290e7e0757 ;;
    *) echo "Install actionlint to validate workflows on this platform." >&2; exit 1 ;;
esac
cache="build/tools/actionlint-$version-$target"
if [[ ! -x "$cache" ]]; then
    mkdir -p build/tools
    stage="$(mktemp -d build/tools/actionlint.XXXXXX)"
    trap 'rm -rf "$stage"' EXIT
    curl -fsSL --retry 3 "https://github.com/rhysd/actionlint/releases/download/v$version/actionlint_${version}_$target.tar.gz" -o "$stage/archive"
    if command -v sha256sum >/dev/null; then
        hash="$(sha256sum "$stage/archive")"
    else
        hash="$(shasum -a 256 "$stage/archive")"
    fi
    [[ "${hash%% *}" == "$digest" ]] || { echo "Invalid actionlint archive checksum." >&2; exit 1; }
    tar -xzf "$stage/archive" -C "$stage" actionlint
    mv "$stage/actionlint" "$cache"
fi
"$cache" -shellcheck= -pyflakes=
