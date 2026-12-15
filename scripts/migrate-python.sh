#!/bin/bash
# Migrate an Ashley installation to a Rust release.
set -euo pipefail
install_dir="${ASHLEY_INSTALL_DIR:-$HOME/.local/bin}"
source_dir=""
binary=""
version="${ASHLEY_VERSION:-}"
repo="${ASHLEY_REPO:-LBYPatrick/ashley}"
agent_args=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --binary|--source|--version|--install-dir)
            [[ $# -ge 2 && -n "$2" ]] || { echo "$1 requires a value" >&2; exit 1; }
            case "$1" in
                --binary) binary="$2" ;;
                --source) source_dir="$2" ;;
                --version) version="$2" ;;
                --install-dir) install_dir="$2" ;;
            esac
            shift 2 ;;
        --claude|--codex|--grok|--opencode|--kilo|--hermes|--antigravity|--qwen|--qoder|--both|--all)
            agent_args+=("$1"); shift ;;
        --help)
            echo 'Usage: migrate-python.sh [--version VERSION | --binary PATH] [--source CHECKOUT] [--install-dir DIR] [--AGENT ...]'
            echo 'Defaults: latest stable release, detected checkout, ~/.local/bin, and skills for detected agents.'
            exit 0 ;;
        *) echo "Unknown option: $1" >&2; exit 1 ;;
    esac
done
[[ -z "$binary" || -z "$version" ]] || { echo 'Choose --binary or --version, not both.' >&2; exit 1; }
launcher="$install_dir/ash"
native_binary() {
    [[ -f "$1" ]] || return 1
    case "$(od -An -tx1 -N4 "$1" | tr -d ' \n')" in
        7f454c46|cffaedfe|feedfacf|cefaedfe|feedface|cafebabe|bebafeca) return 0 ;;
        *) return 1 ;;
    esac
}
# Resolve the legacy launcher without ever executing it (its runtime may be gone).
if [[ -z "$source_dir" && -L "$launcher" ]] && ! native_binary "$launcher"; then
    resolved="$launcher"
    for ((depth=0; depth<40; depth++)); do
        [[ -L "$resolved" ]] || break
        target="$(readlink "$resolved")"
        if [[ "$target" == /* ]]; then resolved="$target"; else resolved="$(dirname "$resolved")/$target"; fi
    done
    if [[ -f "$resolved" && "$(basename "$(dirname "$resolved")")" == bin ]]; then
        legacy_root="$(cd "$(dirname "$resolved")/.." && pwd)"
        if [[ -d "$legacy_root/skills" ]]; then source_dir="$legacy_root"; fi
    fi
fi
standalone=false
if [[ -z "$source_dir" ]] && native_binary "$launcher"; then standalone=true; fi
if [[ "$standalone" == false && -z "$source_dir" && -d "${ASHLEY_DIR:-$HOME/.ashley/repo}/skills" ]]; then
    source_dir="${ASHLEY_DIR:-$HOME/.ashley/repo}"
fi
if [[ -n "$source_dir" ]]; then
    [[ -d "$source_dir/skills" ]] || { echo "Not an Ashley source directory: $source_dir" >&2; exit 1; }
    source_dir="$(cd "$source_dir" && pwd)"
fi
tmp="$(mktemp -d)"
candidate=""
trap 'rm -rf "$tmp"; if [[ -n "$candidate" ]]; then rm -f "$candidate"; fi' EXIT
if [[ -n "$binary" ]]; then
    [[ -f "$binary" ]] || { echo "Binary not found: $binary" >&2; exit 1; }
    cp "$binary" "$tmp/ash"
else
    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    if [[ -f "$script_dir/install.sh" ]]; then
        cp "$script_dir/install.sh" "$tmp/install.sh"
    else
        curl --retry 3 -fsSL "https://raw.githubusercontent.com/$repo/main/scripts/install.sh" -o "$tmp/install.sh"
    fi
    version_args=()
    if [[ -n "$version" ]]; then version_args=(--version "$version"); fi
    ASHLEY_BOOTSTRAP=1 ASHLEY_MIGRATION_STAGING=1 bash "$tmp/install.sh" --install-dir "$tmp" ${version_args[@]+"${version_args[@]}"}
fi
# Reject Python/shell launchers before executing a user-supplied --binary.
native_binary "$tmp/ash" || { echo 'Migration requires a native Ashley release binary.' >&2; exit 1; }
chmod 755 "$tmp/ash"
[[ "$("$tmp/ash" __runtime 2>/dev/null)" == rust ]] || { echo 'Migration requires an Ashley Rust release binary.' >&2; exit 1; }
"$tmp/ash" --version
mkdir -p "$install_dir" "$HOME/.ashley/migrations"
backup="$(mktemp -d "$HOME/.ashley/migrations/ashley-to-rust-XXXXXX")"
if [[ -e "$launcher" || -L "$launcher" ]]; then cp -Pp "$launcher" "$backup/ash"; fi
printf 'Legacy source: %s\nLauncher: %s\n' "$source_dir" "$launcher" > "$backup/origin.txt"
echo "Migration backup: $backup"
# Snapshot only user skill data, never the checkout's .venv or live SQLite files.
skill_data=()
if [[ "$standalone" == false ]]; then skill_data=(skills components res generated); fi
for directory in ${skill_data[@]+"${skill_data[@]}"}; do
    destination="$HOME/.ashley/$directory"
    [[ ! -L "$destination" ]] || { echo "Refusing symlinked user data directory: $destination" >&2; exit 1; }
    if [[ -d "$destination" ]]; then
        [[ -z "$(find "$destination" -type l -print -quit)" ]] || { echo "User skill data contains symlinks: $destination" >&2; exit 1; }
        cp -Rp "$destination" "$backup/$directory"
    fi
    if [[ -n "$source_dir" && -d "$source_dir/$directory" && "$source_dir" != "$HOME/.ashley" ]]; then
        [[ -z "$(find "$source_dir/$directory" -type l -print -quit)" ]] || { echo "Legacy skill data contains symlinks: $source_dir/$directory" >&2; exit 1; }
        # Copy missing files explicitly: cp -n has different exit semantics
        # across macOS and Linux when a destination already exists.
        mkdir -p "$destination"
        while IFS= read -r -d '' file; do
            relative="${file#"$source_dir/$directory/"}"
            if [[ -e "$destination/$relative" ]]; then continue; fi
            mkdir -p "$(dirname "$destination/$relative")"
            cp -p "$file" "$destination/$relative"
        done < <(find "$source_dir/$directory" -type f -print0)
    fi
done
if [[ "$standalone" == false && ${#agent_args[@]} -eq 0 ]]; then
    keys=(claude codex grok opencode kilo hermes antigravity qwen qoder)
    directories=(
        "${CLAUDE_CONFIG_DIR:-$HOME/.claude}" "${CODEX_HOME:-$HOME/.codex}"
        "${GROK_HOME:-$HOME/.grok}" "${OPENCODE_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/opencode}"
        "$HOME/.kilo" "${HERMES_HOME:-$HOME/.hermes}" "$HOME/.gemini/antigravity-cli"
        "${QWEN_HOME:-$HOME/.qwen}" "$HOME/.qoder"
    )
    for i in "${!keys[@]}"; do
        key="${keys[$i]}"
        case "$key" in
            antigravity) executables=(agy) ;;
            qoder) executables=(qoder qodercli) ;;
            *) executables=("$key") ;;
        esac
        for executable in "${executables[@]}"; do
            if [[ -d "${directories[$i]}" ]] || command -v "$executable" >/dev/null 2>&1 ||
                [[ -x "$HOME/.local/bin/$executable" || -x "$HOME/.$key/bin/$executable" ]]; then
                agent_args+=("--$key")
                break
            fi
        done
    done
fi
# Imported definitions/resources are a persistent user overlay; no checkout is needed.
if [[ ${#agent_args[@]} -gt 0 ]]; then
    legacy_args=()
    if [[ -n "$source_dir" ]]; then legacy_args=(--legacy-root "$source_dir"); fi
    prefs="$HOME/.ashley/prefs.json"
    if [[ -e "$prefs" || -L "$prefs" ]]; then cp -Pp "$prefs" "$backup/prefs.json"; fi
    status=0
    "$tmp/ash" install --skills-only "${agent_args[@]}" ${legacy_args[@]+"${legacy_args[@]}"} || status=$?
    if [[ -e "$backup/prefs.json" || -L "$backup/prefs.json" ]]; then
        candidate="$(mktemp "$HOME/.ashley/.prefs-migrate-XXXXXX")"
        cp -Pp "$backup/prefs.json" "$candidate"
        mv -f "$candidate" "$prefs"
        candidate=""
    else
        rm -f "$prefs"
    fi
    [[ "$status" == 0 ]] || exit "$status"
fi
candidate="$(mktemp "$install_dir/.ash-migrate-XXXXXX")"
cp "$tmp/ash" "$candidate"
chmod 755 "$candidate"
mv -f "$candidate" "$launcher"
candidate=""
echo "Migrated to Ashley for Rust: $launcher"
echo "You can use your existing settings, history, and sessions with the Rust executable."
echo "Start a new shell (or run hash -r), then run: ash --version"
echo "Launcher backup: $backup/ash (if a previous launcher existed)."
