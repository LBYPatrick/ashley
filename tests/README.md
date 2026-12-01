# Tests

Run `make gate` from the repository root. The gate checks formatting, runs tests, and builds the executable.
Linux integration tests package a release. Install the Rust musl target and musl compiler for the host architecture.

| Command | Coverage |
| --- | --- |
| `cargo test --locked --all-targets` | Rust commands, runtime functions, terminal screens, and release helper |
| `make test-go` | Go reference tests, race detection, coverage, and static checks |
| `make test-integration` | Built Rust executable, real terminals, Go comparisons, release archives, installation, and migration |

Rust tests compare terminal cells with reference screens in `src/ui/testdata/`.
The Settings screens include the Rust reset controls. The other screens retain the Go reference output.
The tests check text, geometry, colors, and styles at different terminal sizes.
Integration tests in `tests/integration/` also run the executable in isolation and check skill installation for all five agents.

Go unit tests live beside the reference packages in `internal/`. Publisher tests live in `scripts/release/`.
The file `tests/fixtures/parity/python.json` records outputs from the former Python runtime.
Review changes to reference files with the corresponding behavior changes.

To export Go reference screens, run the following command.

```sh
ASHLEY_UI_EXPORT="$PWD/test-results/ui" go test ./internal/tui
```

Use `make clean` to remove disposable build and test outputs.
