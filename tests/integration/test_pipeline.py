"""Check the agent commands, hooks, and history of foreground pipelines."""

import json
from pathlib import Path
import sqlite3
import sys

from support import AGENT_DIRS, BINARY, ROOT, Sandbox, write


AGENT_RULES = (ROOT / "components/guidelines-agents.md").read_text().strip()
AGENTS = ("claude", "codex", "grok", "opencode", "kilo", "hermes", "antigravity", "qwen", "qoder")
BINARIES = {"antigravity": "agy"}
AUTO = {
    "claude": ["--permission-mode", "auto"],
    "codex": ["--sandbox", "workspace-write", "--ask-for-approval", "never"],
    "grok": ["--permission-mode", "auto"],
    "opencode": ["--auto"],
    "kilo": ["--auto"],
    "hermes": [],
    "antigravity": ["--mode", "auto"],
    "qwen": ["--approval-mode", "auto"],
    "qoder": ["--permission-mode", "auto"],
}
SKIP = {
    "claude": ["--dangerously-skip-permissions"],
    "codex": ["--dangerously-bypass-approvals-and-sandbox", "--sandbox", "danger-full-access"],
    "grok": ["--always-approve"],
    "opencode": ["--auto"],
    "kilo": ["--auto"],
    "hermes": ["--yolo"],
    "antigravity": ["--dangerously-skip-permissions"],
    "qwen": ["--yolo"],
    "qoder": ["--dangerously-skip-permissions"],
}


class PipelineTests(Sandbox):
    def setUp(self):
        super().setUp()
        self.log = self.home / "agent-calls.jsonl"
        for agent in AGENTS:
            write(
                self.tools / BINARIES.get(agent, agent),
                f"#!{sys.executable}\n" + """import json, os, subprocess, sys
from pathlib import Path
with open('agent-calls.jsonl', 'a') as log:
    print(json.dumps([Path(sys.argv[0]).name, sys.argv[1:]]), file=log)
if sys.argv[1:2] == ['--settings']:
    settings = json.loads(sys.argv[2])
    if 'statusLine' in settings:
        status = settings['statusLine']
        assert status['stack_with_default']
        command = status['command']
        events = [{'conversation_id': sid} for sid in ('', 'first-agy', 'later-agy')]
    else:
        hook = settings['hooks']['SessionStart'][0]
        assert hook['matcher'] == 'startup'
        command = hook['hooks'][0]['command']
        events = [{'source': 'startup', 'session_id': 'first-qoder'}]
    for event in events:
        event['cwd'] = os.getcwd()
        subprocess.run(['/bin/sh', '-c', command], input=json.dumps(event), text=True, check=True)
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
                    self.assertNotIn(AGENT_RULES, "\n".join(args))
                    row = self.history()[-1]
                    self.assertEqual((selected, row["agent_type"]), (BINARIES.get(agent, agent), agent))
                    self.assertEqual((row["question"], row["permission"]), (question, mode))
                    # Codex puts its conversation tracking options before user arguments.
                    if agent == "codex":
                        self.assertEqual(args[:2], ["--no-daemon", "-c"])
                        self.assertIn("hooks.SessionStart=", args[2])
                        self.assertEqual(args[3], "-c")
                        self.assertIn("hooks.Stop=", args[4])
                        args = args[5:]
                    if agent in ("antigravity", "qoder"):
                        self.assertEqual(args[0], "--settings")
                        self.assertEqual(row["agent_session_id"], "first-" + selected)
                        args = args[2:]
                    expected = ["chat"] if agent == "hermes" else []
                    expected.extend(flags)
                    if agent == "hermes":
                        self.assertTrue(row["agent_session_id"].startswith("ashley-"))
                        expected.extend(["--continue", row["agent_session_id"], "--create-if-missing"])
                    if agent in ("claude", "grok", "qwen"):
                        self.assertTrue(row["agent_session_id"])
                        expected.extend(["--session-id", row["agent_session_id"]])
                    if mode == "afk" and agent in ("claude", "qoder"):
                        system = args[args.index("--append-system-prompt") + 1]
                        self.assertIn("AFK Mode", system)
                        expected.extend(["--append-system-prompt", system])
                    if agent in ("opencode", "kilo"):
                        expected.append("--prompt")
                    elif agent == "hermes":
                        expected.append("--query")
                    elif agent in ("antigravity", "qwen", "qoder"):
                        expected.append("--prompt-interactive")
                    prompt = args[-1]
                    if mode == "afk" and agent not in ("claude", "qoder"):
                        self.assertIn("AFK Mode", prompt)
                        self.assertTrue(prompt.endswith("\n\n" + question))
                    else:
                        self.assertEqual(prompt, question)
                    self.assertEqual(args, expected + [prompt])

    def test_installed_skill_and_inline_skill_prompts(self):
        question = "Inspect this change"
        self.assertEqual(len(AGENTS), len(AGENT_DIRS))
        for agent, directory in zip(AGENTS, AGENT_DIRS):
            with self.subTest(agent=agent):
                self.ash("pipe", "debug", "--" + agent, question)
                _, inline = self.calls()[-1]
                self.assertIn(question, inline[-1])
                self.assertIn("Debug", "\n".join(inline))
                self.assertEqual("\n".join(inline).count(AGENT_RULES), 1)
                write(self.home / directory / "skills/a-debug/SKILL.md", "# Debug\n")
                self.ash("pipe", "debug", "--" + agent, question)
                _, installed = self.calls()[-1]
                self.assertEqual("\n".join(installed).count(AGENT_RULES), 1)
                if agent == "hermes":
                    self.assertEqual(installed[-4:-1], ["--skills", "a-debug", "--query"])
                    self.assertTrue(installed[-1].startswith(question))
                    self.assertNotIn("--skills", inline)
                    continue
                trigger = {"codex": "$", "opencode": "Use the skill ", "kilo": "Use the skill "}.get(agent, "/")
                self.assertTrue(installed[-1].startswith(f"{trigger}a-debug {question}"))

    def test_preserve_custom_status_line_and_literal_prompt(self):
        write(self.home / ".gemini/antigravity-cli/settings.json", '{"statusLine":{"command":"custom"}}')
        self.ash("agent", "antigravity")
        self.ash("pipe", "raw", "--", "--literal")
        self.assertEqual(self.calls(), [["agy", ["--prompt-interactive=--literal"]]])
        self.assertEqual(self.history()[0]["agent_session_id"], "")

    def test_native_upgrade_commands(self):
        (self.tools / "qoder").rename(self.tools / "qodercli")
        self.ash("upgrade", "hermes", "antigravity", "qwen", "qoder")
        self.assertEqual(self.calls(), [
            [program, args]
            for program in ("hermes", "agy", "qwen", "qodercli")
            for args in (["--version"], ["update", "--yes"] if program == "hermes" else ["update"])
        ])

    def test_resume_uses_recorded_conversation_without_resending_prompt(self):
        write(self.tools / "zellij", """#!/bin/bash
set -eu
case "$1" in
    --version) echo "zellij 0.45.0" ;;
    --config) echo "$5" > current-session ;;
    list-sessions) cat current-session ;;
    attach) cp "$HOME"/.ashley/sessions/.ashley-job-*.json resumed.json ;;
esac
""", mode=0o755)
        for agent in ("hermes", "antigravity", "qwen", "qoder"):
            with self.subTest(agent=agent):
                self.ash("pipe", "--" + agent, "--auto", "raw", "first question")
                row = self.history()[-1]
                self.ash("history", "resume", str(row["id"]))
                job = json.loads((self.home / "resumed.json").read_text())
                expected = ["chat"] if agent == "hermes" else []
                expected.extend(AUTO[agent])
                expected.extend(["--conversation" if agent == "antigravity" else "--resume",
                                 row["agent_session_id"]])
                self.assertEqual(job["Args"][1:], expected)
                for path in (self.state / "sessions").glob(".ashley-job-*.json"):
                    path.unlink()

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
