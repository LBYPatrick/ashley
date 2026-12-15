import base64
import json
import sqlite3

from support import AGENT_DIRS, BINARY, VERSION, Sandbox, until, write


class TerminalTests(Sandbox):
    def quit(self, p):
        p.send("\x03")
        p.finish()
        self.assertIn(b"\x1b[?1049l", p.data)

    def test_screen_entry_points(self):
        for mono in ("", "1"):
            for args in (
                (),
                ("vibe",),
                ("sessions",),
                ("history", "browse"),
                ("create",),
            ):
                with self.subTest(args=args, mono=mono):
                    self.env["NO_COLOR"] = mono
                    if not mono:
                        del self.env["NO_COLOR"]
                    p = self.terminal(BINARY, *args)
                    p.expect("Ashley")
                    self.quit(p)

    def test_spanish_settings_override_terminal_region(self):
        self.env["LC_ALL"] = "es_ES.UTF-8"
        p = self.terminal(BINARY)
        p.expect("Ajustes")
        p.next_screen("\x1b[53;5u")
        p.expect("Idioma")
        p.next_screen("\t\t\t\r")
        p.expect("Español (Latinoamérica)")
        # Home selects Terminal. Move to the Latin American Spanish choice.
        p.next_screen("\x1b[H" + "\x1b[B" * 8 + "\r")
        p.expect("Configuración")
        self.assertEqual(
            json.loads((self.state / "prefs.json").read_text())["language"], "es-419"
        )
        self.quit(p)

        reopened = self.terminal(BINARY)
        reopened.expect("Configuración")
        self.quit(reopened)

    def test_navigation_resize_and_paste(self):
        self.env["SSH_CONNECTION"] = "192.0.2.1 5000 192.0.2.2 22"
        p = self.terminal(BINARY)
        p.expect("What would you like")
        p.next_screen("\x10")
        p.expect("Search for commands")
        p.next_screen("version\r")
        p.expect(VERSION)
        p.next_screen("c")
        project_url = b"https://github.com/LBYPatrick/ashley"
        p.expect_bytes(b"\x1b]52;c;" + base64.b64encode(project_url) + b"\x07")
        p.next_screen("\x1b")
        p.expect("What would you like")
        p.next_screen("\x1b[50;5u")
        p.expect("Describe what you want")
        p.send("\x1b[200~Repair login\nKeep sessions intact\x1b[201~")
        p.expect("Keep sessions intact")
        p.next_screen("\x0e")
        p.expect("Session name")
        p.send("Invoice review\r")
        p.expect("Invoice review")
        p.next_screen("\x13")
        p.expect("Search skills")
        p.send("p")
        p.expect("52;c;")
        p.next_screen("\x1b")
        p.expect("Keep sessions intact")
        p.resize(40, 64)
        p.next_screen("\x1b[53;5u")
        p.expect("Coding agent")
        p.send("R")
        p.expect("Reset all settings?")
        p.send("\x1b")
        p.resize(120, 24)
        p.next_screen("\x1b[50;5u")
        p.expect("Keep sessions intact")
        self.quit(p)

    def test_saved_activity(self):
        self.ash("history", "show", "--json")
        folder = self.state / "sessions"
        log = write(folder / "example.log", "progress 5%\r\x1b[2KTranscript complete\n")
        record = {
            "id": "example",
            "name": "Billing task",
            "cwd": str(self.home),
            "skill": "debug",
            "agent": "codex",
            "tmux_session": "ashley-example",
            "log_file": str(log),
        }
        path = write(folder / "example.json", json.dumps(record))
        with sqlite3.connect(self.database) as db:
            db.execute(
                "INSERT INTO invocations(timestamp,skill,name,session_id,cwd,agent_type) VALUES(?,?,?,?,?,?)",
                (
                    "2024-01-01T00:00:00Z",
                    "debug",
                    "Billing task",
                    "example",
                    str(self.home),
                    "codex",
                ),
            )
        p = self.terminal(BINARY, "history", "browse")
        p.expect("Billing task")
        p.expect("Transcript complete")
        p.send("/Billing\rl")
        p.expect("Session log")
        p.next_screen("\x1b")
        p.expect("Billing")
        p.send("N")
        p.expect("Session name")
        p.send(" revised\r")
        until(lambda: json.loads(path.read_text())["name"] == "Billing task revised")
        self.assertEqual(
            json.loads(self.ash("history", "show", "--json"))[0]["name"],
            "Billing task revised",
        )
        p.send("d")
        p.expect("Delete this session and log?")
        p.send("\r")
        p.expect("Billing task revised")
        self.assertTrue(log.exists())
        p.send("d\t\r")
        until(lambda: not log.exists())
        self.assertEqual(len(json.loads(self.ash("history", "show", "--json"))), 1)
        self.quit(p)

    def test_create_skill(self):
        p = self.terminal(BINARY, "create")
        p.expect("Ashley")
        p.send(
            "pty-skill\tTerminal skill\t\tCreated through the terminal\x0e\x0e\x0e\x13"
        )
        until(lambda: (self.state / "skills/pty-skill.jsonc").exists())
        self.assertIn("Created through the terminal", self.ash("prompt", "pty-skill"))
        self.quit(p)

    def test_sync_without_dependencies(self):
        self.env["PATH"] = ""
        for name in (
            "claude",
            "codex",
            "grok",
            "opencode",
            "kilo",
            "hermes",
            "agy",
            "qwen",
            "qoder",
        ):
            write(self.home / ".local/bin" / name, "fixture", mode=0o755)
        p = self.terminal(BINARY)
        p.expect("What would you like")
        p.next_screen("\x1b[B" * 2 + "\r")
        p.expect("Skills synced")
        self.check_skills(AGENT_DIRS)
        self.assertEqual(p.data.count(b"\x1b[?1049h"), 1)
        self.assertNotIn(b"\x1b[?1049l", p.data)
        self.quit(p)

    def test_interactive_agent_and_community_selection(self):
        self.community_tools()
        p = self.terminal(BINARY, "install", "--skills-only")
        p.expect("Choice [")
        p.send("2\n")
        p.expect("(recommended) [Y/n]")
        p.send("yes\n")
        p.finish()
        self.check_skills([".codex"])
        self.assertFalse((self.home / ".claude/skills").exists())
        self.assertEqual(
            len((self.home / "community-calls").read_text().splitlines()), 3
        )

    def test_interactive_install_all_agents(self):
        p = self.terminal(BINARY, "install", "--skills-only")
        choice = len(AGENT_DIRS) + 1
        p.expect(f"{choice}  All agents")
        p.send(f"{choice}\n")
        p.expect("(recommended) [Y/n]")
        p.send("no\n")
        p.finish()
        self.check_skills(AGENT_DIRS)

    def test_shell_consent_and_idempotence(self):
        del self.env["ASHLEY_DEFER_SHELL_SETUP"]
        self.env["SHELL"] = "/bin/zsh"
        file = write(self.home / ".bashrc", "# Keep this\n")

        def enter():
            return self.terminal(
                "/bin/bash",
                "--noprofile",
                "--norc",
                "-i",
                "-c",
                '"$@"; exit "$?"',
                "fixture",
                BINARY,
                "__setup-shell",
                self.home / "custom bin",
            )

        for answer in ("no", "yes"):
            p = enter()
            p.expect("Append missing Ashley shell settings? [y/N]")
            p.send(answer + "\n")
            p.finish()
            self.assertEqual("custom" in file.read_text(), answer == "yes")
        self.assertTrue(file.read_text().startswith("# Keep this\n"))
        saved = file.read_bytes()
        p = enter()
        p.finish()
        self.assertEqual(file.read_bytes(), saved)
        self.assertFalse((self.home / ".zshrc").exists())

    def test_community_dependency_waits_for_consent(self):
        self.community_tools()
        template = self.tools / "template"
        (self.tools / "skills").rename(template)
        self.env["SKILLS_TEMPLATE"] = str(template)
        write(
            self.tools / "npm",
            """#!/bin/sh
set -eu
if [ "$1" = prefix ]; then echo "$HOME/.ashley/tools"; exit; fi
mkdir -p "$HOME/.ashley/tools/bin"
cp "$SKILLS_TEMPLATE" "$HOME/.ashley/tools/bin/skills"
""",
            mode=0o755,
        )
        for answer in ("no", "yes"):
            p = self.terminal(BINARY, "install", "--skills-only", "--codex")
            p.expect("(recommended) [Y/n]")
            self.assertFalse((self.state / "tools/bin/skills").exists())
            p.send(answer + "\n")
            p.finish()
            self.assertEqual(
                (self.state / "tools/bin/skills").exists(), answer == "yes"
            )
            self.assertEqual((self.home / "community-calls").exists(), answer == "yes")

    def test_library_returns_after_external_command(self):
        self.community_tools()
        write(
            self.tools / "skills",
            "#!/bin/sh\necho 'Installed skills fixture'\n",
            mode=0o755,
        )
        p = self.terminal(BINARY)
        p.expect("What would you like")
        p.send("\x1b[52;5u")
        p.expect("Find skills")
        p.send("\x1b[B" * 5 + "\r")
        p.expect("Installed skills fixture")
        p.expect("Press Enter to return to Ashley")
        self.assertIsNone(p.process.poll())
        p.next_screen("\n")
        p.expect("Skill library")
        p.next_screen("\x1b")
        p.expect("What would you like")
        self.quit(p)

    def test_update_without_community_setup(self):
        self.zellij()
        self.ash("install", "--skills-only", "--codex")
        self.community_tools()
        self.env.update(
            NO_COLOR="1",
            ASHLEY_INSTALL_SKILLS="1",
            ASHLEY_AUTOMATED="1",
            ASHLEY_AUTOMATED_CONFIG=str(self.home / "missing-profile.json"),
        )
        p = self.terminal(BINARY, "update", "--version", VERSION, "--skip-tools")
        p.finish()
        self.assertIn(b"Ashley is already up to date", p.data)
        self.assertIn(b"Zellij ready", p.data)
        self.assertFalse((self.home / "community-calls").exists())
        self.assertTrue((self.home / ".config/zellij/config.kdl").is_file())
        self.check_skills([".codex"])
