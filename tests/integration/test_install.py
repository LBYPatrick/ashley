import hashlib
import json
import os
import platform
import shutil
import subprocess
import tarfile
import tempfile
from pathlib import Path

from support import AGENT_DIRS, BINARY, ROOT, VERSION, Sandbox, link, write

SCRIPTS = ROOT / "scripts"
LEGACY = b"\npath\tgithub.com/LBYPatrick/ashley/cmd/ash\n"
PLATFORM = platform.system().lower()
ARCH = {"aarch64": "arm64", "x86_64": "amd64"}.get(
    platform.machine(), platform.machine()
)
ARCHIVE = f"ashley-{VERSION}-{PLATFORM}-{ARCH}.tar.gz"

CURL = """#!/bin/bash
set -eu
while [[ $# -gt 0 ]]; do
    case "$1" in
        -o) output="$2"; shift 2 ;;
        --retry) shift 2 ;;
        -fsSL|-fSL|--progress-bar) shift ;;
        https://github.com/*/releases/download/*) source="$FIXTURE_DIR/${1##*/}"; shift ;;
        https://raw.githubusercontent.com/*/main/scripts/install.sh) source="$INSTALL_SCRIPT"; shift ;;
        *) exit 90 ;;
    esac
done
cp "$source" "$output"
"""


class InstallTests(Sandbox):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory(prefix="ash-archive-")
        cls.addClassCleanup(temp.cleanup)
        directory = Path(temp.name)
        cls.archive = directory / ARCHIVE
        with tarfile.open(cls.archive, "w:gz", compresslevel=1) as tar:
            tar.add(BINARY, arcname="ash")
            tar.add(ROOT / "LICENSE", arcname="LICENSE")
        cls.digest = hashlib.sha256(cls.archive.read_bytes()).hexdigest()

    def setUp(self):
        super().setUp()
        shutil.copy2(self.archive, self.base / ARCHIVE)
        self.manifest = write(
            self.base / (ARCHIVE + ".sha256"), f"{self.digest}  {ARCHIVE}\n"
        )
        write(self.tools / "curl", CURL, mode=0o755)
        self.env.update(
            FIXTURE_DIR=str(self.base), INSTALL_SCRIPT=str(SCRIPTS / "install.sh")
        )

    def install(self, *args, ok=True):
        return self.cmd(
            "/bin/bash",
            SCRIPTS / "remote-install.sh",
            "--version",
            VERSION,
            *args,
            ok=ok,
        )

    def test_host_release_archive(self):
        subprocess.run(
            ["bash", "scripts/release/package.sh", PLATFORM, ARCH],
            cwd=ROOT,
            check=True,
            capture_output=True,
            timeout=480,
        )
        path = ROOT / "dist" / ARCHIVE
        self.assertEqual(
            (path.parent / (ARCHIVE + ".sha256")).read_text().split(),
            [hashlib.sha256(path.read_bytes()).hexdigest(), ARCHIVE],
        )
        with tarfile.open(path) as tar:
            self.assertEqual(set(tar.getnames()), {"ash", "LICENSE"})
            self.assertEqual(
                tar.extractfile("LICENSE").read(), (ROOT / "LICENSE").read_bytes()
            )
            info = tar.getmember("ash")
            self.assertTrue(info.isfile() and info.mode & 0o111)
            with (self.base / "ash").open("wb") as output:
                shutil.copyfileobj(tar.extractfile(info), output)
        executable = self.base / "ash"
        executable.chmod(0o700)
        self.assertEqual(
            self.cmd(executable, "--version").stdout, f"ashley {VERSION}\n"
        )
        self.assertEqual(self.cmd(executable, "__runtime").stdout, "rust\n")

    def test_remote_install_selectors(self):
        for options, dirs in [
            (("--binary-only",), ()),
            (("--skills-only", "--codex"), (".codex",)),
            (("--skills-only", "--agent=all"), AGENT_DIRS),
        ]:
            with self.subTest(args=options):
                self.install(*options)
                self.assertEqual(self.cmd(self.dest, "__runtime").stdout, "rust\n")
                self.check_skills(dirs)
                for name in set(AGENT_DIRS) - set(dirs):
                    self.assertFalse((self.home / name / "skills/a-feat").exists())
        for args in (["--agent", "unknown"], ["--install-dir"], ["--wrong-flag"]):
            self.assertNotEqual(self.install(*args, ok=False).returncode, 0)

    def test_remote_install_agent_overrides(self):
        self.env["ASHLEY_AGENT"] = "qoder"
        self.install("--skills-only", "--hermes", "--antigravity", "--agent", "qwen")
        self.check_skills([".hermes", ".gemini/antigravity-cli", ".qwen"])
        self.assertFalse((self.home / ".qoder/skills").exists())
        self.install("--skills-only")
        self.check_skills([".qoder"])
        self.assertFalse((self.home / ".claude/skills").exists())

    def test_wrong_archive_leaves_previous_launcher(self):
        old = write(self.dest, "previous launcher", mode=0o755)
        for manifest in (
            f"{self.digest}  wrong-name\n",
            "0" * 64 + "  " + ARCHIVE + "\n",
        ):
            self.manifest.write_text(manifest)
            self.assertNotEqual(self.install("--binary-only", ok=False).returncode, 0)
            self.assertEqual(old.read_text(), "previous launcher")
            self.assertFalse((self.state / "migrations").exists())
        self.assertNotEqual(
            self.cmd(
                "/bin/bash",
                SCRIPTS / "install.sh",
                "--binary",
                "/bin/echo",
                "--install-dir",
                old.parent,
                ok=False,
            ).returncode,
            0,
        )
        self.assertEqual(old.read_text(), "previous launcher")

    def test_unrelated_native_shadow(self):
        shadow = self.tools / "ash"
        shutil.copy("/bin/echo", shadow)
        previous = shadow.read_bytes()
        self.assertIn(
            "Another executable is first on PATH", self.install("--binary-only").stdout
        )
        self.assertEqual(shadow.read_bytes(), previous)
        self.assertFalse(shadow.is_symlink())
        self.assertFalse((self.state / "migrations").exists())

    def checkout(self):
        source = self.state / "repo"
        launcher = source / "bin/ash"
        launcher.parent.mkdir(parents=True)
        shutil.copy2(ROOT / "tests/integration/testdata/python-launcher.sh", launcher)
        launcher.chmod(0o755)
        write(
            source / "skills/custom.jsonc",
            json.dumps(
                {
                    "name": "a-custom",
                    "description": "Custom skill",
                    "components": ["components/custom.md"],
                    "resources": [],
                    "output": "generated/a-custom/SKILL.md",
                }
            ),
        )
        write(source / "components/custom.md", "Preserve my workflow")
        write(source / "generated/a-custom/SKILL.md", "My edited custom prompt.")
        write(source / "generated/a-custom/helper.sh", "#!/bin/sh\n", mode=0o755)
        link("../../.ashley/repo/bin/ash", self.dest)
        link(source / "generated/a-custom", self.home / ".codex/skills/a-custom")
        write(self.state / "prefs.json", '{"agent":"codex"}')
        write(self.state / "config.yaml", "custom: retained\n")
        self.legacy_database()
        return source

    def check_checkout(self, offline):
        source = self.checkout()
        self.env.update(
            HERMES_HOME=str(self.home / "custom hermes"),
            QWEN_HOME=str(self.home / "custom qwen"),
        )
        for directory in ("custom hermes", "custom qwen"):
            link(
                source / "generated/a-custom",
                self.home / directory / "skills/a-custom",
            )
        before_db = self.database.read_bytes()
        shadow = self.tools / "ash"
        if offline:
            for executable in ("agy", "qodercli"):
                write(self.tools / executable, "fixture", mode=0o755)
            self.cmd("/bin/bash", SCRIPTS / "migrate-python.sh", "--binary", BINARY)
        else:
            for directory in (".gemini/antigravity-cli", ".qoder"):
                (self.home / directory / "skills").mkdir(parents=True)
            link(source / "bin/ash", shadow)
            self.install("--binary-only")
            self.assertEqual(shadow.readlink(), self.dest)
        self.assertFalse(self.dest.is_symlink())
        backups = [
            p / "ash" for p in (self.state / "migrations").glob("ashley-to-rust-*")
        ]
        self.assertEqual(len(backups), 1)
        self.assertEqual(str(backups[0].readlink()), "../../.ashley/repo/bin/ash")
        self.assertEqual(self.database.read_bytes(), before_db)
        self.assertEqual(
            json.loads((self.state / "prefs.json").read_text()), {"agent": "codex"}
        )
        self.assertEqual((self.state / "config.yaml").read_text(), "custom: retained\n")
        shutil.rmtree(source)
        for directory in (
            ".codex",
            "custom hermes",
            ".gemini/antigravity-cli",
            "custom qwen",
            ".qoder",
        ):
            helper = self.home / directory / "skills/a-custom/helper.sh"
            self.assertTrue(os.access(helper, os.X_OK), helper)
            self.assertTrue(helper.resolve().is_relative_to(self.state / "generated"))
        self.assertIn(
            "Preserve my workflow",
            self.cmd(self.dest, "prompt", "custom", "task").stdout,
        )
        self.assertIn(
            "Old session retained", self.cmd(self.dest, "history", "show").stdout
        )

    def test_checkout_remote(self):
        self.check_checkout(False)

    def test_checkout_offline(self):
        self.check_checkout(True)

    def test_invalid_import_retains_launcher(self):
        source = self.checkout()
        write(source / "skills/custom.jsonc", "{invalid")
        self.assertNotEqual(self.install("--binary-only", ok=False).returncode, 0)
        self.assertTrue(self.dest.is_symlink())
        self.assertEqual((self.state / "prefs.json").read_text(), '{"agent":"codex"}')
        (backup,) = (self.state / "migrations").iterdir()
        self.assertTrue((backup / "ash").is_symlink())

    def test_protected_shadow_retains_launcher(self):
        if os.geteuid() == 0:
            self.skipTest("root can replace a launcher in a protected directory")
        source = self.checkout()
        other = self.home / "protected"
        link(source / "bin/ash", other / "ash")
        self.env["PATH"] = str(other) + ":" + self.env["PATH"]
        other.chmod(0o555)
        self.addCleanup(other.chmod, 0o755)
        self.assertNotEqual(self.install("--binary-only", ok=False).returncode, 0)
        self.assertTrue(self.dest.is_symlink())
        self.assertFalse((self.state / "migrations").exists())

    def check_native_migration(self, location):
        # Installer recognition reads only magic bytes and the historical main
        # package path. The fixture is deliberately never executable as a program.
        old = self.tools / "ash" if location == "shadow" else self.dest
        old.parent.mkdir(parents=True, exist_ok=True)
        original = b"\x7fELF" + LEGACY
        old.write_bytes(original)
        old.chmod(0o755)
        self.legacy_database()
        prefs = write(self.state / "prefs.json", '{"agent":"codex","custom":true}')
        write(self.state / "repo/skills/stale.jsonc", "invalid")
        previous_db = self.database.read_bytes()
        if location == "offline":
            self.cmd("/bin/bash", SCRIPTS / "migrate-python.sh", "--binary", BINARY)
        elif location == "local":
            self.cmd(
                "/bin/bash", SCRIPTS / "dev/install-local.sh", BINARY, self.dest.parent
            )
        else:
            self.install("--binary-only")
        self.assertEqual(self.database.read_bytes(), previous_db)
        self.assertEqual(prefs.read_text(), '{"agent":"codex","custom":true}')
        self.assertFalse((self.state / "skills/stale.jsonc").exists())
        if location == "shadow":
            self.assertEqual(old.readlink(), self.dest)
        self.assertEqual(self.cmd(self.dest, "__runtime").stdout, "rust\n")
        (backup,) = (self.state / "migrations").glob("ashley-to-rust-*")
        self.assertEqual(
            (backup / ("path-ash" if location == "shadow" else "ash")).read_bytes(),
            original,
        )
        self.install("--binary-only")
        self.assertEqual(len(list((self.state / "migrations").iterdir())), 1)

    def test_native_migration_in_place(self):
        self.check_native_migration("destination")

    def test_native_migration_on_path(self):
        self.check_native_migration("shadow")

    def test_native_migration_local(self):
        self.check_native_migration("local")

    def test_native_migration_offline(self):
        self.check_native_migration("offline")

    def test_automatic_install(self):
        self.community_tools()
        profile = write(self.home / "profile.json", '{"agents":[]}')
        self.env.update(
            ASHLEY_AUTOMATED="1",
            ASHLEY_AUTOMATED_CONFIG=str(profile),
            HERMES_HOME=str(self.home / "custom hermes"),
            QWEN_HOME=str(self.home / "custom qwen"),
        )
        self.assertNotEqual(self.install(ok=False).returncode, 0)
        self.assertFalse(self.dest.exists())
        profile.write_text(
            '{"agents":["claude","codex","hermes","antigravity","qwen","qoder"],'
            '"skills_only":true,"community_skills":true}'
        )
        self.install()
        directories = [
            *AGENT_DIRS[:2],
            "custom hermes",
            ".gemini/antigravity-cli",
            "custom qwen",
            ".qoder",
        ]
        self.check_skills(directories)
        for directory in directories:
            skill = self.home / directory / "skills/modern-web-guidance/SKILL.md"
            self.assertTrue(skill.is_file(), skill)
        calls = (self.home / "community-calls").read_text()
        for repo in (
            "emilkowalski/skills",
            "GoogleChrome/modern-web-guidance",
            "vercel-labs/skills",
        ):
            selection = "find-skills" if repo == "vercel-labs/skills" else "*"
            self.assertIn(
                f"add {repo} --global --yes --skill {selection} --agent claude-code codex "
                "hermes-agent antigravity-cli qwen-code qoder",
                calls,
            )

    def test_external_skills_tool_is_opt_in(self):
        write(self.tools / "node", "#!/bin/sh\nexit 0\n", mode=0o755)
        write(
            self.tools / "npm",
            """#!/bin/sh
set -eu
if [ "$1" = prefix ]; then echo "$HOME/.ashley/tools"; exit; fi
echo "$*" > "$HOME/skills-installed"
mkdir -p "$HOME/.ashley/tools/bin"
printf '#!/bin/sh\necho test-skills\n' > "$HOME/.ashley/tools/bin/skills"
chmod +x "$HOME/.ashley/tools/bin/skills"
""",
            mode=0o755,
        )
        for setting in ("", "0", "1"):
            self.env["ASHLEY_INSTALL_SKILLS"] = setting
            result = self.install("--binary-only")
            self.assertEqual((self.home / "skills-installed").exists(), setting == "1")
            if setting == "1":
                self.assertIn("test-skills", result.stdout)
                self.assertIn(
                    "install --global --prefix",
                    (self.home / "skills-installed").read_text(),
                )

    def test_explicit_offline_import_keeps_user_override(self):
        source = self.checkout()
        custom = self.home / "custom location"
        source.rename(custom)
        self.dest.unlink()
        write(self.dest, "previous Python launcher", mode=0o755)
        agent_link = self.home / ".codex/skills/a-custom"
        agent_link.unlink()
        link(custom / "generated/a-custom", agent_link)
        override = write(self.state / "components/custom.md", "Existing user override")
        self.cmd(
            "/bin/bash",
            SCRIPTS / "migrate-python.sh",
            "--binary",
            BINARY,
            "--source",
            custom,
        )
        self.assertEqual(override.read_text(), "Existing user override")
        self.assertTrue(agent_link.resolve().is_relative_to(self.state / "generated"))
        (backup,) = (self.state / "migrations").glob("ashley-to-rust-*")
        self.assertEqual((backup / "ash").read_text(), "previous Python launcher")

    def test_offline_refuses_script_before_backup(self):
        source = self.checkout()
        result = self.cmd(
            "/bin/bash",
            SCRIPTS / "migrate-python.sh",
            "--binary",
            source / "bin/ash",
            ok=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.dest.is_symlink())
        self.assertFalse((self.state / "migrations").exists())

    def test_custom_binary_installers_offer_correct_shell_directory(self):
        del self.env["ASHLEY_DEFER_SHELL_SETUP"]
        for index, args in enumerate(
            (
                (SCRIPTS / "install.sh", "--version", VERSION),
                (SCRIPTS / "remote-install.sh", "--version", VERSION, "--binary-only"),
                (SCRIPTS / "dev/install-local.sh", BINARY),
            )
        ):
            with self.subTest(script=args[0].name):
                dest = self.home / f"custom tools {index}"
                options = (
                    (dest,)
                    if args[0].name == "install-local.sh"
                    else ("--install-dir", dest)
                )
                p = self.terminal(
                    "/bin/bash",
                    "--noprofile",
                    "--norc",
                    "-i",
                    "-c",
                    '"$@"; exit "$?"',
                    "fixture",
                    "/bin/bash",
                    *args,
                    *options,
                )
                p.expect("Append missing Ashley shell settings? [y/N]", timeout=25)
                p.send("yes\n")
                p.finish()
                self.assertIn(str(dest), (self.home / ".bashrc").read_text())
