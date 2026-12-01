"""Exercise release ordering with local command doubles. No remote is contacted."""
import json
import shutil
import subprocess

from support import ROOT, Sandbox, write


class Publisher(Sandbox):
    @classmethod
    def setUpClass(cls):
        output = subprocess.check_output(
            ["cargo", "build", "--locked", "--bin", "ash-release", "--message-format=json"],
            cwd=ROOT, text=True,
        )
        cls.helper = next(
            record["executable"] for record in map(json.loads, output.splitlines())
            if record.get("executable") and record["target"]["name"] == "ash-release"
        )

    def setUp(self):
        super().setUp()
        self.script = self.home / "scripts/release/publish.sh"
        self.script.parent.mkdir(parents=True)
        shutil.copy2(ROOT / "scripts/release/publish.sh", self.script)
        package = 'name = "ashley"\nversion = "0.4.0"\n'
        write(self.home / "Cargo.toml", "[package]\n" + package)
        write(self.home / "Cargo.lock", "version = 4\n[[package]]\n" + package)
        write(self.home / "VERSION", "0.4.0\n")
        write(self.home / "README.md", "img.shields.io/badge/version-0.4.0-blue")
        write(self.home / "docs/migration/status.json", '{"feature":false}')
        self.notes = write(self.home / "notes with spaces.md", "Literal `code` and $HOME.\n")
        self.log = self.base / "commands"
        self.env.update(V="0.4.0-alpha.1", YES="1", NOTES=str(self.notes),
                        VERSION_HELPER=self.helper, COMMAND_LOG=str(self.log))
        runner = write(self.tools / "runner", r'''#!/bin/bash
set -euo pipefail
name="${0##*/}"
{ printf '%s' "$name"; printf '\t%s' "$@"; printf '\n'; } >> "$COMMAND_LOG"
case "$name" in
    git)
        case "$1" in
            branch) echo "${TEST_BRANCH:-main}" ;;
            status) echo "${STRAY:-}" ;;
            rev-list) echo 0 ;;
            show-ref) exit 1 ;;
            rev-parse) echo abc123 ;;
            diff) exit 1 ;;
        esac ;;
    gh) if [[ "$1" == repo ]]; then echo https://github.com/example/ashley; fi ;;
    cargo)
        [[ "$*" == "run --quiet --locked --bin ash-release -- "* ]]
        shift 6
        exec "$VERSION_HELPER" "$@" ;;
    make) exit "${FAIL_GATE:-0}" ;;
esac
''', mode=0o755)
        for name in ["git", "gh", "cargo", "make"]:
            (self.tools / name).symlink_to(runner)

    def test_publish(self):
        self.cmd("/bin/bash", self.script)
        calls = self.log.read_text().splitlines()
        self.assertIn("git\tadd\tVERSION\tREADME.md\tCargo.toml\tCargo.lock", calls)
        self.assertLess(calls.index("make\tgate"), calls.index("git\tpush\torigin\tmain"))
        self.assertLess(calls.index("git\tpush\torigin\tmain"), calls.index("git\tpush\torigin\tv0.4.0-alpha.1"))
        create = next(line.split("\t") for line in calls if line.startswith("gh\trelease\tcreate\t"))
        for flag in ["--draft", "--prerelease", "--verify-tag"]:
            self.assertIn(flag, create)
        self.assertEqual(create[create.index("--notes-file") + 1], str(self.notes))
        self.assertEqual(self.notes.read_text(), "Literal `code` and $HOME.\n")

    def test_no_publication(self):
        original = self.env.copy()
        cases = ({"FAIL_GATE":"1"}, {"TEST_BRANCH":"feature"}, {"STRAY":" M unrelated.rs"},
                 {"V":"1.0.0"}, {"NOTES":str(self.base / "missing")}, {"YES":""})
        for change in cases:
            with self.subTest(change=change):
                self.log.write_text("")
                self.env = {**original, **change}
                result = self.cmd("/bin/bash", self.script, ok=False)
                preview = change == {"YES":""}
                self.assertEqual(result.returncode == 0, preview, result.stderr)
                calls = self.log.read_text()
                for operation in ("git\tpush", "gh\trelease\tcreate", "git\tcommit"):
                    self.assertNotIn(operation, calls)
                if preview:
                    self.assertIn("make\tgate", calls)
