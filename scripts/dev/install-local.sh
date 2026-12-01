#!/bin/bash
# Atomically install a locally built executable; never follow an old launcher link.
set -euo pipefail
binary="${1:?binary path required}"
install_dir="${2:?install directory required}"
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ASHLEY_BOOTSTRAP=1 bash "$script_dir/install.sh" --binary "$binary" --install-dir "$install_dir"
if "$install_dir/ash" __setup-shell --check >/dev/null 2>&1; then
    "$install_dir/ash" __setup-shell "$install_dir"
fi
