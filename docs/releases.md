# Binary release development

This branch builds the standalone `ash` executable in Rust. It includes the terminal interface, agent execution, history, sessions, installation, and updates.
The Go implementation supplies reference behavior for comparison tests. Release users need only the executable.

## Verification

| Command | Checks |
| --- | --- |
| `make gate` | Formatting, lint, workflow validation, all tests, build and binary integration |
| `make test` | Rust unit and release tests, Go reference checks, and integration tests |
| `make test-go` | Go tests with race detection and aggregate coverage ≥70%, then vet |
| `make build` | Native Rust executable at `build/ash` |
| `make test-integration` | Built binary, no-runtime execution, archive contents, checksum installation and failure preservation; builds the executable first |
| `make go-build` | Go reference executable at `build/ash-go` |
| `make go-dist` | All four macOS/Linux × arm64/amd64 release packages |
| `make package PLATFORM=linux ARCH=amd64` | One selected binary archive plus checksum |

Linux release archives use musl for static linking. Install the matching Rust musl target and musl compiler for native Linux packaging.
For Linux cross-compilation from macOS, install the Rust target, Zig, and `cargo-zigbuild`. macOS targets require the Apple SDK and linker.

`tests/fixtures/parity/python.json` freezes Python outputs for every bundled skill and
prompt, custom inheritance/globs/resources, representative Jinja templates and
project detection. These are frozen historical inputs, tested directly by Go; the
old runtime and fixture generators are removed. Review any intentional fixture
change alongside the corresponding implementation and regression tests.
Do not regenerate fixtures just to make failing Go tests pass.

The gate runs on macOS and Linux in GitHub Actions. Local verification only runs
native executables; cross-compilation checks the other targets compile but does
not replace testing those architectures on hardware. Workflow tests and command
doubles do not publish real tags or authenticate coding agents.

## Artifacts and installation

Each package is `ashley-X.Y.Z-OS-ARCH.tar.gz`, containing `ash` and `LICENSE`.
A matching `.tar.gz.sha256` verifies the downloaded archive. Assets are embedded
from the source tree at compile time; no Python sources or checkout are needed.

After publication, install the Rust release with the following command.

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/install.sh | \
  bash -s -- --version 2.0.0
```

Without a version argument, the installer selects the latest stable tag. Use `--version` to select a published Rust prerelease.
Use `ASHLEY_VERSION`, `ASHLEY_INSTALL_DIR`, and `ASHLEY_REPO` to set the version, installation directory, and release repository.
The installer verifies the archive checksum, version, and Rust runtime before replacing the executable.
Use `make build` to test a local build before publication.

## Python and Go migration

The remote installer backs up the previous Python or Go launcher.
For checkout launchers, it imports missing user files and updates existing agent skill links before replacing the launcher.
For standalone Go installations, the Rust executable uses the same data files.
The offline helper accepts a locally built Rust executable. See [Migrating from Python or Go](../README.md#migrating-from-python-or-go).

## Publishing

The repository skill lives at `.agents/skills/publish-release/SKILL.md`, with a
Claude-compatible link. Publishing is a maintainer operation, not an installation
step. It requires Rust, Cargo, Go, Make, Bash, Git and authenticated GitHub CLI on the maintainer
machine; none are included in the release downloads.

1. Merge tested implementation and changelog changes to `main`.
2. Choose a version. Stable `X.Y.Z` is refused until every parity group is complete.
   Experimental versions use `X.Y.Z-alpha.N`, `X.Y.Z-beta.N`, or `X.Y.Z-rc.N`.
3. Commit the dated changelog section and leave an empty Unreleased section.
4. Write release notes to a temporary Markdown file, then run:
   `make publish V=X.Y.Z NOTES=/absolute/path/notes.md YES=1`.
5. Monitor `.github/workflows/release.yaml`. It checks the release version and tag, reruns the full gate, builds all four platforms, verifies
   checksums, retains draft notes, and publishes only the complete artifact set.

Omit `YES=1` to prepare versions and run checks without committing or pushing.
The script refuses a non-main branch, stray changes, a preexisting tag, or a branch
behind origin/main. If remote mutation fails partway through, inspect the tag and
draft before retrying. Re-run a failed Actions build for an existing correct tag;
never force-move a public version tag. `make release-check TAG=vX.Y.Z` runs local
identity/parity validation without publishing.

The source branch stays public on GitHub, including GitHub's automatic source
archive links. The supported end-user installation path downloads the binary
artifacts rather than those source archives.
