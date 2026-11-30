// Package tui implements Ashley's interactive terminal screens.
package tui

import (
	"context"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"sort"
	"strings"
	"time"

	"github.com/LBYPatrick/ashley/internal/config"
	"github.com/LBYPatrick/ashley/internal/history"
	"github.com/LBYPatrick/ashley/internal/sessions"
	"github.com/LBYPatrick/ashley/internal/skills"
	"github.com/charmbracelet/bubbles/textarea"
	"github.com/charmbracelet/bubbles/textinput"
	"github.com/charmbracelet/bubbles/viewport"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
	"github.com/charmbracelet/x/ansi"
	"github.com/muesli/termenv"
)

// Options supplies application data and an optional custom repository.
type Options struct {
	Catalog            skills.Catalog
	Sessions           *sessions.Manager
	Home, Root, Screen string
	Execute            func([]string) tea.Cmd
	Background         func(context.Context, []string) (string, error)
}
type completed struct {
	err              error
	success, failure string
}
type tick time.Time

var hub = []string{"compose", "activity", "sync", "create", "stats", "settings", "skills.sh", "about"}
var modes = []string{"default", "dsp", "auto", "afk"}

// Model holds terminal UI state; IO operations are isolated in refresh/actions.
type Model struct {
	interfacePrefs                      config.InterfacePreferences
	toast                               toast
	toastID                             uint64
	activityFilter                      config.SessionFilter
	activityMatches                     []activityRow
	footerPage                          int
	footerContext                       string
	language                            string
	aboutOrigin                         *aboutOrigin
	pendingCommands                     []tea.Cmd
	sessionBusy                         bool
	sessionRequest                      uint64
	sessionStatusesDirty                bool
	sessionLogID                        string
	terminalOutput                      io.Writer
	rename                              *nameEditor
	runName                             string
	composer                            textarea.Model
	runSkill                            string
	composeFocus                        int
	parents                             map[string]string
	showMetadata                        bool
	confirm                             *confirmation
	places                              map[string]browserPlace
	drafts                              map[string]string
	recent                              []history.Invocation
	compactDetail                       bool
	job                                 *operation
	installAgents                       []string
	help                                shortcutHelp
	community                           communityManager
	wizard                              *creatorWizard
	sessionAlive                        map[string]bool
	sessionLog                          string
	logContent                          string
	logOffset                           int
	paletteOpen                         bool
	paletteSessionActions               bool
	paletteQuery                        string
	paletteCursor                       int
	maximized                           bool
	screenScroll                        int
	editor                              textarea.Model
	options                             Options
	screen                              string
	cursor, width, height, mode, offset int
	names                               []string
	filter, question                    textinput.Model
	directoryOnly                       bool
	focus                               string
	preview                             viewport.Model
	theme                               config.Theme
	agent, status, sortMode             string
	activityRows                        []activityRow
	activitySessions                    []sessions.Session
	sessionRows                         []sessions.Session
	historyRows                         []history.Invocation
	stats                               history.Stats
	total                               int
	settingsRow, settingsColumn         int
	firstRun                            bool
}

// New loads saved appearance and the initial screen.
func New(options Options) (*Model, error) {
	if options.Home == "" {
		home, err := os.UserHomeDir()
		if err != nil {
			return nil, err
		}
		options.Home = home
	}
	prefs := config.Store{Dir: filepath.Join(options.Home, ".ashley")}
	screen := options.Screen
	if screen == "" {
		screen = "hub"
	}
	m := &Model{options: options, screen: screen, width: 100, height: 30, theme: prefs.LoadTheme(), agent: prefs.LoadAgent(), sortMode: "time"}
	m.editor = textarea.New()
	m.composer = textarea.New()

	m.composer.ShowLineNumbers = false
	m.composer.CharLimit = 0
	m.runSkill = "raw"
	m.filter = textinput.New()

	m.filter.CharLimit = 0
	m.question = textinput.New()

	m.question.CharLimit = 0
	m.preview = viewport.New(80, 20)
	m.interfacePrefs = prefs.LoadInterface()
	m.activityFilter = m.interfacePrefs.DefaultSessionFilter()
	m.applyLanguage()
	// Useful defaults let the first run start with work, not appearance setup.
	m.firstRun = !prefs.ThemeConfigured()
	for i, mode := range modes {
		if mode == prefs.Load().PermissionMode {
			m.mode = i
		}
	}
	m.refresh()
	if m.screen == "create" {
		m.startCreator()
		m.sizeCreatorEditor()
	}
	if m.screen == "compose" {
		m.sizeComposer()
		m.composer.Focus()
	}
	return m, nil
}
func (m *Model) prefs() config.Store {
	return config.Store{Dir: filepath.Join(m.options.Home, ".ashley")}
}
func (m *Model) manager() sessions.Manager {
	if m.options.Sessions != nil {
		return *m.options.Sessions
	}
	return sessions.Manager{Dir: filepath.Join(m.options.Home, ".ashley", "sessions")}
}
func (m *Model) db() (*history.Store, error) {
	return history.Open(history.Path(m.options.Home, runtime.GOOS, os.Getenv("XDG_DATA_HOME")))
}
func (m *Model) refresh() {
	m.status = ""
	switch m.screen {
	case "hub":
		store, err := m.db()
		if err == nil {
			m.recent, err = store.Query(history.Filter{}, 3, 0)
			store.Close()
		}
		if err != nil {
			m.status = err.Error()
		}
	case "vibe":
		names, err := m.options.Catalog.Names()
		if err != nil {
			m.status = err.Error()
			break
		}
		m.names = nil
		query := strings.TrimPrefix(strings.ToLower(strings.TrimSpace(m.filter.Value())), "a-")
		for _, name := range names {
			def, err := m.options.Catalog.Load(name)
			if err != nil {
				m.status = err.Error()
				continue
			}
			if strings.Contains(strings.ToLower(name+" "+def.Description), query) {
				m.names = append(m.names, name)
			}
		}
		sort.SliceStable(m.names, func(i, j int) bool { return skillRank(m.names[i], query) < skillRank(m.names[j], query) })
	case "activity":
		m.refreshActivity()
	case "sessions":
		m.sessionStatusesDirty = true
		rows, err := m.manager().All()
		if err != nil {
			m.status = err.Error()
		} else {
			f := sessions.Filter{Search: m.filter.Value()}
			if m.directoryOnly {
				f.Search, f.CWD = "", m.filter.Value()
			}
			m.sessionRows = sessions.Sort(sessions.FilterRows(rows, f), m.sortMode)
		}
	case "history", "stats":
		store, err := m.db()
		if err != nil {
			m.status = err.Error()
			break
		}
		defer store.Close()
		if m.screen == "history" {
			f := history.Filter{Search: m.filter.Value()}
			if m.directoryOnly {
				f.Search, f.CWD = "", m.filter.Value()
			}
			m.historyRows, err = store.Query(f, 50, m.offset)
			if err == nil {
				m.total, err = store.Count(f)
			}
		} else {
			m.stats, err = store.Stats(history.Filter{})
		}
		if err != nil {
			m.status = err.Error()
		}
	}
	m.cursor = max(0, min(m.cursor, m.count()-1))
	m.updatePreview()
}
func (m *Model) count() int {
	switch m.screen {
	case "skills.sh":
		return len(skillsActions)
	case "hub":
		return len(hub) + len(m.recent)
	case "vibe":
		return len(m.names)
	case "activity":
		return len(m.activityRows)
	case "sessions":
		return len(m.sessionRows)
	case "history":
		return len(m.historyRows)
	}
	return 0
}
func (m *Model) updatePreview() {
	if m.screen != "skills.sh" && m.screen != "hub" && m.screen != "vibe" && !m.isActivity() {
		return
	}
	m.logOffset = 0
	if m.screen == "sessions" || m.screen == "activity" {
		m.refreshSessionDetails()
	}
	m.setPreviewContent()
	m.preview.GotoTop()
}

func (m *Model) setPreviewContent() {
	l := m.layout()
	m.preview.Width = l.detail.w
	m.preview.Height = l.detail.h
	if m.selectedSession().ID != "" {
		detail, _, _ := m.sessionPanels()
		m.preview.Height = detail.h
	}
	m.preview.SetContent(ansi.Wrap(m.detailText(), max(1, l.detail.w), ""))
}

// Init starts periodic session refreshes.
func (m *Model) Init() tea.Cmd {
	return tea.Batch(tea.Tick(3*time.Second, func(t time.Time) tea.Msg { return tick(t) }), m.takeCommands())
}

func (m *Model) takeCommands() tea.Cmd {
	commands := m.pendingCommands
	m.pendingCommands = nil
	return tea.Batch(commands...)
}
func (m *Model) execute(args ...string) tea.Cmd {
	return m.executeWithToast("", "", args...)
}

func (m *Model) executeWithToast(success, failure string, args ...string) tea.Cmd {
	if m.options.Execute != nil {
		return m.options.Execute(args)
	}
	executable, err := os.Executable()
	if err != nil {
		return func() tea.Msg { return completed{err, success, failure} }
	}
	if m.options.Root != "" {
		args = append([]string{"--root", m.options.Root}, args...)
	}
	return tea.ExecProcess(exec.Command(executable, args...), func(err error) tea.Msg { return completed{err, success, failure} })
}
func (m *Model) open(screen string) {
	m.footerContext, m.footerPage = "", 0
	m.rememberPlace()
	if screen != m.screen && (screen == "vibe" || screen == "create" || screen == "sync" || screen == "stats" || screen == "settings") {
		parent := "hub"
		if m.screen == "skills.sh" && (screen == "vibe" || screen == "create" || screen == "sync") {
			parent = "skills.sh"
		}
		if m.screen == "compose" && screen == "vibe" {
			parent = "compose"
		}
		m.parents[screen] = parent
	}
	m.screen = screen
	m.question.SetValue(m.drafts[screen])
	m.compactDetail = false
	m.maximized = false
	m.screenScroll = 0
	m.cursor = 0
	m.offset = 0
	m.focus = ""
	m.filter.SetValue("")
	m.directoryOnly = false
	if place, ok := m.places[screen]; ok {
		m.cursor, m.offset = place.cursor, place.offset
		m.filter.SetValue(place.filter)
		m.directoryOnly = place.directoryOnly
	}
	m.filter.Blur()
	m.question.Blur()
	m.refresh()
	if place, ok := m.places[screen]; ok {
		m.preview.SetYOffset(place.preview)
		m.logOffset = place.log
	}
	if screen == "sync" {
		m.detectInstallAgents()
	}
	if screen == "compose" {
		m.sizeComposer()
		m.composeFocus = 0
		m.composer.Focus()
	}
	if screen == "settings" {
		m.focusSettings()
	}
	if screen == "create" && m.wizard == nil && m.editor.Value() == "" {
		m.startCreator()
	}
	if screen == "create" {
		m.sizeCreatorEditor()
		m.keepCreatorVisible()
	}
}

// Update handles navigation, editable fields, and screen-specific actions.
func (m *Model) Update(message tea.Msg) (model tea.Model, command tea.Cmd) {
	defer func() { command = tea.Batch(command, m.takeCommands()) }()
	message = extendedKey(message)
	switch msg := message.(type) {
	case toastExpired:
		if uint64(msg) == m.toastID {
			m.toast = toast{}
		}
		return m, nil
	case communityResult:
		m.communityFinished(msg)
		return m, nil
	case sessionDetailsLoaded:
		m.acceptSessionDetails(msg)
		return m, nil
	case clipboardSent:
		m.status = "Clipboard request sent to your terminal"
		return m, nil
	case tabShortcut:
		if m.confirm != nil || m.rename != nil {
			return m, nil
		}
		screen := navigationTarget(fmt.Sprintf("ctrl+%d", msg))
		if screen == "" {
			return m, nil
		}
		m.paletteOpen = false
		m.paletteSessionActions = false
		m.open(screen)
		if screen == "compose" {
			return m, m.composer.Focus()
		}
		return m, nil
	case tea.MouseMsg:
		return m, m.mouse(msg)
	case tea.WindowSizeMsg:
		m.footerContext, m.footerPage = "", 0
		m.width = msg.Width
		m.height = msg.Height
		if m.width >= 76 {
			m.compactDetail = false
		}
		m.sizeComposer()
		m.preview.Width = max(20, msg.Width*2/3-6)
		m.preview.Height = max(3, msg.Height-10)
		m.filter.Width = max(10, msg.Width-20)
		m.question.Width = max(10, msg.Width-20)
		m.editor.SetWidth(max(20, msg.Width-8))
		m.editor.SetHeight(max(3, msg.Height-10))
		m.updatePreview()
		if m.screen == "settings" {
			m.keepSettingVisible()
		}
		if m.screen == "compose" {
			m.sizeComposer()
		}
		if m.screen == "log" || m.screen == "create-preview" {
			m.sizeLogPreview()
		}
		if m.screen == "help" {
			m.help.offset = min(m.help.offset, m.helpMaxOffset())
		}
		if m.screen == "create" {
			m.sizeCreatorEditor()
			m.keepCreatorVisible()
		}
		if m.screen == "about" {
			m.scrollAbout(0)
		}
	case operationFinished:
		if m.job == msg.job {
			m.job.busy = false
			m.job.output = msg.output
			m.job.err = msg.err
			m.job.elapsed = msg.elapsed
			m.notify("Skills synced", "Skill sync failed", msg.err)
		}
	case completed:
		m.refresh()
		if m.screen == "sync" {
			m.detectInstallAgents()
		}
		if msg.success != "" {
			m.notify(msg.success, msg.failure, msg.err)
		} else if msg.err != nil {
			m.status = msg.err.Error()
		} else {
			m.status = "✓ Completed successfully."
		}
	case tick:
		if m.screen == "activity" && m.confirm == nil && m.rename == nil && !m.sessionBusy {
			detailOffset, logOffset := m.preview.YOffset, m.logOffset
			m.refresh()
			m.preview.SetYOffset(detailOffset)
			m.logOffset = logOffset
		}
		if m.screen == "sessions" && m.confirm == nil {
			selected := ""
			if len(m.sessionRows) > 0 {
				selected = m.sessionRows[m.cursor].ID
			}
			detailOffset, logOffset := m.preview.YOffset, m.logOffset
			m.refresh()
			for index, session := range m.sessionRows {
				if session.ID == selected {
					m.cursor = index
					m.updatePreview()
					m.preview.SetYOffset(detailOffset)
					m.logOffset = logOffset
					break
				}
			}
		}
		return m, m.Init()
	case tea.KeyMsg:
		key := msg.String()
		if key == "f6" {
			m.nextFooterPage()
			return m, nil
		}
		if m.confirm != nil {
			return m, m.confirmKey(key)
		}
		if m.rename != nil {
			return m, m.nameKey(msg)
		}
		if key == "N" && m.isActivity() && m.focus != "filter" {
			return m, m.beginName()
		}
		if m.paletteOpen {
			return m, m.paletteKey(msg)
		}
		if key == "ctrl+p" {
			m.paletteOpen = true
			m.paletteSessionActions = false
			m.paletteQuery = ""
			m.paletteCursor = 0
			return m, nil
		}
		if m.screen == "help" {
			return m, m.helpKey(msg)
		}
		if key == "?" && m.focus == "" && m.screen != "create" && !(m.screen == "compose" && m.composeFocus == 0) {
			m.openShortcutHelp()
			return m, nil
		}
		if m.screen == "community" {
			return m, m.communityKey(msg)
		}
		if m.screen == "about" {
			if key == "ctrl+c" {
				return m, m.quit()
			}
			m.aboutKey(key)
			return m, nil
		}
		if m.screen == "compose" {
			return m, m.composeKey(msg)
		}
		if key == "esc" && m.compactDetail {
			m.compactDetail = false
			m.updatePreview()
			return m, nil
		}
		if key == "esc" && m.maximized {
			m.maximized = false
			return m, nil
		}
		if m.screen == "create" && key != "ctrl+c" {
			cmd := m.createKey(msg)
			m.keepCreatorVisible()
			m.sizeCreatorEditor()
			return m, cmd
		}
		if m.screen == "create-preview" && key == "esc" {
			m.screen = "create"
			return m, nil
		}
		if key == "ctrl+c" {
			return m, m.quit()
		}
		if m.isActivity() && key == "ctrl+f" {
			m.compactDetail = false
			m.toggleSearchScope()
			return m, nil
		}
		if m.isActivity() && key == "ctrl+u" {
			m.filter.SetValue("")
			m.applySearch()
			return m, nil
		}
		if m.focus == "skills-input" && key == "enter" {
			return m, m.activateSkills()
		}
		if m.focus != "" {
			if key == "tab" {
				m.focus = ""
				m.filter.Blur()
				m.question.Blur()
				return m, nil
			}
			if key == "esc" {
				m.focus = ""
				m.filter.Blur()
				m.question.Blur()
				return m, nil
			}
			if key == "enter" {
				m.focus = ""
				m.filter.Blur()
				return m, nil
			}
			var cmd tea.Cmd
			if m.focus == "filter" {
				previous := m.filter.Value()
				m.filter, cmd = m.filter.Update(msg)
				if m.filter.Value() != previous {
					m.applySearch()
				}
			} else {
				m.question, cmd = m.question.Update(msg)
			}
			return m, cmd
		}
		if m.screen == "settings" {
			return m, m.settingsKey(key)
		}
		if key == "esc" {
			if m.screen == "log" {
				destination := "sessions"
				if m.parents["log"] == "activity" {
					destination = "activity"
				}
				m.open(destination)
				return m, nil
			}
			if m.isActivity() && m.options.Screen == m.screen && m.filter.Value() != "" {
				m.filter.SetValue("")
				m.applySearch()
				return m, nil
			}
			if m.screen == "hub" {
				return m, m.quit()
			}
			m.open(m.backDestination())
			return m, nil
		}
		if key == "q" && (m.screen == "hub" || (m.options.Screen == m.screen && m.isActivity())) {
			return m, m.quit()
		}
		if m.screen == "sync" {
			return m, m.operationKey(key)
		}
		switch key {
		case "f":
			if m.screen == "activity" {
				m.cycleActivityFilter()
			}
		case "v", "right":
			if m.width < 76 && (m.screen == "vibe" || m.isActivity() || m.screen == "skills.sh") {
				m.compactDetail = !m.compactDetail
				m.updatePreview()
			}
		case "i":
			if m.screen == "vibe" || m.isActivity() {
				m.showMetadata = !m.showMetadata
				m.updatePreview()
			}
		case "t":
			if m.screen == "sessions" {
				m.open("history")
			} else if m.screen == "history" {
				m.open("sessions")
			}
		case "up", "k":
			m.cursor = max(0, m.cursor-1)
			m.updatePreview()
		case "down", "j":
			m.cursor = min(max(0, m.count()-1), m.cursor+1)
			m.updatePreview()
		case "/":
			if m.screen == "vibe" || m.isActivity() {
				m.compactDetail = false
				m.focus = "filter"
				return m, m.filter.Focus()
			}
		case "tab":
			if m.screen == "vibe" {
				return m, m.activate()
			}
		case "r":
			m.refresh()
		case "enter":
			return m, m.activate()
		case "p":
			if m.screen == "vibe" {
				return m, m.copyPrompt()
			}
			if m.screen == "activity" {
				m.cursor = max(0, m.cursor-m.visibleRows())
				m.updatePreview()
			}
			if m.screen == "history" {
				m.offset = max(0, m.offset-50)
				m.refresh()
			}
		case "n":
			if m.screen == "activity" {
				m.cursor = min(max(0, m.count()-1), m.cursor+m.visibleRows())
				m.updatePreview()
			}
			if m.screen == "history" && m.offset+50 < m.total {
				m.offset += 50
				m.refresh()
			}
		case "s":
			if m.screen == "sessions" || m.screen == "activity" {
				if m.sortMode == "time" {
					m.sortMode = "skill"
				} else {
					m.sortMode = "time"
				}
				m.refresh()
			}
		case "D":
			if m.screen == "sessions" || m.screen == "activity" {
				m.requestConfirmation("cleanup")
			}
		case "c", "l", "K", "X", "d":
			if m.screen == "hub" && key == "c" && len(m.recent) > 0 {
				return m, m.execute("history", "resume", fmt.Sprint(m.recent[0].ID))
			}
			if m.requestConfirmation(key) {
				return m, nil
			}
			return m, m.recordAction(key)
		case "pgup", "pgdown":
			if m.screen == "stats" {
				delta := max(1, m.readingRect().h-2)
				if key == "pgup" {
					delta = -delta
				}
				m.screenScroll = max(0, min(m.statsMaxScroll(), m.screenScroll+delta))
				return m, nil
			}
			var cmd tea.Cmd
			m.preview, cmd = m.preview.Update(msg)
			return m, cmd
		}
	default:
		if m.screen == "help" && m.help.search.Focused() {
			var cmd tea.Cmd
			m.help.search, cmd = m.help.search.Update(message)
			return m, cmd
		}
		if m.screen == "compose" {
			var cmd tea.Cmd
			m.composer, cmd = m.composer.Update(message)
			return m, cmd
		}
	}
	return m, nil
}
func (m *Model) activate() tea.Cmd {
	switch m.screen {
	case "activity":
		return m.activateActivity()
	case "history":
		if len(m.historyRows) > 0 {
			return m.execute("history", "resume", fmt.Sprint(m.historyRows[m.cursor].ID))
		}
	case "skills.sh":
		return m.activateSkills()
	case "hub":
		if m.cursor >= len(hub) {
			return m.execute("history", "resume", fmt.Sprint(m.recent[m.cursor-len(hub)].ID))
		}
		key := hub[m.cursor]
		switch key {
		case "about":
			m.openAbout()
		case "sync":
			m.open(key)
			return m.startOperation("sync")
		default:
			m.open(key)
			if key == "compose" {
				return m.composer.Focus()
			}
		}
	case "vibe":
		if len(m.names) > 0 {
			m.runSkill = m.names[m.cursor]
			m.open("compose")
			return m.composer.Focus()
		}
	case "sessions":
		if len(m.sessionRows) > 0 {
			if _, known := m.sessionAlive[m.sessionRows[m.cursor].ID]; !known {
				return nil
			}
			if !m.sessionAlive[m.sessionRows[m.cursor].ID] {
				return m.resumeSession(m.sessionRows[m.cursor].ID)
			}
			return m.execute("attach", m.sessionRows[m.cursor].ID)
		}
	}
	return nil
}

func (m *Model) resumeSession(sessionID string) tea.Cmd {
	if sessionID == "" {
		m.status = "This session has no saved ID. Press L to view its log."
		return nil
	}
	store, err := m.db()
	if err != nil {
		m.status = err.Error()
		return nil
	}
	defer store.Close()
	entries, err := store.Query(history.Filter{SessionID: sessionID}, 1, 0)
	if err != nil {
		m.status = err.Error()
		return nil
	}
	if len(entries) == 0 {
		m.status = "No history entry is linked to this session. Press L to view its log."
		return nil
	}
	return m.execute("history", "resume", fmt.Sprint(entries[0].ID))
}

func (m *Model) settingsKey(key string) tea.Cmd {
	switch key {
	case "up", "down", "left", "right", "tab", "shift+tab":
		m.moveSettingFocus(key)
	case "enter", " ":
		var value string
		for _, control := range m.settingsControls() {
			if control.row == m.settingsRow && control.column == m.settingsColumn {
				value = control.key
				break
			}
		}
		if value == "" {
			return nil
		}
		switch m.settingsRow {
		case settingAgent:
			m.agent = value
		case settingAppearance:
			m.theme.Mode = value
		case settingAccent:
			m.theme.Preset = value
		case settingShortcutBar, settingLanguage, settingSessionFilter, settingToastPosition:
			next := m.interfacePrefs
			switch m.settingsRow {
			case settingShortcutBar:
				next.ShortcutBar = config.ShortcutBarMode(value)
			case settingLanguage:
				next.Language = value
			case settingSessionFilter:
				next.SessionFilter = config.SessionFilter(value)
			case settingToastPosition:
				next.ToastPosition = config.ToastPosition(value)
			}
			if m.saveInterface(next) {
				switch m.settingsRow {
				case settingSessionFilter:
					m.activityFilter = next.DefaultSessionFilter()
				case settingToastPosition:
					m.notify("Toast position saved", "", nil)
				}
			}
			m.keepSettingVisible()
			return nil
		case settingDone:
			return m.finishSettings()
		}
		if err := m.prefs().SaveAgent(m.agent); err != nil {
			m.status = err.Error()
		}
		if err := m.prefs().SaveTheme(m.theme); err != nil {
			m.status = err.Error()
		}
	case "esc":
		return m.finishSettings()
	}
	m.keepSettingVisible()
	return nil
}
func (m *Model) finishSettings() tea.Cmd {
	if err := m.prefs().SaveTheme(m.theme); err != nil {
		m.status = err.Error()
		return nil
	}
	if err := m.prefs().SaveAgent(m.agent); err != nil {
		m.status = err.Error()
		return nil
	}
	screen := m.backDestination()
	if m.firstRun && m.options.Screen != "" {
		screen = m.options.Screen
	}
	m.firstRun = false
	m.open(screen)
	return nil
}
func (m *Model) recordAction(key string) tea.Cmd {
	if m.screen == "sessions" || m.screen == "activity" && (key == "cleanup" || key == "X" || m.selectedSession().ID != "") {
		if key == "cleanup" {
			n, err := m.manager().CleanDead()
			m.refresh()
			m.notify("Finished sessions cleared", "Session cleanup failed", err)
			if err == nil {
				m.toast.detail = fmt.Sprintf(m.tr("Removed %d finished sessions."), n)
			}
			return nil
		}
		if key == "X" {
			_, err := m.manager().KillAll()
			m.refresh()
			m.notify("All sessions stopped", "Could not stop all sessions", err)
			return nil
		}
		s := m.selectedSession()
		if s.ID == "" {
			return nil
		}
		switch key {
		case "c":
			return m.copyText(s.ID)
		case "l":
			text, err := sessions.ReadLog(s, 0)
			if err != nil {
				m.status = err.Error()
			} else {
				m.rememberPlace()
				m.parents["log"] = m.screen
				m.screen = "log"
				m.logContent = sessions.DisplayLog(text)
				m.sizeLogPreview()
				m.preview.GotoTop()
			}
		case "K":
			err := m.manager().Kill(s)
			m.refresh()
			m.notify("Session stopped", "Could not stop session", err)
		case "d":
			if m.manager().Alive(s) {
				m.status = "Kill the running session before deleting its log."
			} else {
				err := m.manager().Remove(s, true)
				m.refresh()
				m.notify("Session deleted", "Could not delete session", err)
			}
		}
	} else if entry := m.selectHistoryEntry(); key == "d" && entry.ID != 0 {
		store, err := m.db()
		if err == nil {
			_, err = store.Delete(entry.ID)
			store.Close()
		}
		m.refresh()
		m.notify("History entry deleted", "Could not delete history entry", err)
	}
	return nil
}
func (m *Model) copyPrompt() tea.Cmd {
	if len(m.names) == 0 {
		return nil
	}
	doc, err := m.options.Catalog.Document(m.names[m.cursor])
	if err != nil {
		m.status = err.Error()
		return nil
	}
	text, err := skills.Prompt(doc, m.composer.Value(), nil)
	if err != nil {
		m.status = err.Error()
		return nil
	}
	return m.copyText(text)
}
func (m *Model) copyText(text string) tea.Cmd {
	return func() tea.Msg {
		if remoteTerminal() && m.terminalOutput != nil {
			return m.copyTerminal(text)
		}
		var args []string
		if runtime.GOOS == "darwin" {
			args = []string{"pbcopy"}
		} else if _, err := exec.LookPath("wl-copy"); err == nil {
			args = []string{"wl-copy"}
		} else {
			args = []string{"xclip", "-selection", "clipboard"}
		}
		if _, err := exec.LookPath(args[0]); err != nil && m.terminalOutput != nil {
			return m.copyTerminal(text)
		}
		ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
		defer cancel()
		cmd := exec.CommandContext(ctx, args[0], args[1:]...)
		cmd.Stdin = strings.NewReader(text)
		return completed{err: cmd.Run()}
	}
}

// Run opens the terminal application and restores terminal state on exit.
func Run(options Options, output io.Writer) error {
	// Textual retains grayscale backgrounds under NO_COLOR; keep selection visible.
	previous := lipgloss.ColorProfile()
	if _, set := os.LookupEnv("NO_COLOR"); set {
		lipgloss.SetColorProfile(termenv.TrueColor)
		defer lipgloss.SetColorProfile(previous)
	}
	model, err := New(options)
	if err != nil {
		return err
	}
	keyboard := &keyboardOutput{Writer: output}
	model.terminalOutput = keyboard
	defer keyboard.restore()
	_, err = tea.NewProgram(model, tea.WithAltScreen(), tea.WithMouseCellMotion(), tea.WithOutput(keyboard)).Run()
	return err
}
