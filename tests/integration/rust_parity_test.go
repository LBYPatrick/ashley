//go:build integration && (darwin || linux)

package integration

import (
	"bytes"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// Compare exit status and both output streams. The same isolated home makes
// path-dependent messages directly comparable.
func TestRustCommandParity(t *testing.T) {
	reference := filepath.Join(t.TempDir(), "ash-go")
	build := exec.Command("go", "build", "-trimpath", "-o", reference, "./cmd/ash")
	build.Dir = root
	if out, err := build.CombinedOutput(); err != nil {
		t.Fatalf("build Go reference: %v\n%s", err, out)
	}
	cases := [][]string{
		{"--help"}, {"--version"}, {"help"}, {"version", "extra"}, {"unknown-command"},
		{"--bad-option"}, {"---incorrect"}, {"list"}, {"detect"}, {"prompt", "feat", "sample question"},
		{"prompt", "--help"}, {"generate", "--help"}, {"list", "extra"}, {"prompt"},
		{"run"}, {"run", "--bad-option"}, {"pipe"}, {"sessions", "--list"},
		{"history", "show"}, {"history", "stats"}, {"history", "show", "--json"},
		{"agent"}, {"agent", "not-an-agent"}, {"agent", "codex"}, {"config", "extra"},
		{"upgrade", "--all", "--check"}, {"install", "--check"}, {"update", "--version", version, "--check"},
		{"update", "--help"}, {"update", "--check=maybe"}, {"update", "--branch"},
		{"history", "show", "--help"}, {"sessions", "--help"}, {"sessions", "--json=false"},
		{"__validate-automation"}, {"__setup-shell", "--check"},
	}
	for _, args := range cases {
		t.Run(strings.Join(args, " "), func(t *testing.T) {
			s := newSandbox(t)
			s.env["PATH"] = ""
			type result struct {
				stdout, stderr string
				code           int
			}
			run := func(exe string) result {
				cmd := s.command(t.Context(), exe, args...)
				var out, diagnostic bytes.Buffer
				cmd.Stdout, cmd.Stderr = &out, &diagnostic
				if err := cmd.Run(); err != nil && cmd.ProcessState == nil {
					t.Fatal(err)
				}
				return result{out.String(), diagnostic.String(), cmd.ProcessState.ExitCode()}
			}
			want, got := run(reference), run(binary)
			if got != want {
				t.Errorf("Go: %+v\nRust: %+v", want, got)
			}
		})
	}
}
