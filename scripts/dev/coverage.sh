#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
export CARGO_TARGET_DIR="$PWD/target/coverage"
coverage_env=$(cargo llvm-cov show-env --sh)
eval "$coverage_env"

cargo llvm-cov clean --workspace
cargo test --locked --all-targets
cargo build --locked --bin ash
ASHLEY_TEST_BINARY="$CARGO_TARGET_DIR/debug/ash" PYTHONPATH="$PWD/tests/integration" \
    python3 -B -m unittest -v test_binary test_pipeline test_terminal

report="$PWD/target/coverage/lcov.info"
cargo llvm-cov report --lcov --output-path "$report"
awk -F: '/^LF:/ { total += $2 } /^LH:/ { hit += $2 }
    END {
        if (!total) exit 1
        printf "Covered %d of %d lines (%.1f%%)\n", hit, total, 100 * hit / total
    }' "$report"
