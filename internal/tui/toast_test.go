package tui

import (
	"errors"
	"path/filepath"
	"strings"
	"testing"

	"github.com/LBYPatrick/ashley/internal/config"
	"github.com/LBYPatrick/ashley/internal/sessions"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/x/ansi"
)

func TestToastAnchorsAndLeavesShortcutBarVisible(t *testing.T) {
	m := newModel(t)
	m.open("activity")
	m.notify("Session stopped", "", nil)
	if got := m.interfacePrefs.EffectiveToastPosition(); got != config.ToastBottomCenter {
		t.Fatal("unexpected default", got)
	}
	for _, size := range [][2]int{{20, 8}, {60, 18}, {100, 32}} {
		m.Update(tea.WindowSizeMsg{Width: size[0], Height: size[1]})
		for _, mode := range []config.ShortcutBarMode{config.ShortcutBarStandard, config.ShortcutBarFull, config.ShortcutBarOff} {
			m.interfacePrefs.ShortcutBar = mode
			for i, option := range toastPositions {
				m.interfacePrefs.ToastPosition = option.position
				layout := m.toastLayout()
				x := []int{2, (m.width - layout.w) / 2, m.width - layout.w - 2}[i%3]
				y := 2
				if i >= 3 {
					y = m.footerTop() - layout.h
				}
				if layout.x != x || layout.y != y || layout.x+layout.w > m.width-2 || layout.y+layout.h > m.footerTop() {
					t.Fatalf("%v %s %s: %v", size, mode, option.position, layout)
				}
				view := m.View()
				assertFrame(t, view, m.width, m.height)
				if !strings.Contains(ansi.Strip(view), layout.lines[0]) {
					t.Fatalf("toast missing at %v %s %s", size, mode, option.position)
				}
			}
		}
	}
}

func TestToastExpiryAndSettingsPreview(t *testing.T) {
	m := newModel(t)
	m.open("settings")
	m.Update(tea.WindowSizeMsg{Width: 100, Height: 40})
	clickSetting(t, m, string(config.ToastTopRight))
	first := m.toastID
	if m.toast.title != "Toast position saved" || m.toastLayout().y != 2 {
		t.Fatal("Settings did not preview the new position", m.toast)
	}
	clickSetting(t, m, string(config.ToastBottomLeft))
	if m.toastLayout().x != 2 || m.prefs().LoadInterface().EffectiveToastPosition() != config.ToastBottomLeft {
		t.Fatal("Settings did not save the new position")
	}
	m.Update(toastExpired(first))
	if m.toast.title == "" {
		t.Fatal("an earlier timer removed the current toast")
	}
	toastBounds := m.toastLayout()
	m.Update(tea.MouseMsg{X: toastBounds.x, Y: toastBounds.y, Button: tea.MouseButtonLeft, Action: tea.MouseActionPress})
	if m.toast.title != "" {
		t.Fatal("click did not dismiss the toast")
	}
	_, cmd := m.Update(completed{success: "Skill installer finished", failure: "Skill installation failed"})
	if cmd == nil || m.toast.title != "Skill installer finished" {
		t.Fatal("installer completion did not schedule a toast", m.toast)
	}
	m.Update(toastExpired(m.toastID))
	if m.toast.title != "" {
		t.Fatal("the current toast did not expire")
	}
}

func TestStopSessionShowsToastOnCompletion(t *testing.T) {
	for _, fail := range []bool{false, true} {
		m := newModel(t)
		manager := m.manager()
		manager.Run = func(args []string, _ string) (string, error) {
			if fail && args[0] == "kill-session" {
				return "", errors.New("stop failed")
			}
			return "session\n", nil
		}
		m.options.Sessions = &manager
		if err := manager.Save(sessions.Session{ID: "session", TmuxSession: "session", LogFile: filepath.Join(t.TempDir(), "session.log")}); err != nil {
			t.Fatal(err)
		}
		m.Update(tabShortcut(3))
		key(m, "K")
		if m.confirm == nil || m.toast.title != "" {
			t.Fatal("stop should ask for confirmation before showing a toast")
		}
		key(m, "tab")
		key(m, "enter")
		if fail {
			if m.toast.title != "Could not stop session" || !m.toast.failed || !strings.Contains(m.toast.detail, "stop failed") {
				t.Fatal("failed stop did not show the error", m.toast)
			}
		} else if m.toast.title != "Session stopped" || m.toast.failed {
			t.Fatal("stop did not show completion", m.toast)
		}
	}
}
