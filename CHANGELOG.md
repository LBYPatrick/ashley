# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [2.3.0] - 2026-12-30

### Added

- All 14 bundled skills now guide the main agent to select `single`, `parallel`, `review`, or `arena` for each step.
- The main agent can request an independent review or compare two solutions against the same criteria when agent tools permit.

### Changed

- `a-debug` now checks the same steps and inputs before and after a fix. It reports any behavior that it cannot verify.

## [2.2.0] - 2026-12-15

### Added

- Ashley now supports Hermes Agent, Antigravity CLI, Qwen Code, and Qoder CLI for runs, pipelines, and session history.
- Use `--hermes`, `--antigravity`, `--qwen`, or `--qoder` to select an agent. You can also select it in **Settings**.

### Changed

- `ash install --all` and `ash upgrade --all` now include all nine agents. `ash install --both` still selects Claude Code and Codex.

## [2.1.0] - 2026-12-10

### Added

- Add Hindi, Spanish (Spain), Spanish (Latin America), Italian, French, Brazilian Portuguese, Polish, German, and Danish to the terminal interface.

## [2.0.0] - 2026-12-01

### Added

- Settings now includes **Reset Item** and **Reset All**. Press `r` to restore one default. Press `Shift+R` to restore all defaults after confirmation.

### Changed

- About shows the installed version, default agent, skill count, and project address. Click **Copy URL** or press `c` to copy the address.
- Settings shows both colors in two-tone palettes. Saving a choice keeps the choice list open.
- New Run and Settings adapt to wide, tall, and compact terminals. Resizing preserves the current task and selection.
- The build and test suite no longer require the Go implementation or toolchain.
- Ashley now uses Rust for the command line, terminal interface, and agent sessions.
- The installer migrates existing Python and Go installations to the Rust executable and retains user data.

## [1.8.0] - 2026-11-30

### Added

- Press `f` in Activity to switch between all, running, and finished sessions. Activity shows all sessions by default. Choose a different default in Settings.
- Ashley now shows brief notifications for actions such as stopping a session or installing skills. Notifications appear at the bottom center by default. Choose from six positions in Settings.

## [1.7.0] - 2026-11-20

### Added

- Add searchable keyboard shortcut help and Standard, Full, and Off shortcut bar settings. Activity shows keys to rename, stop one session, or stop all sessions.
- Add English, Simplified Chinese, Korean, Japanese, and Vietnamese to Settings. Ashley uses the saved choice, then the terminal language, then English.
- Add a checklist in Library to install or remove community skill bundles. Ashley tracks the skill links it manages.
- Offer to append missing settings to the active shell's startup file. Detect tools already available on PATH, including tools installed through Homebrew.

### Changed

- Combine running sessions and past conversations in Activity. Attach or resume with Enter from the same list.
- Offer the recommended Emil Kowalski, Modern Web Guidance, and Find Skills bundles together during interactive agent setup.

### Fixed

- Update the existing history entry with the new session ID when a conversation resumes. Keep saved logs accessible by their original session IDs.

## [1.6.1] - 2026-11-02

### Fixed

- Resume finished sessions with Enter through their linked history entry. Use `L` to open session logs.

## [1.6.0] - 2026-11-02

### Added

- Add About Ashley with the installed version, project address, and license. Open it from Home or the command palette.
- Add shared instructions for multiple agents to every bundled skill and installed skill launch. Divide independent work by business domain and verify the combined results.
- Add directory search to Sessions and History, with retained search state, visible paths, and CLI `--cwd` filters.

### Changed

- Redesign the Activity sidebar with consistent widths, a single search row, and spaced task rows. Move bulk controls into an Actions menu.
- Prefer WeasyPrint for PDF deliverables. Install it when needed and inspect the rendered pages before delivery.
- Rename `a-claudemd` to `a-agentsmd`. Generate project instructions in `AGENTS.md`.

### Fixed

- Send shared wording and PDF rules directly to agents for skill launches, including installed skill triggers.
- Improve confirmation dialog contrast, focus visibility, and small-terminal layout. Support scrolling through long warnings.
- Require confirmation before stopping hidden sessions when search results are empty. Preserve Activity search when returning from session logs.

## [1.5.0] - 2026-10-15

### Added

- Show filled circles for active sessions and empty circles for finished sessions. Keep time since session creation visible in short terminals.
- Add visible Kill all and Clean dead controls, mouse actions, and a `D` cleanup shortcut. Expose both actions in the command palette.

### Changed

- Require ASD-STE100 wording for documentation and messages to the user in all built-in skills.
- Prefer Vite+ for new web tooling, with pnpm as the fallback. Use Oxlint with both paths and retain required framework checks.

### Fixed

- Keep session navigation responsive by loading status and previews in the background. Batch status queries and discard previews for a different selection.
- Keep useful output when a timer refresh arrives during a slow read. Limit tmux command duration and prevent negative elapsed times.
- Correct cleanup descriptions to state that logs are retained. Correct the generated a-rebase skill's YAML description.

## [1.4.0] - 2026-10-06

### Added

- Show persistent Zellij shortcut hints and a mode-aware status bar, add scrollback search, and create a starter configuration on install/run only when no user configuration exists.

- Add optional `ash run -n/--name` session labels, editable in the TUI and persisted in SQLite history and session metadata.

- Add native conversation tracking and history resume for Claude Code, Codex, Grok, OpenCode, and Kilo through `ash history resume ID` and Enter in the history browser.

### Changed

- Use Zellij for new sessions with verified automatic installation, private keybindings, persistent PTY logs, and compatibility with existing tmux sessions.

- Replace F1–F5 workspace shortcuts with Ctrl+1–5, supporting enhanced terminal keyboard reporting and keeping all five tabs tappable on narrow screens.

- Align TUI content to a shared grid with ruled panel headings. Replace Clear with Auto, the default mode: follow terminal brightness and fall back to Dark when unavailable. Load saved Clear preferences as Auto.

- Rebuild the TUI around a multiline task composer, task-focused Home with recent conversations, Activity tabs, and a unified skill Library. Preserve drafts and browsing context across navigation, add a compact detail view, and confirm destructive actions.
- Expand Go coding and formatting guidance using Google's style guide, prefer Go for standalone scripts, and require Domain Driven Design boundaries for backend servers.

### Fixed

- Detect and conditionally install Zellij during `ash update`, including already-current and agent-upgrade-skipping updates, while keeping `--check` read-only and preserving existing Zellij configuration.

- Send remote clipboard requests through OSC 52, preserve terminal resize detection, accept separate space events in command searches, and focus task input after palette navigation. Add real SSH/Mosh transport and Zellij interaction coverage.
- Isolate the CLI usage-error test so test runs cannot create sessions in the user's environment.

- Explicitly enable Codex Full Access alongside YOLO for DSP and AFK modes, including `--leon`.
- Forward both mouse wheel directions to mouse-aware agents and retain tmux scrollback for other applications.
- Enable application clipboard requests through tmux's server-wide clipboard setting and document copy-mode paste behavior.

## [1.3.0] - 2026-09-14

### Added

- Add Clear mode alongside Dark and Light, defaulting to the terminal background when no valid mode is saved. Preserve existing preferences and adapt selections, panels, inputs, and scrollbars for transparency.

### Changed

- Show a download progress bar during interactive binary installation; keep redirected and CI output quiet.

## [1.2.0] - 2026-09-13

### Added

- Add a Skills.sh page to the TUI hub and command palette for finding, adding, listing, removing, checking, and updating skills, plus community-bundle setup with native prompts and readable command output.
- Automatically migrate Python checkouts through the normal remote installer, preserving custom skills, agent links, settings, and history; back up legacy launchers and repair recognized PATH wrappers.

### Fixed

- Skip optional community-bundle setup and installation-profile prompts during `ash update`; refresh existing Ashley skills without replaying first-install choices.

## [1.1.0] - 2026-09-13

### Added

- Add `ash skills` to forward native skills.sh commands, with dependency detection, installation confirmation, and immediate PATH refresh for npm and pnpm on macOS and Linux.
- Offer all skills from `emilkowalski/skills` plus `find-skills` during installation, targeting the agents selected for Ashley.
- Add optional JSON installation profiles via `ASHLEY_AUTOMATED_CONFIG` and `ASHLEY_AUTOMATED=1`, with explicit agent and dependency choices, validation before launcher replacement, and no interactive prompts.
- Add `ASHLEY_INSTALL_SKILLS=1` to opt into Skills CLI setup; default binary installation continues to skip it.

## [1.0.1] - 2026-09-08

### Fixed

- Organize CLI output with consistent headings, aligned summaries, responsive tables, and terminal-only color; keep JSON, prompts, and raw logs usable in pipelines.
- Replace noisy per-file installation output with per-agent totals and a persistent full log. Add `ash install --verbose` and keep vendor prompts visible within their own section.
- Regenerate installed prompts on every install and replace local edits and conflicting skill paths. Source definitions remain customizable, migration backups remain available, and TUI Sync retains its complete log.
- Group binary bootstrap output and show actionable PATH instructions after setup.

## [1.0.0] - 2026-09-08

### Changed

- Make Ashley development, testing, and release validation Go-only, retaining frozen compatibility fixtures and full binary, terminal, installer, migration, and publishing regression coverage.
- Support explicit `GOOS`, `GOARCH`, and `BUILD_OUTPUT` overrides in `make build`; document direct Go builds and Windows/WSL runtime limits.

### Removed

- Remove the stale Python Ashley implementation, packaging metadata, reference test/capture tools, uv bootstrap, and Python Makefile/CI commands. Keep the Python-to-Go migration script and active Python coding templates.

## [0.4.0] - 2026-09-08

### Added

- Ship standalone Go binaries for macOS and Linux on arm64 and amd64, with embedded skills, components, and resources; no Python, uv, Go, or checkout is needed on user systems.
- Add a Python-to-Go migration script with verified downloads or offline binary input, launcher/data backups, custom-skill import, and replacement only after successful setup.
- Support Grok Build, OpenCode, and Kilo Code alongside Claude Code and Codex across installation, invocation, pipelines, settings, and upgrades.
- Add a guided skill creator with workflow/resource selection and advanced JSON editing, including persistent custom packages without a checkout.
- Add checksum-verified installation and binary updates, four-platform release builds, GitHub Actions, and a publish-release skill.
- Add a full Makefile gate covering Python reference regressions, generation parity, Go race/coverage/vet checks, and binary/package/migration integration tests.

### Changed

- Replace the Python user runtime with Go while preserving skills, templates, configuration, preferences, SQLite history, pipelines, hooks, tmux sessions, and interactive workflows.
- Polish every TUI page with responsive browser panels, aligned prompt controls, compact settings, readable logs, and a command palette.
- Combine generation and installation into Sync for every detected agent. Every Sync activation runs again and retains the full per-file and per-agent log.
- Select Rust for edge workloads requiring extreme performance, Python for ML/data work when lower runtime performance is acceptable, and Go for other unspecified backends. Default unspecified web frontends to Vue + TypeScript + Vite while retaining React references.
- Group tests, fixtures, release tooling, and migration documentation into dedicated folders, and expand `make clean` to remove development artifacts.

### Fixed

- Capture tmux mouse-wheel scrolling instead of forwarding arrow keys to coding agents, including when reattaching sessions.
- Fix npm executables such as `codex.js` under the Homebrew prefix being mistaken for Homebrew formulae.
- Fix Settings freezes and ANSI styling spills; retain analytics gradients, complete session details, readable logs, and access to older history pages.
- Respect explicit Normal permissions when automatic permissions are configured, and retain agent selections during bootstrap installation.

## [0.3.0] - 2026-08-03

### Added

- Support [OpenAI Codex](https://developers.openai.com/codex) alongside Claude Code as a coding-agent backend; the same generated skills install unchanged for either agent (`~/.claude/skills` and `~/.codex/skills` both read `SKILL.md`)
- Ask which coding agent to set up on first install, with `--claude` / `--codex` / `--both` (or `AGENT=` / `ASHLEY_AGENT=`) to skip the question
- Save the chosen agent as an Ashley preference in `~/.ashley/prefs.json`, configurable later via `ash agent <name>` or the TUI Settings screen
- Add `-c` / `--claude` and `-o` / `--codex` to `ash run` and `ash pipe` to override the agent for a single invocation
- Map every run mode onto Codex's equivalent flags: DSP → `--dangerously-bypass-approvals-and-sandbox`, AUTO → `--sandbox workspace-write --ask-for-approval never`, AFK → DSP plus the autonomous-operation instructions
- Add `scripts/install_codex.sh` for native Codex CLI installation
- Track the coding agent per invocation in the history database and break usage down by agent in `ash history stats` and the TUI Stats screen, with `--agent` to filter
- Add `ash upgrade` to detect and update the coding-agent CLIs: Homebrew installs are upgraded with `brew upgrade` (or `brew upgrade --cask`), an installed agent is asked to update itself (`claude update` / `codex update`), and a missing agent — or one whose own updater refuses, as an npm install would — falls back to the vendor's native installer; npm and pnpm are never invoked
- Check for a new version before downloading anything, so re-running `ash upgrade` or `ash update` on an up-to-date agent costs a version check rather than a full reinstall
- Detect an agent's install source by resolving its binary out of Homebrew's `Cellar`/`Caskroom`, so no network call or package-name guessing is needed
- Add `--all` and `--check` to `ash upgrade`, plus a `make upgrade` target (`AGENT=claude|codex`)
- Accept `--force` / `--upgrade` in `scripts/install_claude.sh` and `scripts/install_codex.sh` so the native installers reinstall in place instead of exiting early
- Upgrade the agent CLIs as the final step of `ash update`, covering whichever agents have Ashley skills linked; set `SKIP_TOOL=true` (or `1`/`yes`) to skip it

### Changed

- Rename the Settings screen to "Preferences" and add a coding-agent picker above the appearance controls
- Record the coding agent on each detached session and show it in the `ash run --detached` summary
- `ash install` now reinstalls for whichever agents already have skills instead of re-asking, so `ash update` stays non-interactive
- Honour `CLAUDE_CONFIG_DIR` and `CODEX_HOME` when locating an agent's skills directory
- Migrate existing history databases in place on the next run, adding the `agent_type` column and attributing all prior invocations to Claude Code
- Break ties in the analytics group-by deterministically so bar ordering no longer varies between runs
- Show the installed version and install source in `ash agent`
- Report the version delta after an agent upgrade (`now at X (was Y)`), or that it was already up to date

### Fixed

- Keep `ash update` running to completion when the generated skills are unchanged; it previously returned early and skipped the remaining steps

## [0.2.0] - 2026-07-09

### Added

- Add a configurable appearance system: light/dark mode plus a colour swatch of single-tone (Blue, Green, Purple, Orange, Rose, Cyan) and dual-tone (Ocean, Sunset, Grape, Forest) presets, saved to `~/.ashley/theme.json` and auto-loaded on every launch
- Add a first-run setup wizard that prompts for appearance on the first TUI launch
- Add a Settings screen and a Stats analytics screen to the TUI hub
- Add "Kill all" (`X`) and sort-by-time/skill (`s`) actions to the Sessions TUI, with hotkeys
- Make the whole TUI fully keyboard-operable (arrows, Tab, Enter, Esc) for SSH/mosh, including unified arrow-key navigation across the Settings screen sections
- Add gradient-shaded bars to the Stats analytics so neighbouring bars stay distinguishable
- Add `c` key in the Sessions TUI to copy the selected session ID to the clipboard

### Changed

- Launch every `ash run` inside a tmux session; without `--detached` it now attaches immediately and cleans up on exit (tmux is now required to run skills)
- Polish the TUI: rounded panels, accent-coloured highlights, consistent theming, and header clocks
- Highlight the first session on load so Enter attaches immediately without moving the cursor
- Rebind Sessions TUI keys: `k` now cleans up dead sessions and `K` kills the selected session

### Removed

- Remove success-rate tracking and run-duration figures from analytics

### Fixed

- Escape user-controlled text (session/history questions, paths, and log output) so content containing `[` is no longer parsed as Textual markup and can no longer crash the TUI
- Fix the colour swatches rendering as transparent blocks caused by the mount fade-in compositing their backgrounds
- Prevent the Sessions TUI from crashing on broken session records (e.g. a malformed timestamp after a reboot); corrupt entries now render gracefully

## [0.1.0] - 2026-04-04

### Added

- Initial release with 14 skills: feat, refactor, debug, optimize, brainstorm, scaffold, coding, commit, rebase, pretty, ci, readme, changelog, claudemd
- Interactive Textual TUI for browsing and launching skills
- Click-based CLI (`ash`) with run, generate, list, prompt, install, uninstall, update commands
- Always-inline resource embedding for maximum portability
- Skill inheritance system with composable components
- Google Style Guide compliance component for Python, TypeScript, Go, Java, C++, Shell, Dart
- MIT license
