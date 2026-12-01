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

After a release exists:

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/install.sh | bash
# Explicit experimental release, without replacing the regular ash installation:
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/install.sh | \
  bash -s -- --version 0.4.0-alpha.1 --install-dir "$HOME/.local/ashley-experimental/bin"
```

The prerelease version above is an example, not a currently published release.
The installer defaults to the latest stable tag. `ASHLEY_VERSION`,
`ASHLEY_INSTALL_DIR`, and `ASHLEY_REPO` provide equivalent configuration; a fork
can set `ASHLEY_REPO=owner/repository`. A corrupt download or wrong binary version
leaves the previous executable intact. The remote installer downloads release
binaries; `make install` builds and copies a standalone executable locally.

## Python migration rollout

`scripts/remote-install.sh` automatically upgrades existing Python installations
through the binary installer, including user skill import and launcher backups.
The standalone `scripts/migrate-python.sh` remains an offline recovery option.
Legacy Python tags have no binary assets. The migration command and offline
`--binary` path are documented in the [README](../README.md#migrating-from-python).
The script uses `ash install --legacy-root CHECKOUT --skills-only` to recognize
links owned by that particular old checkout, import user files, and replace the
launcher after setup succeeds. It never invokes the old Python environment.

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
