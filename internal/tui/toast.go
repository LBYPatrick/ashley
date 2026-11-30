package tui

import (
	"strings"
	"time"

	"github.com/LBYPatrick/ashley/internal/config"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/x/ansi"
)

type toast struct {
	title, detail string
	failed        bool
}

type toastExpired uint64

func (m *Model) notify(title, failure string, err error) {
	m.toastID++
	m.toast = toast{title: m.tr(title)}
	duration := 4 * time.Second
	if err != nil {
		m.toast = toast{title: m.tr(failure), detail: err.Error(), failed: true}
		duration = 7 * time.Second
	}
	id := m.toastID
	m.pendingCommands = append(m.pendingCommands, tea.Tick(duration, func(time.Time) tea.Msg {
		return toastExpired(id)
	}))
}

type toastLayout struct {
	rect
	lines []string
	boxed bool
}

func (m *Model) toastLayout() toastLayout {
	if m.toast.title == "" {
		return toastLayout{}
	}
	width := max(20, m.width)
	bottom := m.footerTop()
	compact := bottom < 12 || m.screen == "settings"
	padding, border := 4, 2
	if compact {
		padding, border = 2, 0
	}
	icon := "✓ "
	if m.toast.failed {
		icon = "! "
	}
	title := icon + m.toast.title
	detail := strings.Join(strings.Fields(ansi.Strip(m.toast.detail)), " ")
	boxWidth := min(48, width-4, max(ansi.StringWidth(title), ansi.StringWidth(detail))+padding)
	lineWidth := boxWidth - padding
	lines := []string{ansi.Truncate(title, lineWidth, "…")}
	if !compact {
		wrapped := strings.Split(ansi.Wrap(title, lineWidth, ""), "\n")
		if len(wrapped) == 2 && ansi.StringWidth(wrapped[0]) <= lineWidth && ansi.StringWidth(wrapped[1]) <= lineWidth {
			lines = wrapped
		}
	}
	if detail != "" {
		lines = append(lines, ansi.Truncate(detail, lineWidth, "…"))
	}
	height := len(lines) + border
	x, y := (width-boxWidth)/2, bottom-height
	switch m.interfacePrefs.EffectiveToastPosition() {
	case config.ToastTopLeft, config.ToastBottomLeft:
		x = 2
	case config.ToastTopRight, config.ToastBottomRight:
		x = width - boxWidth - 2
	}
	switch m.interfacePrefs.EffectiveToastPosition() {
	case config.ToastTopLeft, config.ToastTopCenter, config.ToastTopRight:
		y = 2
	}
	return toastLayout{rect{x, y, boxWidth, height}, lines, !compact}
}

func (m *Model) toastView(f *frame, a appearance) {
	layout := m.toastLayout()
	if len(layout.lines) == 0 {
		return
	}
	body, _ := confirmationStyles(a)
	f.fill(layout.rect, body)
	x, y := layout.x+1, layout.y
	if layout.boxed {
		f.box(layout.rect, body)
		x++
		y++
	}
	for i, line := range layout.lines {
		f.put(x, y+i, body.Bold(i == 0).Render(line))
	}
}
