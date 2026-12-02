"""Check the agent commands, hooks, and history of foreground pipelines."""

import json
from pathlib import Path
import sqlite3
import sys

from support import AGENT_DIRS, BINARY, Sandbox, write


AGENTS = ("claude", "codex", "grok", "opencode", "kilo")
AUTO = {
    "claude": ["--permission-mode", "auto"],
    "codex": ["--sandbox", "workspace-write", "--ask-for-approval", "never"],
    "grok": ["--permission-mode", "auto"],
    "opencode": ["--auto"],
    "kilo": ["--auto"],
}
SKIP = {
    "claude": ["--dangerously-skip-permissions"],
    "codex": ["--dangerously-bypass-approvals-and-sandbox", "--sandbox", "danger-full-access"],
    "grok": ["--always-approve"],
    "opencode": ["--auto"],
    "kilo": ["--auto"],
}


class PipelineTests(Sandbox):
    def setUp(self):
        super().setUp()
        self.log = self.home / "agent-calls.jsonl"
        for agent in AGENTS:
            write(
                self.tools / agent,
                f"#!{sys.executable}\n" + """import json, os, sys
from pathlib import Path
with open('agent-calls.jsonl', 'a') as log:
    print(json.dumps([Path(sys.argv[0]).name, sys.argv[1:]]), file=log)
sys.exit(int(os.environ.get('MOCK_AGENT_EXIT', '0')))
""",
                mode=0o755,
            )

    def calls(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()]

    def history(self):
        with sqlite3.connect(self.database) as db:
            db.row_factory = sqlite3.Row
            return list(db.execute("SELECT * FROM invocations ORDER BY id"))

    def test_permission_modes_and_agent_arguments(self):
        question = 'Summarize "two words" and 日本語'
        write(self.state / "config.yaml", "defaults:\n  permission_mode: auto\n")
        for agent in AGENTS:
            cases = [
                ("--normal", "default", []),
                ("--auto", "auto", AUTO[agent]),
                ("-dsp", "dsp", SKIP[agent]),
                ("-afk", "afk", SKIP[agent]),
            ]
            for option, mode, flags in cases:
                with self.subTest(agent=agent, mode=mode):
                    self.ash("pipe", "raw", "--" + agent, option, question)
                    selected, args = self.calls()[-1]
                    row = self.history()[-1]
                    self.assertEqual((selected, row["agent_type"]), (agent, agent))
                    self.assertEqual((row["question"], row["permission"]), (question, mode))
                    # Codex puts its conversation tracking options before user arguments.
                    if agent == "codex":
                        self.assertEqual(args[:2], ["--no-daemon", "-c"])
                        self.assertIn("hooks.SessionStart=", args[2])
                        self.assertEqual(args[3], "-c")
                        self.assertIn("hooks.Stop=", args[4])
                        args = args[5:]
                    expected = flags.copy()
                    if agent in ("claude", "grok"):
                        self.assertTrue(row["agent_session_id"])
                        expected.extend(["--session-id", row["agent_session_id"]])
                    if mode == "afk" and agent == "claude":
                        self.assertIn("AFK Mode", args[-2])
                        expected.extend(["--append-system-prompt", args[-2]])
                    if agent in ("opencode", "kilo"):
                        expected.append("--prompt")
                    prompt = args[-1]
                    if mode == "afk" and agent != "claude":
                        self.assertIn("AFK Mode", prompt)
                        self.assertTrue(prompt.endswith("\n\n" + question))
                    else:
                        self.assertEqual(prompt, question)
                    self.assertEqual(args, expected + [prompt])

    def test_installed_skill_and_inline_skill_prompts(self):
        question = "Inspect this change"
        for agent, directory in zip(AGENTS, AGENT_DIRS):
            with self.subTest(agent=agent):
                self.ash("pipe", "debug", "--" + agent, question)
                _, inline = self.calls()[-1]
                self.assertIn(question, inline[-1])
                self.assertIn("Debug", "\n".join(inline))
                write(self.home / directory / "skills/a-debug/SKILL.md", "# Debug\n")
                self.ash("pipe", "debug", "--" + agent, question)
                _, installed = self.calls()[-1]
                trigger = {"codex": "$", "opencode": "Use the skill ", "kilo": "Use the skill "}.get(agent, "/")
                self.assertTrue(installed[-1].startswith(f"{trigger}a-debug {question}"))

    def test_pipeline_hooks_history_and_failure(self):
        write(self.state / "prefs.json", '{"agent":"codex"}')
        config = self.state / "config.yaml"
        write(config, """defaults:
  permission_mode: auto
pipelines:
  demo: [raw, raw]
hooks:
  global:
    before_run: 'echo "before|$ASHLEY_SKILL|$ASHLEY_QUESTION|$ASHLEY_PERMISSION" >> hooks'
    after_run: 'echo "after|$ASHLEY_EXIT_CODE" >> hooks'
    on_error: 'echo "error|$ASHLEY_EXIT_CODE" >> hooks'
""")
        self.assertIn("Pipeline complete.", self.ash("pipe", "demo", "hello"))
        calls = self.calls()
        self.assertEqual(len(calls), 2)
        self.assertTrue(all("workspace-write" in args for _, args in calls))
        self.assertIn("hello", calls[0][1])
        self.assertNotIn("hello", calls[1][1])
        rows = self.history()
        self.assertEqual([(r["question"], r["outcome"], r["exit_code"]) for r in rows],
                         [("hello", "success", 0), ("", "success", 0)])
        self.env["MOCK_AGENT_EXIT"] = "9"
        failed = self.cmd(BINARY, "pipe", "raw+raw", "--normal", "again", ok=False)
        self.assertEqual(failed.returncode, 9, failed.stderr)
        self.assertNotIn("Pipeline complete.", failed.stdout)
        self.assertEqual(len(self.calls()), 3)
        self.assertNotIn("workspace-write", self.calls()[-1][1])
        rows = self.history()
        self.assertEqual(len(rows), 3)
        last = rows[-1]
        self.assertEqual((last["outcome"], last["exit_code"], last["permission"]),
                         ("failure", 9, "default"))
        self.assertGreaterEqual(last["duration_s"], 0)
        self.assertEqual(Path(last["cwd"]), self.home)
        self.assertEqual((self.home / "hooks").read_text().splitlines(), [
            "before|raw|hello|auto", "after|0", "before|raw||auto", "after|0",
            "before|raw|again|default", "after|9", "error|9",
        ])
        write(config, "hooks:\n  global:\n    before_run: 'exit 3'\n")
        blocked = self.cmd(BINARY, "pipe", "raw", ok=False)
        self.assertNotEqual(blocked.returncode, 0)
        self.assertIn("before_run", blocked.stderr)
        self.assertEqual(len(self.calls()), 3)
        self.assertEqual(len(self.history()), 3)

    def test_run_option_validation_and_literal_arguments(self):
        for args in ([], ["raw", "--unknown"], ["raw", "--codex", "--claude"],
                     ["raw", "--normal", "--auto"], ["raw", "-n"], ["raw", "--name", "--codex"]):
            with self.subTest(args=args):
                self.assertNotEqual(self.cmd(BINARY, "run", *args, ok=False).returncode, 0)
        self.assertFalse(self.log.exists())
        self.assertFalse(self.database.exists())
        for args in (["-n", "Release plan", "raw"], ["raw", "--name", "Release plan"],
                     ["--name=Release plan", "raw"]):
            with self.subTest(args=args):
                self.ash("pipe", *args, "--", "-n", "literal")
                row = self.history()[-1]
                self.assertEqual((row["name"], row["question"]), ("Release plan", "-n literal"))
                self.assertEqual(self.calls()[-1][1][-1], "-n literal")
