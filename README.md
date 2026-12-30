<h1 align="center">Ashley</h1>

<p align="center">
  <strong>Shared skills and interactive sessions for nine coding agents</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-native_binary-70472B?logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/version-2.3.0-blue" alt="Version" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="License" /></a>
</p>

---

Ashley builds 14 software engineering skills from shared instructions and resources.
Each [supported coding agent](#coding-agent) uses the same generated `SKILL.md` file for a skill.

- **14 specialized skills** — feat, refactor, debug, optimize, commit, scaffold, and more
- **Nine coding agents** — Claude Code, OpenAI Codex, Grok Build, OpenCode, Kilo Code, Hermes Agent, Antigravity CLI, Qwen Code, and Qoder CLI
- **Skill pipelines** — chain skills with `+` syntax (`feat+commit+changelog`) or named pipelines
- **Lifecycle hooks** — run shell commands before/after any skill execution
- **Project detection** — auto-detects tech stack for context-aware prompts
- **Interactive TUI** — hub with skill browser, session manager, history, analytics, and themeable appearance
- **Zellij-backed sessions** — every run is crash-resilient; detach to background with `--detached`
- **Invocation history** — every run logged to SQLite for search and review

---

## Native binary

This branch builds Ashley as one Rust executable. The executable contains the skills, components, and resources.
Full setup installs the coding agent CLIs and Zellij. Published installers download a release.
To run this branch from its checkout, use `make build` and start `./build/ash`.

Existing YAML settings, JSON preferences, SQLite history, and tmux sessions
remain compatible. See [Migrating from Python or Go](#migrating-from-python-or-go) for the
launcher replacement and custom-skill import procedure. Development and release
commands are documented in [binary release development](docs/releases.md).

## Quick Start

### Prerequisites

| Requirement | Version | Notes |
|-------------|---------|-------|
| macOS or Linux | arm64 or amd64 | A matching prebuilt release; no language runtime needed |
| [Coding agent](#coding-agent) | latest | Ashley installs the agents that you select. |
| [Zellij](https://zellij.dev) | 0.45+ | Detected automatically; a verified release is installed when missing |

### One-Line Install

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/remote-install.sh | bash
```

The installer verifies the release binary and puts it in `~/.local/bin/ash`.
It then installs Zellij, the skills, and the selected agent.
Ashley needs no source checkout or language runtime. Agent installers can add their own dependencies.

To install the optional [skills.sh CLI](https://skills.sh/docs/cli) and missing
runtime dependencies automatically, set `ASHLEY_INSTALL_SKILLS=1`:

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/remote-install.sh | ASHLEY_INSTALL_SKILLS=1 bash
```

This opt-in also applies to `scripts/install.sh`, including binary-only installs.

Agent setup offers a **recommended** community skill bundle by default, including
when the Skills CLI is not installed. The bundle contains all skills from
[Emil Kowalski's repository](https://github.com/emilkowalski/skills) and
[GoogleChrome/modern-web-guidance](https://github.com/GoogleChrome/modern-web-guidance),
plus `find-skills` from `vercel-labs/skills`.

One `[Y/n]` question controls the complete bundle. Press Enter to install all of
it, or enter `n` to skip it. Acceptance also permits installation of the Skills
CLI and missing runtime dependencies. Skills install globally for the selected
Ashley agents, without further skill or agent selection questions.

`ash install` also offers this question. Binary-only installation does not select
agents or offer the bundle. Without a terminal, the bundle is skipped unless
configured below.

After installation, Ashley checks available commands and the active shell's startup file (RC file).
If settings are missing, it shows the proposed text and asks `[y/N]`.
Enter `y` to append the missing settings at the end of the file.
Enter `n` to leave the file unchanged. Existing contents and permissions remain
unchanged. Repeated installation does not append settings that are already present.

Supported files include `.zshrc`, `.bashrc`, Bash login profiles, Fish
`config.fish`, and `.profile` for login `sh`. Ashley respects `ZDOTDIR` and
`XDG_CONFIG_HOME`. It detects the active shell before using `SHELL` as a fallback.
The settings include the installation directory and directories for installed
commands that are missing from `PATH`. Existing commands, including Homebrew
installations, need no additional tool entries. Empty or unusable tool directories
do not cause a setup question. Ashley proposes `PNPM_HOME` only when an installed
standalone pnpm needs its directory on `PATH`. Open a new shell after acceptance.

Download installers, local builds, and `ash install` offer this setup step.
Unattended installation, updates, and background sync skip it.
Without an available terminal, Ashley does not change shell startup files.

The installer asks which coding agent to set up. Skip the question with a flag:

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/remote-install.sh | bash -s -- --codex
```

<a id="migrating-from-python"></a>

### Migrating from Python or Go

When the Rust release is available, run the normal installer to migrate an existing Python or Go installation.

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/remote-install.sh \
  | bash -s -- --version 2.0.0
```

For a source installation, run `make install` from this checkout. It uses the same migration procedure with the locally built executable.

For a downloaded release, the installer checks the archive checksum, version, and runtime before it replaces the launcher.
It saves the previous launcher under `~/.ashley/migrations/ashley-to-rust-*`.

- **Standalone Go executable.** The Rust executable uses the existing skill directories, preferences, SQLite history, and session files directly.
- **Python or Go checkout launcher.** The installer finds the checkout through the launcher or `~/.ashley/repo`. Set `ASHLEY_DIR` for a different checkout location. The installer copies missing skills, components, resources, and generated packages into `~/.ashley`. Existing user files take precedence. It then updates existing agent skill links.
- **Launcher on PATH.** The installer can back up and redirect a recognized Ashley launcher that precedes the installation directory on PATH. If that launcher requires administrator permission, put the installation directory first on PATH and run the installer again. Unrelated commands such as the system shell `ash` keep their original paths.

Use `--binary-only` to migrate the launcher and existing skills without additional agent setup.
Use `--skills-only --codex` to set up the Codex skills without installing the agent CLI.
Use `--install-dir DIR` to select a different installation directory.

For offline migration, supply a trusted Rust executable to the compatibility script.
From this branch, build the executable first.

```bash
make build
bash scripts/migrate-python.sh --binary ./build/ash
```

Add `--source /path/to/checkout` to import skills from a specific checkout.
A failed download or skill import leaves the previous launcher in place. Backups and any imported files remain available for inspection.

Start a new shell. Run `ash --version`, `ash history show`, and `ash list` to check the installation.
Keep the old checkout if you need to restore its launcher. An old checkout's `make uninstall` can remove current skill links.
To restore a launcher, read `origin.txt` in the migration backup. Use `cp -Pp` to copy the saved launcher to its original path.
Remove a replacement symlink before copying the saved launcher back to that path.

<details>
<summary>Build from source (developers)</summary>

```bash
make build
./build/ash --version
./build/ash
```

Run these commands from the checkout. Install Rust, Cargo, a C compiler, Make, and Bash on the build host.
Cargo downloads dependencies during the first build. To build directly with Cargo, use `cargo build --release --locked --bin ash`.
The default Cargo output is `target/release/ash`. Make copies the executable to `build/ash`.
Use `make install` to install the local build and its skills.

Use `PLATFORM`, `ARCH`, and `BUILD_OUTPUT` to select a different target or output path.

```bash
make build PLATFORM=linux ARCH=arm64 BUILD_OUTPUT=build/ash-linux-arm64
make build PLATFORM=windows ARCH=amd64  # build/ash.exe
```

Cross-compilation requires the Rust target and its linker. Use MinGW for the Windows GNU target.
Use WSL for agent, hook, and Zellij workflows on Windows.
The integration tests use Python 3 and its standard library.

</details>

<details>
<summary>Environment variables</summary>

| Variable | Default | Description |
|----------|---------|-------------|
| `ASHLEY_INSTALL_DIR` | `~/.local/bin` | Binary installation directory |
| `ASHLEY_REPO` | `LBYPatrick/ashley` | GitHub release repository |
| `ASHLEY_VERSION` | latest stable | Specific binary release version |
| `ASHLEY_AUTOMATED_CONFIG` | unset | Path to a local automated installation JSON profile |
| `ASHLEY_AUTOMATED` | unset | `1`, `true`, or `yes`: activate the profile and disable installation prompts |
| `ASHLEY_INSTALL_SKILLS` | unset | `1`, `true`, or `yes`: install skills.sh dependencies without prompting during installation or `ash skills` |
| `ASHLEY_NO_COLOR` | unset | Disable colored output (`1` to enable) |
| `ASHLEY_AGENT` | unset | Select an [agent key](#coding-agent), `both`, or `all` for installation. |

</details>

### Unattended installation

Copy [ashley-automated.example.json](ashley-automated.example.json) to a local
`ashley-automated.json`, then edit your choices:

```json
{
  "agents": ["claude", "codex"],
  "skills_only": false,
  "install_skills": true,
  "community_skills": true
}
```

```bash
curl -fsSL https://raw.githubusercontent.com/LBYPatrick/ashley/main/scripts/remote-install.sh | \
  ASHLEY_AUTOMATED_CONFIG="$PWD/ashley-automated.json" ASHLEY_AUTOMATED=1 bash
```

Both variables are required to activate the profile. The path refers to an existing
local file (a mounted file works too); the filename itself is unrestricted. Supplying
a path without enabling `ASHLEY_AUTOMATED` leaves normal interactive setup active.
The same variables work with `ash install` and `scripts/install.sh`.

| JSON field | Default | Meaning |
|------------|---------|---------|
| `agents` | required | Specify one or more [agent keys](#coding-agent). Use each key only once. |
| `skills_only` | `false` | Skip installing coding-agent CLIs; still install Ashley skills |
| `install_skills` | `false` | Authorize automatic Skills CLI and runtime dependency installation |
| `community_skills` | `false` | Install all Emil and GoogleChrome/modern-web-guidance skills, plus `find-skills`, for the selected agents |

The profile overrides command-line agent/skills-only selections and
`ASHLEY_INSTALL_SKILLS`. `community_skills: true` can reuse an existing Skills
installation with `install_skills: false`; missing dependencies then cause an error.
Unknown fields, duplicate/unknown agents, invalid JSON, and missing configuration
fail without prompting. The downloaded binary validates the profile before replacing
the existing launcher. Automated mode rejects `--binary-only` because the profile
specifies agent setup.

Silent mode means **no interactive input or selection prompts**: progress and errors
remain visible, and the installation log includes community setup output. External
commands use noninteractive settings, and bundle installation passes explicit agent
and skill selections plus `--yes`. Failures return a nonzero status; no interactive
fallback is attempted. Agent account authentication remains a separate step.

### Uninstall

```bash
ash uninstall
rm ~/.local/bin/ash
# Your settings, custom skills, logs, and history are retained.
```

---

## Usage

```bash
# Launch interactive TUI (default)
ash

# Run a skill directly
ash run feat "Add a login page"
ash run debug "Fix the 500 error on /api/users"

# Give the session a persistent, searchable name
ash run -n "Login API" debug "Fix the 500 error on /api/users"

# Autonomous mode (no prompts)
ash run -afk feat "Add dark mode toggle"

# Pick the agent just for this run
ash run -o feat "Add dark mode toggle"     # OpenAI Codex
ash run -c feat "Add dark mode toggle"     # Claude Code

# Run a pipeline (chain skills)
ash pipe feat+commit+changelog "Add OAuth support"

# Detached session (background)
ash run --detached feat "Add OAuth support"

# Generate a copy-pasteable prompt
ash prompt feat "Add OAuth support"

# List available skills
ash list
```

---

## skills.sh

On Linux and macOS, `ash skills` forwards all arguments, input, output, and exit
status to the native [Skills CLI](https://skills.sh/docs/cli):

```bash
ash skills --help
ash skills find
ash skills add vercel-labs/agent-skills
ash skills list
ash skills remove
ash skills update
```

Ashley detects pnpm/npm, Node.js, and the `skills` executable. If dependencies
are missing, it displays an installation plan and asks for confirmation. Declining
or reaching end-of-input cancels setup. For unattended use:

```bash
ASHLEY_INSTALL_SKILLS=1 ash skills --version
```

Setup uses an existing pnpm or npm installation; if neither exists, it installs
standalone pnpm. Missing or unsupported Node.js is installed as LTS through pnpm
(bootstrapping pnpm if needed). Skills is installed with `pnpm add --global skills`
or `npm install --global --prefix ~/.ashley/tools skills`. No sudo is needed.
Ashley refreshes PATH and verifies dependencies in the same invocation, including
both older pnpm layouts and pnpm 12's `PNPM_HOME/bin`, so no terminal restart is
needed. `PNPM_HOME` is respected; otherwise it uses `~/Library/pnpm` on macOS or
`${XDG_DATA_HOME:-~/.local/share}/pnpm` on Linux. The pnpm installer may also update
your shell configuration.

Every argument after `ash skills`, including `--help` and `--yes`, belongs to the
Skills CLI; use the environment variable above to approve Ashley's dependency
setup. This integration requires Bash and curl for bootstrap; use WSL on Windows.
Skills installed through this command are managed by the upstream CLI. Ashley's
built-in catalog remains available through `ash list` and `ash install`.

---

## Available Skills

| Skill | Description |
|-------|-------------|
| `a-feat` | Implement a new feature from a spec |
| `a-refactor` | Refactor code for quality and performance |
| `a-debug` | Find and fix bugs |
| `a-optimize` | Speed up slow code |
| `a-brainstorm` | Design and build a new project from scratch |
| `a-scaffold` | Set up project scaffolding (Makefile, scripts) |
| `a-coding` | General coding quality guard |
| `a-commit` | Stage, format, and commit with conventional messages |
| `a-rebase` | Clean up branch commits |
| `a-pretty` | Set up formatter and linter tooling |
| `a-ci` | Set up or fix CI pipeline |
| `a-readme` | Write a polished README |
| `a-changelog` | Create or update CHANGELOG.md |
| `a-agentsmd` | Generate project AGENTS.md guidelines |

`a-agentsmd` replaces `a-claudemd` and writes `AGENTS.md`. It can use an existing
`CLAUDE.md` as a reference when `AGENTS.md` does not exist.

---

## Pipelines

Chain multiple skills into sequential execution. The first skill receives your question; subsequent skills run with their default trigger. Execution stops on first failure.

```bash
# Inline pipeline with '+' syntax
ash pipe feat+commit "Add login page"
ash pipe refactor+commit+changelog "Clean up auth"

# Named pipelines in ~/.ashley/config.yaml
pipelines:
  ship:
    - feat
    - commit
    - changelog
```

---

## Hooks

Run shell commands before or after skill execution. Hooks receive context via environment variables (`$ASHLEY_SKILL`, `$ASHLEY_QUESTION`, `$ASHLEY_EXIT_CODE`).

```yaml
# ~/.ashley/config.yaml
hooks:
  global:
    before_run: "echo 'Starting: $ASHLEY_SKILL'"
    after_run: "echo 'Done: $ASHLEY_SKILL (exit $ASHLEY_EXIT_CODE)'"
  skills:
    feat:
      after_run: "make format"
    commit:
      before_run: "make test"
```

Hook points: `before_run`, `after_run`, `on_error`. A non-zero `before_run` aborts the skill run.

---

## Interactive TUI

Run `ash` to open a workspace for starting and continuing agent conversations.
Home prioritizes new work, active sessions, and recent conversations. Select a
recent task to resume it directly. First launch uses the default agent and theme;
appearance setup never blocks starting work.

| Feature | Description | Direct CLI |
|---------|-------------|------------|
| **New run** | Multiline task composer with optional skill, agent, and permission controls | Ctrl+2 |
| **Library** | Browse, create, sync, and manage community skills | Ctrl+4; `ash vibe` opens the skill chooser |
| **Activity** | One list of running sessions and past conversations | Ctrl+3; `ash sessions` or `ash history browse` |
| **Sync** | Generate skills, then install for all detected agents | — |
| **Create** | Guided skill builder with preview and JSON editing | `ash create` |
| **Stats** | Usage analytics (top skills, by agent) | `ash history stats` |
| **Settings** | Default coding agent, theme & colour | Ctrl+5 |
| **About Ashley** | Installed version, supported agents, project address, and license | Home or `Ctrl+P` → About Ashley |

Open **About Ashley** from Home or the command palette. The header shows the installed version from `ash --version`.
**Your installation** shows your default agent and the number of skills in your catalog.
Wide windows show installation details beside the project and license. Narrow windows stack these sections.
Click **Copy URL** or press `c` to copy the project URL. Use the arrow keys or the mouse wheel to scroll.

The persistent navigation is **Ctrl+1 Home · Ctrl+2 New run · Ctrl+3 Activity · Ctrl+4 Library ·
Ctrl+5 Settings** (`^1`–`^5` in the tab bar). The TUI enables enhanced keyboard
reporting for terminals that support it. On older terminals that cannot distinguish
Ctrl+number combinations, tap a tab or use `Ctrl+P`. `?` opens shortcut help outside text fields.

Open **Settings** with `Ctrl+5`. Each preference shows its current value.
Accent color includes six solid colors and four two-tone presets. Ocean, Sunset, Grape, and Forest show both colors in the swatch. Arrows show where notifications appear.
The check mark identifies the saved choice.
Wide windows show the choices beside the preference list. Tall windows show them below. Compact windows show one list at a time.
Use the arrow keys to move. Press Enter to open the choices. Press Enter again to save the selected value. The choice list stays open. Press Esc or Left to return to the settings list.

Press `r` (**Reset Item**) to restore the selected preference. For example, resetting **Accent color** restores Blue.
Press `Shift+R` (**Reset All**) and confirm to restore all seven preferences.
Ashley saves the new values immediately.

Use **Shortcut bar** to choose which shortcuts appear.

- **Standard** shows the main actions for the current page in one row. This is the default.
  In Activity, `N` names or renames a session, `K` stops the selected session, and `X` stops all sessions.
- **Full** shows all shortcuts for the current page or dialog. If `F6 ›` appears, press `F6` to see more.
- **Off** hides the bar. Keyboard shortcuts remain available.

Use `?` or `Ctrl+P` → **Keys** to open the shortcut reference. It shows the
current page first. Press `/` to search by action or key. Press Esc to go back.

Ashley shows a toast when a major action completes, such as stopping a session
or syncing skills. In Settings, use **Toast position** to select left, center,
or right at the top or bottom. The default is **Bottom center**. Selecting a
position shows a preview. Click a toast to dismiss it early.

Open **Settings** and select **Language**. Ashley applies your choice immediately and saves it for the next session.
The choices include English, Simplified Chinese, Korean, Japanese, Vietnamese, Hindi, Italian, French, Brazilian Portuguese, Polish, German, and Danish.
For Spanish, select **Español (España)** or **Español (Latinoamérica)**.

Select **Terminal** to use the terminal language. For example, `es_ES` selects Spanish for Spain, and `es_MX` selects Latin American Spanish.
If the terminal specifies Spanish without a region, Ashley uses Spanish for Spain. If Ashley does not support the terminal language, it uses English.

In **New run**, write the task in the editor. Wide windows show run options beside the editor. Tall windows show them below it.
Tab moves through the task, agent, permissions, name, skill, and start button. Enter in the editor inserts a new line.
Use the left and right arrows to change the agent or permissions.
Press `Ctrl+S` to select a skill. Press `Ctrl+D` to remove it. Press `Ctrl+R` to start the run.
The editor keeps your draft and cursor position when you resize the window.

`Ctrl+N` names a draft; `Shift+N` renames a selected session or history entry.
The CLI accepts `-n NAME` or `--name NAME`. Names are saved in the local SQLite
history database and session metadata, appear in lists, and are searchable in
Activity. An empty name restores the task title; IDs and resume links stay stable.

The interface uses aligned columns, shared section rules, and distinct text,
metadata, and accent tiers.

**Activity** shows running sessions and finished conversations in one list.
A session and its linked history record share one row. Enter attaches a running
session or resumes a finished conversation. Press `l` to open a saved session log.
Press `i` to show more details. In a narrow terminal, press `v` to open details.
Esc returns to the list. Stop and delete actions ask for confirmation.

Press `/` to search all Activity records. Press `Ctrl+F` to switch between **All fields**
and **Directory**. Press `Ctrl+U` to clear the search. You can also click the scope
and clear controls. Task rows show a title and directory when space permits.
Press `n` or `p` to move a page at a time. Press `f` to cycle through **All**,
**Running**, and **Finished**. In Settings, use **Session filter** to change the
default. The initial default is **All**.

Confirmation dialogs use high-contrast text and explicit focus markers. Tab
changes the selected button. Enter activates that button. Esc cancels the action.
Use arrow keys, Page Up/Page Down, or the mouse wheel to read warnings in small dialogs.

Each row shows `●` for a running session or `○` for a finished session.
At the right, a saved session shows its elapsed time. A history entry shows its
date. `?` indicates that the first session status check is in progress.

Status checks and output previews run in the background so that cursor moves do
not wait for a backend command. Each refresh uses at most one status query for each backend.

Open **Actions** in Activity for **Kill all sessions** and **Clean finished sessions**.
The `X` and `D` shortcuts remain available, including in small terminals.
Cleanup removes finished session records and keeps their logs and history. Both actions also
remain in the `Ctrl+P` command palette.

Open **Library** from Home or the `Ctrl+P` command palette. Select an action
with arrows and Enter; Find and Add accept a search term or repository/URL.
Add, List, and Remove operate on globally installed skills. Native Skills prompts
handle skill/agent selection and missing-dependency consent. Command output remains
visible until you press Enter to return to Ashley.

Open **Community bundle** in **Library** to manage the Emil Kowalski, Modern Web
Guidance, and Find Skills bundles. The checklist shows which bundles Ashley
manages. Select bundles to install and clear bundles to remove. Choose **Confirm**
to apply the changes. Use `l` to read the installation log. Ashley records managed
bundles in `~/.ashley/community` and removes only the skill links it owns.

Sync detects supported agent executables on PATH and in native install locations,
then generates skills into `~/.ashley/generated` before installing links for every
detected agent. Every activation runs the complete sync again. The full per-file and per-agent
log stays visible; use PgUp/PgDn or Home/End to scroll, and `R` to rerun.
Background sync does not ask the community bundle question.
Press `I` to set up the agent selected in Settings. Standalone `ash generate` and
`ash install` commands remain available for scripts and explicit CLI use.

The whole TUI is fully keyboard-operable (Tab, arrows, Enter, Esc) — no mouse
required, so it works over SSH/mosh.

The creator guides you through basics, component/resource selection, workflow,
and preview. Use Tab to change fields, Ctrl+N to advance, Esc to go back, and
Ctrl+S to save. In the workflow step, Ctrl+A adds a step, Ctrl+D removes it,
and Ctrl+Left/Right switches steps. Ctrl+E opens the advanced JSON editor.
New definitions live in `~/.ashley/skills` (or `--root/skills` for a checkout).

The composer's permission choices map to the existing CLI modes: **Ask first**
(Normal), **Full access** (DSP), **Auto edits** (AUTO), and **Autonomous** (AFK).
The selected agent and permissions are passed explicitly for each launch.

---

## Coding Agent

Use the agent key with `ash agent`, `ash upgrade`, and the automated installation profile.
Add `--` before the key to select an agent for `ash install`, `ash run`, or `ash pipe`.

| Agent | Agent key | Executable | Skill example |
|-------|-----------|------------|---------------|
| [Claude Code](https://docs.anthropic.com/en/docs/claude-code) | `claude` | `claude` | `/a-feat` |
| [OpenAI Codex](https://developers.openai.com/codex) | `codex` | `codex` | `$a-feat` |
| [Grok Build](https://github.com/xai-org/grok-build) | `grok` | `grok` | `/a-feat` |
| [OpenCode](https://opencode.ai/docs/) | `opencode` | `opencode` | `Use the skill a-feat` |
| [Kilo Code](https://kilo.ai/docs/code-with-ai/platforms/cli) | `kilo` | `kilo` | `Use the skill a-feat` |
| [Hermes Agent](https://hermesagent.com/docs/reference/cli-commands) | `hermes` | `hermes` | `chat --skills a-feat` |
| [Antigravity CLI](https://antigravity.google/docs/cli/reference/) | `antigravity` | `agy` | `/a-feat` |
| [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/skills/) | `qwen` | `qwen` | `/a-feat` |
| [Qoder CLI](https://docs.qoder.com/cli/cli-reference) | `qoder` | `qodercli` or `qoder` | `/a-feat` |

Ashley skips interactive setup during the Hermes installation. Run `hermes setup` to configure a new installation.
Kilo Code requires Node.js and npm. Ashley runs `npm install -g @kilocode/cli`.

The shipped executable embeds all built-in skill definitions, components, and
resources. `ash install --all --skills-only` assembles them into
`~/.ashley/generated` and links them into the agents’ user directories, without
a source checkout, network access, or Go/Python tooling. Agent CLI setup may
require its vendor’s network installer.

Installing from `--root` imports complete custom packages from `generated/`,
including supporting files and executable scripts, into `~/.ashley/generated`.
They remain usable without the checkout. Every install regenerates prompts and
replaces local edits and conflicting paths for the skills being installed. Edit
source definitions under `~/.ashley/skills` and `~/.ashley/components` to maintain
custom behavior; generated `SKILL.md` files are disposable outputs.

CLI output groups setup and sync into readable sections. Each installation saves
a complete log under `~/.ashley/logs/`; use `ash install --verbose` to also stream
per-file details. TUI Sync continues to display its full log. Human-facing tables
adapt to terminal width, and redirected output has no ANSI styling. `NO_COLOR`
or `ASHLEY_NO_COLOR` disables terminal colors.

```bash
ash install --codex        # install skills for Codex
ash install --both         # Claude Code + Codex (backward-compatible)
ash install --grok --opencode --kilo
ash install --hermes --antigravity --qwen --qoder
ash install --all          # Install all nine agents.

ash agent                  # show the current default, its version and install source
ash agent codex            # change the default

ash run -o feat "..."      # override for one run (Codex)
ash run -c feat "..."      # override for one run (Claude Code)
ash run --grok feat "..."
ash run --opencode feat "..."
ash run --hermes coding "Add a test for an empty file."
ash run --antigravity debug "Find the cause of the test failure."
ash run --qwen coding "Add a CSV export."
ash pipe --qoder coding+commit "Correct the date format."
ash pipe --kilo feat+commit "..."  # same flags work for pipelines
```

### Keeping the agent CLIs up to date

Ashley detects how each agent CLI was installed and upgrades it the same way:

```bash
ash upgrade --check --all  # report version + install source, change nothing
ash upgrade                # upgrade the default agent
ash upgrade codex          # upgrade a specific agent
ash upgrade --all          # Upgrade all nine agents.
```

| Detected install | Upgrade path |
|------------------|--------------|
| Homebrew formula | `brew upgrade <formula>` |
| Homebrew cask | `brew upgrade --cask <cask>` |
| Anything else, already installed | the CLI's configured updater, falling back to its bootstrap script |
| Not installed | the vendor's installer (npm for Kilo) |

Homebrew ownership is detected from Cellar/Caskroom paths. Files elsewhere
under the brew prefix, including npm's `codex.js`, are not treated as formulae.
Ashley uses npm for Kilo Code and the vendor installation scripts for the other agents.

`ash update` runs this upgrade as its last step, covering whichever agents have
Ashley skills linked. Skip it with `SKIP_TOOL`:

```bash
ash update                 # update Ashley, then upgrade the agent CLIs
SKIP_TOOL=1 ash update     # skip agent CLI upgrades (also: true / yes)
SKIP_TOOL=1 make update
```

`ash update` refreshes Ashley skills without offering the optional community bundle
or replaying automated installation profiles. Use `ash install` or the TUI
Skills.sh page to add that bundle explicitly.
It also detects Zellij and installs a verified binary when missing or outdated,
including when Ashley is already current or `--skip-tools` is set. Missing Zellij
configuration is initialized without replacing existing settings. `--check`
remains read-only.

The default is saved to `~/.ashley/prefs.json` and can also be changed from the
TUI **Settings** screen. Run modes map to the available backend controls:

| Ashley mode | Claude Code | OpenAI Codex |
|-------------|-------------|--------------|
| Normal | *(defaults)* | *(defaults)* |
| `-dsp` | `--dangerously-skip-permissions` | `--dangerously-bypass-approvals-and-sandbox --sandbox danger-full-access` |
| `--auto` | `--permission-mode auto` | `--sandbox workspace-write --ask-for-approval never` |
| `-afk` | DSP + autonomous instructions | DSP + autonomous instructions |

Grok maps `-dsp` to `--always-approve` and `--auto` to `--permission-mode auto`.
OpenCode and Kilo map both modes to `--auto`; explicit deny rules still apply.

| Agent | `--auto` | `-dsp` |
|-------|----------|--------|
| Hermes Agent | Keep the configured approval rules. | `--yolo` |
| Antigravity CLI | `--mode auto` | `--dangerously-skip-permissions` |
| Qwen Code | `--approval-mode auto` | `--yolo` |
| Qoder CLI | `--permission-mode auto` | `--dangerously-skip-permissions` |

Hermes can still request approval in `--auto` mode.
Antigravity CLI uses its default mode if the account or terminal sandbox does not support automatic approval.
For each agent, `-afk` adds instructions for autonomous operation to the `-dsp` mode.
`--leon` is an alias for AFK. Codex DSP and AFK explicitly select Full Access
with `--sandbox danger-full-access` alongside the YOLO flag. These are per-run
options; Ashley does not change the user's persistent Codex configuration.
See the [Grok permission guide](https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/22-permissions-and-safety.md),
[OpenCode CLI reference](https://opencode.ai/docs/cli/), and
[Kilo CLI reference](https://kilo.ai/docs/code-with-ai/platforms/cli-reference).


| Agent | Skills directory |
|-------|------------------|
| Claude Code | `~/.claude/skills/` (or `$CLAUDE_CONFIG_DIR/skills`) |
| OpenAI Codex | `~/.codex/skills/` (or `$CODEX_HOME/skills`) |
| Grok Build | `~/.grok/skills/` (or `$GROK_HOME/skills`) |
| OpenCode | `~/.config/opencode/skills/` (honours `XDG_CONFIG_HOME` and `OPENCODE_CONFIG_DIR`) |
| Kilo Code | `~/.kilo/skills/` |
| Hermes Agent | `~/.hermes/skills/` or `$HERMES_HOME/skills` |
| Antigravity CLI | `~/.gemini/antigravity-cli/skills/` |
| Qwen Code | `~/.qwen/skills/` or `$QWEN_HOME/skills` |
| Qoder CLI | `~/.qoder/skills/` |

---

## Appearance

Ashley's look is configurable from the **Settings** screen in the TUI. Choose:

- **Mode** — Auto (default), Dark, or Light
- **Colour** — a primary colour (Blue, Green, Purple, Orange, Rose, Cyan) or a
  dual-tone preset (Ocean, Sunset, Grape, Forest)

Changes preview instantly and are saved to `~/.ashley/theme.json`, then
auto-loaded on every launch. The default is **Blue + Auto**. Auto follows terminal
brightness and uses Dark when brightness cannot be determined. Saved Clear
preferences load as Auto; existing Dark and Light selections are preserved.

---

## Remote terminals (SSH and Mosh)

Run Ashley on the remote host; sessions and history stay on that host. Reconnect
and use `ash attach ID` or Activity to continue the same agent. SSH disconnects
and terminal resizes do not require restarting the agent. Mosh itself provides
connection recovery; Zellij keeps the work alive after the Mosh client exits.

- Ctrl+1–5 uses enhanced keyboard reporting where supported. Legacy terminals
  and Mosh may not distinguish these combinations: all five tabs remain tappable
  on narrow screens, and Ctrl+P offers the same navigation without function keys.
- Remote copies target the client clipboard via OSC 52 (explicit `c` selector).
  Enable clipboard writes in your terminal; use Mosh 1.4+ on the server. Ashley
  reports that it sent a request because the terminal does not acknowledge writes.
  Remote copies are limited to 64 KiB; save larger prompts with `ash prompt`.
- Auto appearance falls back to Dark when a terminal cannot report brightness.
  Choose Light or Dark explicitly in Settings if the remote terminal proxy reports
  a different background. No animation or special fonts are required.
- Multiline paste, Unicode text, mouse scrolling, resize, detach/reattach, and
  agent logs are covered by PTY integration tests. Loopback SSH and Mosh tests
  exercise their actual transports when those programs are installed.
- `ash sessions --json`, `ash history show --json`, `ash logs`, and
  `ash prompt` remain available for scripts and non-interactive connections.

Protocol references: [Zellij compatibility](https://zellij.dev/documentation/compatibility.html),
[Zellij session controls](https://zellij.dev/documentation/programmatic-control.html),
and [enhanced keyboard reporting](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).

## Sessions

New runs use Zellij with a private Ashley configuration and a single agent pane.
Ashley detects Zellij 0.45 or newer during full installation and before a run.
If missing or outdated, it installs the official 0.45.1 binary to
`~/.local/bin/zellij`, verifies its pinned SHA-256 checksum, and validates its
version. No root privileges or language toolchain are required. Skills-only and
binary-only installs defer session setup until the first run.

On full installation, `ash update`, and `ash run`, Ashley also creates a starter Zellij config
and layout when none exists. It honors `ZELLIJ_CONFIG_FILE`, `ZELLIJ_CONFIG_DIR`,
and existing platform/XDG config locations. Existing configurations are preserved.
The starter uses a focused agent pane, a persistent shortcut header, and Zellij's
native mode-aware status bar; no extra plugin downloads or special fonts are needed.

Without `--detached`, Ashley attaches immediately; detached runs continue in
the background. Closing an SSH/Mosh connection detaches the client. Agent output
is recorded by Ashley's PTY supervisor before the agent starts, so logs and
completion hooks keep working while detached. Finished-session logs are retained.

Existing tmux sessions remain attachable and manageable until they finish; new
runs use Zellij. Your global tmux and Zellij configuration files are not replaced.

Zellij starts in locked mode so agent shortcuts pass through. Press **Ctrl+B,
then D** to detach; **Ctrl+B, then S** enters scrollback. In scrollback use arrows,
PageUp/PageDown, Home/End, and Q or Esc to return to typing. Ctrl+B then B sends a
literal Ctrl+B. **Ctrl+B, then /** searches scrollback: type a query, press Enter,
then N/P for next/previous match; Q or Esc returns to the agent. In scrollback,
`/` opens search and C copies the selection. The shortcut header stays visible
while typing, and the status bar adapts to the active mode and terminal width.
Mouse selection copies through OSC 52, and wheel events reach
mouse-aware agents. Hold the terminal's mouse override modifier (often Shift) for
native selection. Pasting uses the terminal's normal paste action.

```bash
ash run feat "Add OAuth support"            # runs in Zellij, attaches immediately
ash run --detached feat "Add OAuth support" # background session
ash sessions               # TUI session manager
ash sessions --cwd "$PWD"   # List sessions by working directory
ash sessions --search OAuth --cwd /work/api
ash attach <session-id>    # Attach to interact
ash logs -f <session-id>   # Follow log in real time
ash kill <session-id>      # Kill a session
ash kill all               # Kill all sessions
```

Detaching from a foreground run (`Ctrl-b d`) leaves it running in the
background, just like `--detached`.

**Activity keys:**

| Key | Action |
|-----|--------|
| Enter | Attach to a running session or resume a finished conversation |
| / | Search running and finished sessions |
| f | Cycle through All, Running, and Finished |
| n / p | Move to the next or previous group of rows |
| Ctrl+F | Switch between All fields and Directory search |
| Ctrl+U | Clear the search |
| i | Toggle the technical inspector |
| c | Copy session ID to clipboard |
| l | View full log |
| s | Cycle sort (newest / skill) |
| K | Kill session |
| X | Kill all running sessions |
| D | Clean finished session records; keep their logs |
| d | Delete record |
| r | Refresh |
| Ctrl+P → Kill all sessions | Stop all running sessions and keep their logs |
| Ctrl+P → Clean finished sessions | Confirm removal of finished session records; keep their logs |

---

## Invocation History

Every `ash run` is logged to SQLite.

```bash
ash history show                 # Recent invocations
ash history show --skill feat    # Filter by skill
ash history show --cwd "$PWD"     # Filter by working directory
ash history show --cwd /work/api --search OAuth
ash history browse               # Interactive browser (TUI)
ash history resume 42            # Reattach or resume this invocation's conversation
ash history stats                # Usage by skill and by agent
ash history stats --agent codex  # Restrict analytics to one agent
ash history stats --cwd /work/api # Restrict analytics to a directory
ash history prune 30             # Delete entries older than 30 days
ash history info                 # DB location and stats
```

Each invocation records which coding agent ran it. Existing databases are
migrated automatically on the next run — invocations logged before multi-agent
support are counted as Claude Code.

`--cwd` matches a literal part of the stored working directory without case
sensitivity. It treats `%` and `_` as text. Combine it with other supported
filters. Session cleanup with `--clean` cannot use active search or directory filters.

Press **Enter** on a history entry to reattach its running session, or resume
its recorded agent conversation in a new Zellij session. Resuming preserves
the original working directory, agent, and permission mode. It replaces the
session ID on the existing history entry. Activity shows the new session, and
`ash logs` can still open a saved log from a superseded session by its old ID.
The details panel and `ash history show --json` expose
the conversation ID separately from the multiplexer session ID.

| Agent | Conversation tracking | Native resume command |
|--------|-----------------------|-----------------------|
| Claude Code | Explicit UUID at launch | `claude --resume ID` |
| Codex | SessionStart / Stop hooks | `codex resume ID` |
| Grok | Explicit UUID at launch | `grok --resume ID` |
| OpenCode | Temporary `session.created` plugin | `opencode --session ID` |
| Kilo | Temporary `session.created` plugin | `kilo --session ID` |
| Hermes Agent | Unique chat title at launch | `hermes chat --resume TITLE` |
| Antigravity CLI | Temporary [status line command](https://antigravity.google/docs/cli/statusline/) | `agy --conversation ID` |
| Qwen Code | Explicit UUID at launch | `qwen --resume ID` |
| Qoder CLI | Temporary [SessionStart hook](https://docs.qoder.com/cli/hooks) | `qodercli --resume ID` |

Ashley creates each Hermes chat with `--continue TITLE --create-if-missing`. Keep the title to resume the chat from Ashley.
If you configured an Antigravity `statusLine`, Ashley keeps it and skips conversation tracking.
You can still attach to a running session. After it ends, use `/resume` in Antigravity CLI.

Codex tracking requires a recent CLI with lifecycle hooks and `--no-daemon`.
Trust Ashley's callbacks in Codex's `/hooks` interface; the Stop callback
can record the first conversation after trust is granted and a response
finishes. Ashley does not bypass hook trust or edit agent configuration files.
OpenCode and Kilo receive a temporary plugin through their inline configuration.
The agent's native conversation storage must still exist to resume it.
Older entries without a conversation ID can reattach a live tmux session,
but cannot automatically resume after it exits. Ashley never guesses a
conversation from the most recent session in a directory.

| Platform | Database location |
|----------|-------------------|
| macOS | `~/Library/Application Support/ashley/history.db` |
| Linux | `~/.local/share/ashley/history.db` (respects `XDG_DATA_HOME`) |

---

## CLI Reference

```
ash                              Launch hub TUI
ash vibe                         Skill browser TUI
ash run <skill> [question]       Run a skill
ash run --detached <skill> [q]   Run in background
ash run raw [question]           Run the coding agent without a skill
ash pipe <a+b+c> [question]      Run a skill pipeline
ash generate                     Assemble skill files from JSONC
ash list                         List available skills
ash skills [commands/options]    Forward native skills.sh commands
ash prompt <skill> [question]    Print prompt to stdout
ash sessions                     Manage detached sessions (TUI)
ash attach <id>                  Attach to a session
ash logs [-f] <id>               View/follow session logs
ash kill <id|all>                Kill sessions
ash history show                 Show invocation history
ash history browse               Interactive history browser
ash history resume <id>          Reattach or resume an agent conversation
ash history stats [--agent X]    Usage analytics by skill and agent
ash history prune <days>         Delete old entries
ash history clear                Delete all history
ash history info                 Database stats
ash agent [name]                 Show or set the default coding agent
ash upgrade [names] [--all]      Detect + upgrade the agent CLIs (--check to report only)
ash install [--AGENT ...|--both|--all]  Generate and install skills
ash uninstall                    Remove skills
ash update [--version VERSION]  Install verified binary release + refresh skills
ash --version                    Print version
```

### Run Options

| Flag | Description |
|------|-------------|
| `-dsp` / `--dangerously-skip-permissions` | Skip all permission checks |
| `--auto` | Auto-accept safe tools |
| `--normal` | Use normal permissions, overriding the configured default |
| `-afk` / `--away-from-keyboard` | Fully autonomous, implies `-dsp` |
| `--detached` | Run in background Zellij session |
| `-c` / `--claude` | Use Claude Code for this run |
| `-o` / `--codex` | Use OpenAI Codex for this run |
| `--grok` / `--opencode` / `--kilo` | Use the named agent for this run |
| `--hermes` / `--antigravity` / `--qwen` / `--qoder` | Use the named agent for this run. |

---

## Architecture

```
skills/             JSONC skill definitions
components/         Reusable markdown instruction blocks
res/                Code templates and reference docs
src/                Rust command line, terminal interface, and runtime
src/ui/testdata/    Terminal screen regression fixtures
tests/integration/  Command, terminal, package, installer, and migration tests
tests/fixtures/     Reviewed regression reference outputs
scripts/release/    Packaging, version validation, and publishing
scripts/dev/        Local development helpers
docs/migration/     Migration acceptance and release parity checklist
```

The Rust build embeds the shared skill sources through `src/catalog/build.rs`.

For new projects without an explicit stack, coding guidance selects Rust for
edge workloads requiring extreme performance, Python for ML/data analytics when
lower runtime performance is acceptable, and Go otherwise. Web frontends default
to Vue + TypeScript. Explicit choices and existing stacks take precedence;
both Vue and React component references remain bundled.

For new JavaScript and TypeScript web tooling, try [Vite+](https://www.viteplus.dev/guide/)
first. Use pnpm when Vite+ cannot meet the project requirements.
[Oxlint](https://oxc.rs/docs/guide/usage/linter.html) is the primary web linter in
both paths. Keep required framework checks and use ESLint only for required rules
that Oxlint cannot run. The Vue, React, formatter, and CI components share these rules.

Coding guidance prefers Go for new standalone test scripts and one-shot
automation while retaining each project's native unit-test framework. Backend
servers use Domain Driven Design, organizing files by bounded context with
domain, application, and adapter boundaries, including in Go. Go style follows
[Google's guide](https://google.github.io/styleguide/go/); formatter guidance
covers `gofmt`, optional `goimports`, and `go vet` alongside the Python and
TypeScript tooling.

Skills are JSONC files referencing reusable components and code resources. The generator assembles them into self-contained markdown prompts with all resources inlined. Project detection provides tech stack context to Jinja2 templates for conditional content.

All built-in skills require [ASD-STE100 Simplified Technical English](https://www.asd-ste100.org/)
for documentation and messages to the user. This includes progress reports and
completion reports. The shared rules keep technical terms consistent and preserve
exact code, commands, and identifiers.

### Agent delegation

Every bundled skill includes the [delegation rules](components/guidelines-agents.md).
The main agent selects a strategy for each step. These names describe instructions
for the agent. They are not command-line options.

| Strategy | When to use it | What the main agent does |
|---|---|---|
| `single` | The task is small and low risk, or the agent cannot delegate. | Completes the work and reports any missing independent checks. |
| `parallel` | Independent tasks that can run faster together | Divides work by business domain and assigns one writer per file at a time. |
| `arena` | A complex design choice affects correctness or maintenance. | Compares two independent solutions against the same criteria. Uses read-only proposals if separate workspaces are unavailable. |
| `review` | High-risk changes, disputed results, or a review request | Assigns a fresh agent to check the combined change and provide evidence for each defect. |

The main agent can apply `review` after `parallel` or `arena`. It remains
responsible for integration, final checks, and the completion report.
For bug fixes, `a-debug` compares results from the same steps and inputs
before and after the change. It reports any behavior that it cannot verify.

### Shared instructions

Ashley also sends the shared agent, wording, and PDF rules directly to each agent
for skill launches, including installed skill triggers. Raw and resumed sessions
receive no added shared rules. Prompt delivery does not prove full ASD-STE100
compliance.

For PDF deliverables, use WeasyPrint first. Install it when needed, using the
[official platform instructions](https://doc.courtbouillon.org/weasyprint/stable/first_steps.html#installation).
Check the generated pages before delivery. Use another tool when a required
feature, installation failure, or explicit user choice requires it. Existing PDF
operations, such as merging or OCR, can use suitable tools.

---

## Development

```bash
make build          # Build the standalone executable
make generate       # Regenerate skills
make test           # Run tests
make format         # Format Rust and check shell syntax
```

### Makefile Targets

| Target | Description |
|--------|-------------|
| `make help` | Show all targets |
| `make build` | Build `build/ash` with `PLATFORM`, `ARCH`, and `BUILD_OUTPUT` |
| `make install` | Build Ashley and install skills. Set `AGENT` to an [agent key](#coding-agent), `both`, or `all`. |
| `make uninstall` | Remove skills and CLI |
| `make generate` | Regenerate skill markdown files |
| `make list` | List skill definitions |
| `make format` | Format Rust and check shell syntax |
| `make test` | Rust tests and binary and terminal integration tests |
| `make clean` | Remove build outputs, release archives, generated skills, and test caches |
| `make update` | Update an explicit developer checkout |
| `make upgrade` | Detect + upgrade the agent CLIs (`AGENT=<agent key>`) |

---

## License

[MIT](LICENSE)
