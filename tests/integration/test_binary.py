import json
import shutil
import sqlite3

from support import AGENT_DIRS, BINARY, ROOT, VERSION, Sandbox, write


class BinaryTests(Sandbox):
    def test_command_contract(self):
        # Each command was captured in a fresh, empty directory from release 1.8.0.
        self.env.update(PATH="", LANG="C", NO_COLOR="1")
        cases = json.loads((ROOT / "tests/fixtures/parity/commands.json").read_text())
        original = self.home
        for n, case in enumerate(cases):
            with self.subTest(args=case["args"]):
                self.home = original / str(n)
                self.home.mkdir()
                self.env.update(
                    HOME=str(self.home),
                    XDG_DATA_HOME=str(self.home / "data"),
                    XDG_CONFIG_HOME=str(self.home / ".config"),
                )

                def expand(text):
                    return (
                        text.replace("@VERSION@", VERSION)
                        .replace("@DATABASE@", str(self.database))
                        .replace("@PROJECT@", self.home.name)
                        .replace("@HOME@", str(self.home))
                    )

                result = self.cmd(BINARY, *map(expand, case["args"]), ok=False)
                self.assertEqual(result.returncode, case["code"])
                self.assertEqual(result.stderr, expand(case["err"]))
                self.assertEqual(result.stdout, expand(case["out"]))

    def test_standalone_install_and_remove(self):
        standalone = self.home / "ash"
        shutil.copy2(BINARY, standalone)
        self.env["PATH"] = ""
        self.assertEqual(self.cmd(standalone, "__runtime").stdout, "rust\n")
        self.cmd(standalone, "generate", "--output", self.home)
        rules = (ROOT / "components/guidelines-agents.md").read_text().strip()
        for strategy in ("single", "parallel", "review", "arena"):
            self.assertEqual(rules.count(f"- **`{strategy}`**"), 1)
        for source in (ROOT / "skills").glob("*.jsonc"):
            with self.subTest(skill=source.stem):
                skill = self.home / "generated" / f"a-{source.stem}" / "SKILL.md"
                self.assertEqual(skill.read_text().count(rules), 1)
        self.cmd(standalone, "install", "--all", "--skills-only")
        self.check_skills(AGENT_DIRS)
        self.assertIn("Removed", self.cmd(standalone, "uninstall").stdout)
        for item in AGENT_DIRS:
            self.assertFalse((self.home / item / "skills/a-feat").is_symlink())

    def test_legacy_history_filters_and_callbacks(self):
        self.legacy_database()
        self.assertEqual(
            json.loads(self.ash("history", "show", "--json"))[0]["question"],
            "Old session retained",
        )
        write(self.state / "prefs.json", '{"agent":"codex","custom":"keep"}')
        self.assertIn("codex", self.ash("agent"))
        self.ash("agent", "grok")
        self.assertEqual(
            json.loads((self.state / "prefs.json").read_text())["custom"], "keep"
        )
        for n, agent in enumerate(("codex", "opencode", "kilo"), 1):
            directory = (
                "/work/Client_100%/Billing API"
                if n == 1
                else "/work/ClientX100Z/Billing API"
            )
            with sqlite3.connect(self.database) as db:
                row = db.execute(
                    "INSERT INTO invocations (timestamp,skill,cwd,name,agent_type) VALUES(?,?,?,?,?)",
                    (
                        "2025-01-31T05:00:00Z",
                        "coding",
                        directory,
                        "Invoice review",
                        agent,
                    ),
                ).lastrowid
            payload = json.dumps({"session_id": "native-" + agent, "cwd": directory})
            if n == 1:
                self.env.update(
                    ASHLEY_HISTORY_PATH=str(self.database),
                    ASHLEY_INVOCATION_ID=str(row),
                )
                self.cmd(BINARY, "__record-agent-session-env", input=payload)
            else:
                self.cmd(
                    BINARY,
                    "__record-agent-session",
                    self.database,
                    str(row),
                    agent,
                    input=payload,
                )
            with sqlite3.connect(self.database) as db:
                self.assertEqual(
                    db.execute(
                        "SELECT agent_session_id FROM invocations WHERE id=?", (row,)
                    ).fetchone()[0],
                    "native-" + agent,
                )
            metadata = {
                "id": agent,
                "name": "Invoice review",
                "cwd": directory,
                "skill": "coding",
                "agent": agent,
                "tmux_session": "ashley-" + agent,
                "log_file": str(self.home / (agent + ".log")),
            }
            write(self.state / f"sessions/{agent}.json", json.dumps(metadata))
        for command in (["history", "show"], ["sessions"]):
            rows = json.loads(self.ash(*command, "--json", "--cwd", "CLIENT_100%"))
            self.assertEqual(
                [r["cwd"] for r in rows], ["/work/Client_100%/Billing API"]
            )
            self.assertEqual(
                len(
                    json.loads(
                        self.ash(
                            *command,
                            "--json",
                            "--cwd",
                            "Billing API",
                            "--search",
                            "invoice",
                        )
                    )
                ),
                3,
            )
        self.assertEqual(
            json.loads(self.ash("history", "stats", "--json", "--cwd", "CLIENT_100%"))[
                "total"
            ],
            1,
        )
        self.ash("history", "clear", "--yes")
        self.assertEqual(json.loads(self.ash("history", "show", "--json")), [])

    def test_community_lifecycle(self):
        self.community_tools()
        independent = write(
            self.home / ".claude/skills/modern-web-guidance/SKILL.md", "Keep me"
        )
        self.ash("__community-bundles", "modern-web", "find-skills")
        self.assertTrue((self.home / ".claude/skills/skills").is_symlink())
        for bundle in ("modern-web", "find-skills"):
            self.assertTrue((self.state / f"community/{bundle}/bundle.json").is_file())
        self.assertIn(
            "Removing Modern Web Guidance",
            self.ash("__community-bundles", "find-skills"),
        )
        self.ash("__community-bundles")
        self.assertFalse((self.home / ".claude/skills/skills").is_symlink())
        self.assertEqual(independent.read_text(), "Keep me")
        self.assertEqual(
            len((self.home / "community-calls").read_text().splitlines()), 2
        )
