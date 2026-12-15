"""Run black-box tests with isolated homes and pseudo-terminals."""

import errno
import fcntl
import os
import platform
import pty
import re
import select
import shutil
import signal
import sqlite3
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BINARY = Path(os.environ.get("ASHLEY_TEST_BINARY", ROOT / "build" / "ash")).resolve()
VERSION = (ROOT / "VERSION").read_text().strip()
AGENT_DIRS = (
    ".claude",
    ".codex",
    ".grok",
    ".config/opencode",
    ".kilo",
    ".hermes",
    ".gemini/antigravity-cli",
    ".qwen",
    ".qoder",
)


def write(path, content, *, mode=0o600):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)
    path.chmod(mode)
    return path


def link(source, dest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.symlink_to(source)


def until(predicate, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.04)
    raise AssertionError("Timed out waiting for process output or filesystem state")


class Terminal:
    def __init__(self, argv, cwd, env):
        self.master, slave = pty.openpty()
        self.resize(120, 40)

        attach_terminal = (
            "import fcntl, os, sys, termios\n"
            "fcntl.ioctl(0, termios.TIOCSCTTY, 0)\n"
            "os.execvp(sys.argv[1], sys.argv[1:])"
        )
        try:
            self.process = subprocess.Popen(
                [sys.executable, "-c", attach_terminal, *argv],
                cwd=cwd,
                env=env,
                stdin=slave,
                stdout=slave,
                stderr=slave,
                start_new_session=True,
            )
        except BaseException:
            os.close(self.master)
            raise
        finally:
            os.close(slave)
        self.data = bytearray()
        self.offset = 0
        self.stop = threading.Event()
        self.reader = threading.Thread(target=self.drain, daemon=True)
        self.reader.start()

    def resize(self, cols, rows):
        fcntl.ioctl(
            self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0)
        )

    def send(self, text):
        os.write(self.master, text.encode())

    def drain(self):
        while not self.stop.is_set():
            if not select.select([self.master], [], [], 0.08)[0]:
                continue
            try:
                buf = os.read(self.master, 65536)
            except OSError as error:
                if error.errno == errno.EIO:
                    return
                raise
            if not buf:
                return
            self.data.extend(buf)

    def expect(self, text, timeout=12):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            time.sleep(0.02)
            clean = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", self.data[self.offset :])
            # Mosh may move the cursor over a space instead of printing it.
            if text.encode() in clean or b"".join(text.encode().split()) in b"".join(
                clean.split()
            ):
                return
            if self.process.poll() is not None:
                break
        raise AssertionError(f"Missing {text!r}: {bytes(self.data[-1200:])!r}")

    def expect_bytes(self, marker):
        until(lambda: marker in self.data[self.offset :])

    def next_screen(self, keys):
        self.offset = len(self.data)
        self.send(keys)

    def finish(self):
        self.process.wait(timeout=12)
        self.reader.join(timeout=1)
        if self.process.returncode:
            raise AssertionError(
                f"Process exited {self.process.returncode}: {bytes(self.data[-800:])!r}"
            )

    def close(self):
        if self.process.poll() is None:
            os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait()
        self.stop.set()
        self.reader.join()
        os.close(self.master)


class Sandbox(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="ash-tests-")
        self.addCleanup(temporary.cleanup)
        self.base = Path(temporary.name).resolve()
        self.home = self.base / "home with spaces"
        self.home.mkdir()
        self.tools = self.base / "bin"
        self.tools.mkdir()
        self.env = {
            "HOME": str(self.home),
            "PATH": str(self.tools) + ":/usr/bin:/bin",
            "XDG_DATA_HOME": str(self.home / "data"),
            "XDG_CONFIG_HOME": str(self.home / ".config"),
            "TERM": "xterm-256color",
            "LANG": "en_US.UTF-8" if platform.system() == "Darwin" else "C.UTF-8",
            "SHELL": "/bin/bash",
            "ASHLEY_DEFER_SHELL_SETUP": "1",
        }
        if "LLVM_PROFILE_FILE" in os.environ:
            self.env["LLVM_PROFILE_FILE"] = os.environ["LLVM_PROFILE_FILE"]
        self.dest = self.home / ".local/bin/ash"
        self.state = self.home / ".ashley"

    def cmd(self, *args, ok=True, input=None):
        result = subprocess.run(
            args,
            check=False,
            input=input,
            capture_output=True,
            text=True,
            cwd=self.home,
            env=self.env,
            timeout=30,
        )
        if ok:
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result

    def ash(self, *args):
        return self.cmd(BINARY, *args).stdout

    def terminal(self, *args):
        term = Terminal(args, self.home, self.env)
        self.addCleanup(term.close)
        return term

    @property
    def database(self):
        base = self.home / (
            "Library/Application Support" if platform.system() == "Darwin" else "data"
        )
        return base / "ashley/history.db"

    def legacy_database(self):
        self.database.parent.mkdir(parents=True, exist_ok=True)
        with sqlite3.connect(self.database) as db:
            db.executescript("""
                CREATE TABLE invocations (id INTEGER PRIMARY KEY AUTOINCREMENT,
                  timestamp TEXT NOT NULL, skill TEXT NOT NULL, question TEXT NOT NULL DEFAULT '',
                  cwd TEXT NOT NULL DEFAULT '', permission TEXT NOT NULL DEFAULT 'default',
                  detached INTEGER NOT NULL DEFAULT 0, session_id TEXT NOT NULL DEFAULT '');
                INSERT INTO invocations(timestamp,skill,question)
                  VALUES ('2024-01-01T00:00:00+00:00','feat','Old session retained');
            """)

    def check_skills(self, directories):
        for directory in directories:
            skill = self.home / directory / "skills/a-feat/SKILL.md"
            self.assertTrue(skill.resolve().is_relative_to(self.state / "generated"))
            self.assertGreater(skill.stat().st_size, 1000)

    def community_tools(self):
        self.env["COMMUNITY_TEST_LOG"] = str(self.home / "community-calls")
        write(self.tools / "node", "#!/bin/sh\nexit 0\n", mode=0o755)
        write(self.tools / "npm", '#!/bin/sh\necho "$HOME/.ashley/tools"\n', mode=0o755)
        write(
            self.tools / "skills",
            """#!/bin/sh
set -eu
if [ -n "${ASHLEY_SKILLS_STAGE:-}" ]; then
    test -z "${HERMES_HOME:-}${QWEN_HOME:-}"
fi
echo "$*" >> "$COMMUNITY_TEST_LOG"
dir="$HOME/.agents/skills/${2##*/}"
mkdir -p "$dir"
echo "$2" > "$dir/SKILL.md"
""",
            mode=0o755,
        )

    def zellij(self):
        exe = shutil.which("zellij")
        if not exe:
            self.skipTest("Zellij is unavailable")
        link(exe, self.home / ".local/bin/zellij")
        sockets = tempfile.TemporaryDirectory(prefix="ashz-", dir="/tmp")
        self.addCleanup(sockets.cleanup)
        self.env["ZELLIJ_SOCKET_DIR"] = sockets.name

        # Clean only sessions created in this private socket directory.
        def cleanup():
            result = self.cmd(
                exe, "list-sessions", "--short", "--no-formatting", ok=False
            )
            for name in result.stdout.splitlines():
                if name.startswith("ashley-"):
                    self.cmd(exe, "kill-session", name, ok=False)

        self.addCleanup(cleanup)
        return exe
