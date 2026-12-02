import contextlib
import json
import os
import re
import shlex
import shutil
import signal
import socket
import subprocess
import tempfile
import time
from pathlib import Path

from support import BINARY, Sandbox, link, until, write


class SessionTests(Sandbox):
    def mosh(self, *args):
        server, client = shutil.which("mosh-server"), shutil.which("mosh-client")
        if not server or not client:
            self.skipTest("Mosh client and server are unavailable")
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
            probe.bind(("127.0.0.1", 0))
            port = str(probe.getsockname()[1])
        result = self.cmd(
            server, "new", "-s", "-i", "127.0.0.1", "-p", port, "--", BINARY, *args
        )
        message = result.stdout + result.stderr
        connection = re.search(r"MOSH CONNECT (\d+) (\S+)", message)
        self.assertIsNotNone(connection, message)
        pid = re.search(r"pid = (\d+)", message)
        if pid:

            def stop():
                with contextlib.suppress(ProcessLookupError):
                    os.kill(int(pid[1]), signal.SIGTERM)

            self.addCleanup(stop)
        self.env.update(MOSH_KEY=connection[2], MOSH_PREDICTION_DISPLAY="never")
        return self.terminal(client, "127.0.0.1", connection[1])

    def test_mosh_workspace(self):
        self.env["MOSH_IP"] = "127.0.0.1"
        p = self.mosh()
        p.expect("What would you like")
        p.send("\x10")
        p.expect("Commands")
        p.send("New run\r")
        p.expect("Describe what you want")
        p.send("\x1b[200~mobile task\nkeep this line\x1b[201~")
        p.expect("keep this line")
        p.next_screen("\x13")
        p.expect("Search skills")
        p.send("p")
        p.expect("52;c;")
        p.send("\x03")
        p.finish()

    def test_ssh_workspace(self):
        sshd = shutil.which("sshd") or "/usr/sbin/sshd"
        if not Path(sshd).is_file() or not all(
            shutil.which(k) for k in ("ssh", "ssh-keygen")
        ):
            self.skipTest("SSH server or client is unavailable")
        for key in ("host", "client"):
            self.cmd(
                "ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", self.base / key
            )
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        config = write(
            self.base / "sshd_config",
            f"""Port {port}
ListenAddress 127.0.0.1
HostKey {self.base}/host
PidFile {self.base}/sshd.pid
AuthorizedKeysFile {self.base}/client.pub
StrictModes no
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
""",
        )
        daemon = subprocess.Popen(
            [sshd, "-D", "-e", "-f", config], stderr=subprocess.PIPE
        )

        def cleanup():
            daemon.terminate()
            daemon.communicate(timeout=5)

        self.addCleanup(cleanup)
        for n in range(100):
            if daemon.poll() is not None:
                self.skipTest(
                    "Isolated SSH server unavailable: " + daemon.stderr.read().decode()
                )
            try:
                socket.create_connection(("127.0.0.1", port), timeout=0.15).close()
                break
            except OSError:
                time.sleep(0.025)
        else:
            self.fail("Isolated SSH server did not become ready")
        env = [f"{k}={v}" for k, v in self.env.items()]
        command = (
            "cd "
            + shlex.quote(str(self.home))
            + " && "
            + shlex.join(["env", "-i", *env, str(BINARY)])
        )
        p = self.terminal(
            "ssh",
            "-tt",
            "-F",
            "/dev/null",
            "-p",
            str(port),
            "-i",
            self.base / "client",
            "-o",
            "BatchMode=yes",
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "UserKnownHostsFile=" + str(self.base / "known_hosts"),
            "127.0.0.1",
            command,
        )
        p.expect("What would you like")
        p.send("\x1b[50;5u")
        p.expect("Describe what you want")
        p.send("\x1b[200~SSH task\nsecond line\x1b[201~")
        p.expect("second line")
        p.send("\x03")
        p.finish()

    def test_detached_agent_completion_and_hooks(self):
        self.zellij()
        payload = shlex.quote(
            json.dumps({"session_id": "tracked-codex", "cwd": str(self.home)})
        )
        self.env["ASH_TEST_BINARY"] = str(BINARY)
        write(
            self.tools / "codex",
            f"""#!/bin/sh
set -eu
test "$1" = --no-daemon
shift
test "$1" = -c
case "$2" in hooks.SessionStart=*) ;; *) exit 12;; esac
shift 2
test "$1" = -c
case "$2" in hooks.Stop=*) ;; *) exit 12;; esac
shift 2
test "$#" = 1
printf %s {payload} | "$ASH_TEST_BINARY" __record-agent-session-env
echo agent-start
printf %s "$1" > "$HOME/agent-args"
exit 7
""",
            mode=0o755,
        )
        write(
            self.state / "config.yaml",
            """hooks:
  global:
    before_run: 'echo before > before-hook'
    after_run: 'echo $ASHLEY_EXIT_CODE:$ASHLEY_SESSION_ID > after-hook'
    on_error: 'echo error > error-hook'
""",
        )
        question = "literal $HOME `text` " + "x" * 8000
        self.ash("run", "--codex", "--detached", "raw", question)
        (session,) = json.loads(self.ash("sessions", "--json"))
        sid = session["id"]
        until(lambda: (self.home / "error-hook").exists())
        self.assertEqual((self.home / "before-hook").read_text(), "before\n")
        self.assertEqual((self.home / "after-hook").read_text(), f"7:{sid}\n")
        self.assertEqual((self.home / "agent-args").read_text(), question)
        (row,) = json.loads(self.ash("history", "show", "--json"))
        self.assertEqual(
            [
                row[k]
                for k in (
                    "exit_code",
                    "outcome",
                    "session_id",
                    "detached",
                    "agent_session_id",
                )
            ],
            [7, "failure", sid, True, "tracked-codex"],
        )
        self.assertIn("agent-start", self.ash("logs", sid))
        self.ash("kill", sid)
        self.assertEqual(json.loads(self.ash("sessions", "--json")), [])
        self.assertTrue(Path(session["log_file"]).exists())
        self.assertFalse(list((self.state / "sessions").glob(".ashley-job-*.json")))

    def pane_script(self, mouse):
        mode = (
            "printf '\\033[?1000h\\033[?1006h'"
            if mouse
            else (
                'i=0; while [ $i -lt 100 ]; do echo "scrollback $i"; i=$((i+1)); done'
            )
        )
        return f"""#!/bin/sh
stty raw -echo
while [ ! -f ready ]; do sleep 0.05; done
{mode}
printf '\\033[?2004h\\033]52;c;YXNobGV5LWNsaXBib2FyZA==\\007READY\\r\\n'
cat > received
"""

    def check_zellij(self, mouse, remote):
        zellij = self.zellij()
        write(self.tools / "claude", self.pane_script(mouse), mode=0o755)
        self.ash(
            "run", "--claude", "--detached", "--name", "Remote test", "raw", "test"
        )
        (session,) = json.loads(self.ash("sessions", "--json"))
        self.assertEqual(session["backend"], "zellij")
        self.assertEqual(session["name"], "Remote test")
        args = ("attach", session["id"])
        p = self.mosh(*args) if remote else self.terminal(BINARY, *args)
        p.expect("Detach")
        write(self.home / "ready", "")
        p.expect("READY")
        p.expect("52;c;")
        p.send("\x02/READY\r")
        p.expect("SEARCHING")
        p.send("q")
        p.send("\x1b[<64;10;10M")
        if mouse:
            p.send("\x1b[<65;10;10M")
        else:
            p.send("\x02s\x1b[5~q")
        pasted = "\x1b[200~pasted 界\nsecond line\x1b[201~"
        p.send(pasted)
        received = self.home / "received"
        until(lambda: received.exists() and pasted.encode() in received.read_bytes())
        if mouse:
            for prefix in (b"\x1b[<64;", b"\x1b[<65;"):
                self.assertIn(prefix, received.read_bytes())
        p.resize(50, 24)

        def resized():
            result = self.cmd(
                zellij,
                "--session",
                session["zellij_session"],
                "action",
                "list-panes",
                "--json",
                ok=False,
            )
            return (
                result.returncode == 0
                and json.loads(result.stdout)[0]["pane_columns"] == 50
            )

        until(resized)
        p.send("\x02d")
        p.finish()
        p = self.terminal(BINARY, *args)
        p.expect("READY")
        p.send("\x02d")
        p.finish()
        self.assertIn("READY", self.ash("logs", session["id"]))
        self.ash("kill", session["id"])

    def test_zellij_mouse_resize_and_detach(self):
        self.check_zellij(True, False)

    def test_zellij_scroll_and_paste(self):
        self.check_zellij(False, False)

    def test_zellij_over_mosh(self):
        self.check_zellij(True, True)

    def test_legacy_tmux_attach(self):
        self.check_tmux(True)

    def test_legacy_tmux_scrollback(self):
        self.check_tmux(False)

    def check_tmux(self, mouse):
        tmux = shutil.which("tmux")
        if not tmux:
            self.skipTest("tmux is unavailable")
        link(tmux, self.tools / "tmux")
        # A private socket prevents tests from touching other tmux sessions.
        # Unix socket paths have tight length limits on macOS.
        with tempfile.TemporaryDirectory(dir="/tmp", prefix="asht-") as socket_dir:
            self.env["TMUX_TMPDIR"] = socket_dir
            write(self.home / "pane.sh", self.pane_script(mouse), mode=0o755)
            self.cmd(
                tmux,
                "-f",
                "/dev/null",
                "new-session",
                "-d",
                "-s",
                "ashley-legacy",
                "sh pane.sh",
            )
            try:
                write(
                    self.state / "sessions/legacy.json",
                    json.dumps(
                        {
                            "id": "legacy",
                            "skill": "raw",
                            "tmux_session": "ashley-legacy",
                            "cwd": str(self.home),
                            "log_file": str(self.home / "old.log"),
                        }
                    ),
                )
                p = self.terminal(BINARY, "attach", "legacy")
                p.expect_bytes(b"\x1b[?1006h")
                write(self.home / "ready", "")
                p.expect("READY")
                self.assertEqual(
                    self.cmd(tmux, "show-buffer").stdout.strip(), "ashley-clipboard"
                )
                p.send("\x1b[<64;10;10M")
                if mouse:
                    p.send("\x1b[<65;10;10M")
                else:

                    def pane_mode():
                        return self.cmd(
                            tmux,
                            "display-message",
                            "-p",
                            "-t",
                            "ashley-legacy",
                            "#{pane_in_mode}",
                        ).stdout.strip()

                    until(lambda: pane_mode() == "1")
                    p.send("q")
                    until(lambda: pane_mode() == "0")
                paste = "\x1b[200~test paste\x1b[201~"
                p.send(paste)
                until(
                    lambda: (
                        (self.home / "received").exists()
                        and paste.encode() in (self.home / "received").read_bytes()
                    )
                )
                received = (self.home / "received").read_bytes()
                if mouse:
                    for prefix in (b"\x1b[<64;", b"\x1b[<65;"):
                        self.assertIn(prefix, received)
            finally:
                self.cmd(tmux, "kill-server", ok=False)
