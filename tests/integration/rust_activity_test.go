//go:build integration && (darwin || linux)

package integration

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/LBYPatrick/ashley/internal/history"
	"github.com/LBYPatrick/ashley/internal/sessions"
	"github.com/charmbracelet/x/ansi"
)

// Exercise persisted records through the terminal. The Go stores create and
// inspect the records, so a Rust-only serialization change cannot mask a failure.
func TestSavedSessionActivityJourney(t *testing.T) {
	s := newSandbox(t)
	manager := sessions.Manager{Dir: filepath.Join(s.home, ".ashley", "sessions")}
	log := filepath.Join(manager.Dir, "example.log")
	rec := sessions.Session{ID: "example", Skill: "debug", Agent: "codex", CWD: s.home, Name: "Billing task", TmuxSession: "ashley-example", LogFile: log}
	if err := manager.Save(rec); err != nil {
		t.Fatal(err)
	}
	write(t, log, "progress 5%\r\x1b[2KTranscript complete\n", 0600)
	db, err := history.Open(historyPath(s))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	id, err := db.Record(history.Invocation{Name: rec.Name, SessionID: rec.ID, Skill: rec.Skill, CWD: s.home, AgentType: rec.Agent})
	if err != nil {
		t.Fatal(err)
	}

	p := startTerminal(t, s, binary, "history", "browse")
	p.waitFor("Billing task")
	p.waitFor("Transcript complete")
	p.send("/Billing\r")
	p.send("l")
	p.waitFor("Session log")
	offset := len(p.text())
	p.send("\x1b")
	p.until(func() bool { return strings.Contains(ansi.Strip(p.text()[offset:]), "Billing") })
	p.send("N")
	p.waitFor("Session name")
	p.send(" revised\r")
	p.until(func() bool { r, e := manager.Load(rec.ID); return e == nil && r.Name == "Billing task revised" })
	row, err := db.Get(id)
	if err != nil || row.Name != "Billing task revised" {
		t.Fatal(row, err)
	}
	p.send("d")
	p.waitFor("Delete this session and log?")
	p.send("\r")
	p.until(func() bool { return strings.Contains(p.text(), "Billing task revised") })
	if !exists(log) {
		t.Fatal("Cancel removed the log")
	}
	p.send("d\t\r")
	p.until(func() bool { return !exists(log) })
	if _, err = db.Get(id); err != nil {
		t.Fatal("Deleting session metadata removed its history", err)
	}
	p.quit()
}
