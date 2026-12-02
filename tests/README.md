# Tests

Run `make gate` from the repository root. The gate checks formatting, builds Ashley, and runs the test suites.

| Command | Coverage |
| --- | --- |
| `cargo test --locked --all-targets` | Rust commands, session management, terminal cells, and release checks |
| `make test-integration` | Standalone executable, installation, migration, packages, publisher, and terminal interactions |

The integration suite uses Python 3.9 or later and the standard library. Each test uses a private home directory.
The suite uses local fixtures for downloads and agents. Release publishing tests intercept Git and GitHub commands.
Tests for Zellij, tmux, Mosh, and SSH use local sessions when the corresponding tools are available.
Linux packaging tests require the native Rust musl target and compiler.

The tests compare command output with historical records in `tests/fixtures/parity/commands.json`.
Placeholders represent paths, the temporary project name, and the Ashley version.
The tests also use skill outputs in `tests/fixtures/parity/python.json`.
Terminal snapshots in `src/ui/testdata/` record text, positions, colors, and styles.
Review fixture changes with the behavior they describe.

## Rust coverage

Install the coverage tools with `rustup component add llvm-tools-preview` and `cargo install --locked --version 0.9.2 cargo-llvm-cov`.
Run `scripts/dev/coverage.sh` from the repository root.

The script runs the Rust tests and measures the compiled program during command, pipeline, and terminal integration tests.
It prints the line coverage and writes an LCOV report to `target/coverage/lcov.info`.
The coverage workflow uploads this file as the `rust-coverage` artifact.
