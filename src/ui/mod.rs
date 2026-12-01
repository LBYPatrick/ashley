mod activity;
mod activity_view;
mod creator;
mod data;
mod editor;
mod frame;
#[cfg(unix)]
mod keyboard;
mod shortcuts;
#[cfg(not(unix))]
mod keyboard {
    use crossterm::event::{self, Event};
    use std::{io, time::Duration};
    pub(super) struct Input;
    impl Input {
        pub fn new() -> io::Result<Self> {
            Ok(Self)
        }
        pub fn next(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
            if event::poll(timeout)? {
                event::read().map(Some)
            } else {
                Ok(None)
            }
        }
    }
}

mod analytics;
mod operation;
mod settings;
mod settings_reset;
#[cfg(test)]
mod settings_reset_tests;
mod views;
use crate::catalog::Catalog;
use creator::Creator;
use crossterm::{
    cursor,
    event::{
        self, Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M, MouseButton,
        MouseEventKind,
    },
    execute, terminal,
};
use data::*;
use frame::Frame;
use serde_json::Value;
use std::{
    collections::HashMap,
    io::{self, Write},
    time::{Duration, Instant},
};

#[derive(Default, PartialEq, Eq)]
enum Focus {
    #[default]
    Normal,
    Search,
    Palette,
    Name,
    Library,
    Confirm,
}
struct Model {
    activity_state: activity::State,
    shortcuts: shortcuts::State,
    cwd: String,
    mono: bool,
    auto_light: Option<bool>,
    root: Option<String>,
    screen: String,
    initial: String,
    parents: HashMap<String, String>,
    places: HashMap<String, (usize, String, usize, bool)>,
    field_caret: editor::Caret,
    cursor: usize,
    focus: Focus,
    status: String,
    filter: String,
    input: String,
    palette_cursor: usize,
    scroll: usize,
    full: bool,
    compact: bool,
    directory: bool,
    metadata: bool,
    sort: bool,
    skill: String,
    draft: String,
    caret: editor::Caret,
    session_log: String,
    session_log_id: String,
    log_scroll: usize,
    name: String,
    compose_focus: usize,
    mode: usize,
    agent: usize,
    creator: Creator,
    names: Vec<(String, Value)>,
    rows: Vec<Value>,
    stats: Value,
    prefs: Value,
    theme: Value,
    palettes: Value,
    language: usize,
    first_run: bool,
    output: String,
    settings_cursor: usize,
    activity_filter: usize,
    bundles: [bool; 3],
    installed_bundles: [bool; 3],
    bundle_state_error: Option<String>,
    bundle_log: bool,
    job: Option<operation::Operation>,
    bundle_job: Option<operation::Operation>,
    toast: Option<operation::Toast>,
    pending: Option<String>,
    accept: bool,
    confirm_scroll: usize,
    exit: bool,
    w: usize,
    h: usize,
    footer_page: usize,
}
impl Model {
    fn new(root: Option<&str>, s: &str) -> Self {
        let prefs = crate::config::prefs();
        let theme = data(&home().join("theme.json"));
        let agent = AGENTS
            .iter()
            .position(|a| prefs["agent"] == a.0)
            .unwrap_or(0);
        let mode = match crate::config::load()["defaults"]["permission_mode"].as_str() {
            Some("dsp") => 1,
            Some("auto") => 2,
            Some("afk") => 3,
            _ => 0,
        };
        let activity_filter = match prefs["session_filter"].as_str() {
            Some("running") => 1,
            Some("finished") => 2,
            _ => 0,
        };
        let mut m = Self {
            auto_light: None,
            activity_state: Default::default(),
            shortcuts: Default::default(),
            cwd: std::env::current_dir()
                .unwrap_or_default()
                .display()
                .to_string(),
            mono: std::env::var_os("NO_COLOR").is_some(),
            root: root.map(str::to_owned),
            screen: s.into(),
            initial: s.into(),
            parents: HashMap::new(),
            places: HashMap::new(),
            field_caret: Default::default(),
            cursor: 0,
            focus: Focus::Normal,
            status: String::new(),
            filter: String::new(),
            input: String::new(),
            palette_cursor: 0,
            scroll: 0,
            full: false,
            compact: false,
            directory: false,
            metadata: false,
            sort: false,
            skill: "raw".into(),
            draft: String::new(),
            caret: Default::default(),
            session_log: String::new(),
            session_log_id: String::new(),
            log_scroll: 0,
            name: String::new(),
            compose_focus: 0,
            mode,
            agent,
            creator: Creator::new(),
            names: vec![],
            rows: vec![],
            stats: Value::Null,
            prefs,
            theme,
            palettes: serde_json::from_str(include_str!("../../internal/tui/theme_values.json"))
                .expect("theme table"),
            language: 0,
            first_run: !home().join("theme.json").is_file(),
            output: String::new(),
            settings_cursor: agent,
            activity_filter,
            bundles: [false; 3],
            installed_bundles: [false; 3],
            bundle_state_error: None,
            bundle_log: false,
            job: None,
            bundle_job: None,
            toast: None,
            pending: None,
            accept: false,
            confirm_scroll: 0,
            exit: false,
            w: 100,
            h: 30,
            footer_page: 0,
        };
        m.creator.files(root);
        m.language = m.lang();
        m
    }
    fn lang(&self) -> usize {
        fn index(s: &str) -> usize {
            match s
                .split(['_', '-', '.', '@'])
                .next()
                .unwrap_or("")
                .to_lowercase()
                .as_str()
            {
                "zh" => 1,
                "ko" => 2,
                "ja" => 3,
                "vi" => 4,
                _ => 0,
            }
        }
        if let Some(s) = self.prefs["language"]
            .as_str()
            .filter(|s| *s != "auto" && !s.is_empty())
        {
            return index(s);
        }
        for key in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
            if let Ok(v) = std::env::var(key)
                && !v.is_empty()
            {
                return index(v.split(':').next().unwrap_or(&v));
            }
        }
        0
    }
    fn tr<'a>(&self, s: &'a str) -> &'a str {
        use std::sync::LazyLock;
        static TABLE: LazyLock<HashMap<&str, Vec<&str>>> = LazyLock::new(|| {
            include_str!("../../internal/tui/translations.txt")
                .lines()
                .map(|line| {
                    let mut it = line.split('\t');
                    (it.next().unwrap_or(""), it.collect())
                })
                .collect()
        });
        if self.language == 0 {
            return s;
        }
        TABLE
            .get(s)
            .and_then(|v| v.get(self.language - 1))
            .copied()
            .filter(|s| !s.is_empty())
            .unwrap_or(s)
    }
    fn query(&self, args: &[&str]) -> Result<Value, String> {
        let out = output(self.root.as_deref(), args)?;
        serde_json::from_str(&out).map_err(|e| e.to_string())
    }
    fn refresh(&mut self) {
        if let Err(e) = self.load() {
            self.status = e
        }
        self.cursor = self.cursor.min(self.count().saturating_sub(1));
    }
    fn load(&mut self) -> Result<(), String> {
        match self.screen.as_str() {
            "hub" => self.rows = activity::recent(3).map_err(|e| e.to_string())?,
            "stats" => self.stats = self.query(&["history", "stats", "--json"])?,
            "vibe" => {
                let cat = Catalog::new(self.root.as_deref());
                let q = self.filter.trim().to_lowercase();
                let q = q.trim_start_matches("a-");
                self.names.clear();
                for n in cat.names()? {
                    let raw = cat
                        .read(&format!("skills/{n}.jsonc"))
                        .map_err(|e| e.to_string())?;
                    let v: Value = json5::from_str(&raw).map_err(|e| e.to_string())?;
                    if format!("{n} {}", v["description"].as_str().unwrap_or(""))
                        .to_lowercase()
                        .contains(q)
                    {
                        self.names.push((n, v))
                    }
                }
                self.names.sort_by_key(|(n, _)| {
                    if n == q {
                        0
                    } else if n.starts_with(q) {
                        1
                    } else if n.contains(q) {
                        2
                    } else {
                        3
                    }
                });
            }
            "activity" | "sessions" | "history" => self.load_activity()?,
            "community"
                if !self
                    .bundle_job
                    .as_ref()
                    .is_some_and(operation::Operation::busy) =>
            {
                self.update_bundles(true)
            }
            _ => {}
        }
        Ok(())
    }
    fn open(&mut self, s: &str) {
        if s == "help" {
            self.open_help();
            return;
        }
        self.activity_state.actions = false;
        self.places.insert(
            self.screen.clone(),
            (
                self.cursor,
                self.filter.clone(),
                self.scroll,
                self.directory,
            ),
        );
        let origin = match (s, self.screen.as_str()) {
            ("about" | "help" | "log" | "create-preview", old) => old,
            ("vibe", "compose") => "compose",
            ("community" | "create" | "vibe" | "sync", "skills.sh") => "skills.sh",
            _ => "hub",
        };
        self.parents.insert(s.into(), origin.into());
        self.screen = s.into();
        self.bundle_log = false;
        self.scroll = 0;
        self.full = false;
        self.compact = false;
        self.filter.clear();
        self.status.clear();
        self.focus = Focus::Normal;
        (self.cursor, self.filter, self.scroll, self.directory) =
            self.places.get(s).cloned().unwrap_or_default();
        self.field_caret.end();
        self.footer_page = 0;
        self.settings_cursor = self.agent;
        self.compose_focus = 0;
        self.refresh();
    }
    pub(super) fn footer_top(&self) -> usize {
        self.h.saturating_sub(self.footer().len())
    }
    fn count(&self) -> usize {
        match self.screen.as_str() {
            "hub" => 8 + self.rows.len(),
            "skills.sh" => LIBRARY.len(),
            "vibe" => self.names.len(),
            "activity" | "sessions" | "history" => self.rows.len(),
            "community" => 4,
            _ => 0,
        }
    }
    fn palette(&self) -> Vec<usize> {
        let q = self.input.to_lowercase();
        let session = matches!(self.screen.as_str(), "activity" | "sessions");
        PALETTE
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                if (self.activity_state.actions && *i < 14) || (!session && *i >= 14) {
                    return false;
                }
                format!("{} {} {} {}", p.0, p.1, self.tr(p.0), self.tr(p.1))
                    .to_lowercase()
                    .contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn capture(&mut self, args: &[&str]) -> Result<(), String> {
        self.output = output(self.root.as_deref(), args)?;
        Ok(())
    }
    fn handoff(&mut self, args: &[&str]) -> Result<(), String> {
        let mut cmd = ash(self.root.as_deref())?;
        suspend()?;
        let result = cmd.args(args).status().map_err(|e| e.to_string());
        enter()?;
        self.refresh();
        if !result?.success() {
            return Err("Command failed".into());
        }
        self.status = "✓ Completed successfully.".into();
        Ok(())
    }
    fn launch(&mut self) -> Result<(), String> {
        if self.skill == "raw" && self.draft.trim().is_empty() {
            self.compose_focus = 0;
            return Err("Describe a task, or choose a skill with Ctrl+S.".into());
        }
        let flag = format!("--{}", AGENTS[self.agent].0);
        let mut args = vec!["run", &flag, PERMISSIONS[self.mode].0];
        let name = format!("--name={}", self.name);
        if !self.name.is_empty() {
            args.push(&name)
        }
        let (skill, draft) = (self.skill.clone(), self.draft.clone());
        args.extend([&skill, "--", &draft]);
        self.handoff(&args)
    }
    fn activate(&mut self) -> Result<(), String> {
        match self.screen.as_str() {
            "hub" if self.cursor < 8 => {
                let s = HOME[self.cursor].0;
                self.open(s);
                if s == "sync" {
                    self.sync()?
                }
            }
            "hub" => {
                if let Some(n) = self.rows.get(self.cursor - 8) {
                    self.handoff(&["history", "resume", &n["id"].to_string()])?
                }
            }
            "vibe" => {
                if let Some((n, _)) = self.names.get(self.cursor) {
                    self.skill = n.clone();
                    self.open("compose")
                }
            }
            "activity" | "sessions" | "history" => self.activate_activity()?,
            "skills.sh" => {
                let action = LIBRARY[self.cursor].2;
                match action {
                    "browse" => self.open("vibe"),
                    "create" => self.open("create"),
                    "sync" => {
                        self.open("sync");
                        self.sync()?
                    }
                    "bundle" => self.open("community"),
                    "find" | "add" if self.focus != Focus::Library => {
                        self.focus = Focus::Library;
                        self.input.clear()
                    }
                    _ => {
                        let input = self.input.trim().to_owned();
                        if action == "add" && input.is_empty() {
                            return Err("Enter a repository or URL to install.".into());
                        }
                        if matches!(action, "add" | "find") && input.starts_with('-') {
                            return Err("Enter a source or search term, not a CLI flag.".into());
                        }
                        let mut args = vec!["__tui-command", "skills", action];
                        if matches!(action, "add" | "find") && !input.is_empty() {
                            args.push(&input)
                        }
                        if matches!(action, "add" | "list" | "remove") {
                            args.push("--global")
                        }
                        self.focus = Focus::Normal;
                        let result = self.handoff(&args);
                        let labels = match action {
                            "add" => {
                                Some(("Skill installer finished", "Skill installation failed"))
                            }
                            "remove" => {
                                Some(("Skill removal command finished", "Skill removal failed"))
                            }
                            "update" => Some(("Skills updated", "Skill update failed")),
                            _ => None,
                        };
                        if let Some((success, failure)) = labels {
                            self.notify(success, failure, result.err())
                        } else {
                            result?;
                        }
                    }
                }
            }
            "sync" => self.sync()?,
            "community" => self.toggle_bundle()?,
            _ => {}
        }
        Ok(())
    }
    fn paste(&mut self, s: &str) {
        if self.screen == "help" && self.focus != Focus::Palette {
            self.help_paste(s);
            return;
        }
        match self.focus {
            Focus::Name | Focus::Palette | Focus::Library => {
                self.field_caret.insert(&mut self.input, s);
                self.palette_cursor = 0
            }
            Focus::Search => {
                self.field_caret.insert(&mut self.filter, s);
                self.cursor = 0;
                self.refresh()
            }
            Focus::Normal if self.screen == "create" => self.creator.paste(s),
            Focus::Normal if self.screen == "compose" && self.compose_focus == 0 => {
                self.caret.insert(&mut self.draft, s)
            }
            _ => {}
        }
    }
    fn key(&mut self, k: KeyEvent) -> Result<(), String> {
        let ctrl = k.modifiers.contains(M::CONTROL);
        if ctrl && k.code == K::Char('c') {
            self.exit = true;
            return Ok(());
        }
        if ctrl
            && !matches!(self.focus, Focus::Name | Focus::Confirm)
            && let K::Char(c @ '1'..='5') = k.code
        {
            self.open(NAV[c as usize - '1' as usize].0);
            return Ok(());
        }
        if ctrl && !matches!(self.focus, Focus::Name | Focus::Confirm) && k.code == K::Char('p') {
            self.activity_state.actions = false;
            if self.focus == Focus::Palette {
                self.focus = Focus::Normal
            } else {
                self.focus = Focus::Palette;
                self.input.clear();
                self.field_caret.end();
                self.palette_cursor = 0
            }
            return Ok(());
        }
        if k.code == K::F(6) {
            self.next_footer_page();
            return Ok(());
        }
        if self.screen == "help" && self.focus != Focus::Palette {
            return self.help_key(k);
        }
        if self.screen == "log"
            && (k.code == K::Esc || ctrl && k.code == K::Char('b'))
            && self.restore_activity_log()
        {
            return Ok(());
        }
        if self.focus == Focus::Confirm {
            return self.confirm_key(k);
        }
        if self.focus != Focus::Normal {
            match k.code {
                K::Esc => {
                    self.activity_state.actions = false;
                    self.focus = Focus::Normal
                }
                K::Up if self.focus == Focus::Palette => {
                    self.palette_cursor = self.palette_cursor.saturating_sub(1)
                }
                K::Down if self.focus == Focus::Palette => {
                    self.palette_cursor =
                        (self.palette_cursor + 1).min(self.palette().len().saturating_sub(1))
                }
                K::Enter if self.focus == Focus::Library => self.activate()?,
                K::Enter if self.focus == Focus::Name => {
                    let name = self.input.split_whitespace().collect::<Vec<_>>().join(" ");
                    if self.screen == "compose" {
                        self.name = name;
                    } else if let Some(row) = self.rows.get(self.cursor) {
                        activity::rename(row, &name).map_err(|e| e.to_string())?;
                        self.refresh();
                        self.status = "Session name saved".into();
                    }
                    self.focus = Focus::Normal;
                }
                K::Enter if self.focus == Focus::Palette => {
                    if let Some(i) = self.palette().get(self.palette_cursor).copied() {
                        self.focus = Focus::Normal;
                        match i {
                            0..=10 => {
                                let s = [
                                    "compose",
                                    "about",
                                    "hub",
                                    "activity",
                                    "skills.sh",
                                    "vibe",
                                    "sync",
                                    "create",
                                    "stats",
                                    "settings",
                                    "help",
                                ][i];
                                self.open(s);
                                if s == "sync" {
                                    self.sync()?
                                }
                            }
                            11 => self.full = !self.full,
                            12 => self.screenshot()?,
                            14 | 15 => self.confirm(KeyEvent::from(K::Char(if i == 14 {
                                'X'
                            } else {
                                'D'
                            }))),
                            _ => self.exit = true,
                        }
                    }
                }
                K::Char('u') if ctrl && self.focus == Focus::Search => {
                    self.filter.clear();
                    self.refresh()
                }
                K::Char('f') if ctrl && self.focus == Focus::Search => {
                    self.directory = !self.directory;
                    self.refresh()
                }
                K::Tab | K::Enter => self.focus = Focus::Normal,
                _ if self.focus != Focus::Palette
                    && !matches!(k.code, K::Esc | K::Enter | K::Tab) =>
                {
                    if self.focus == Focus::Search {
                        let old = self.filter.clone();
                        self.field_caret.edit(&mut self.filter, k, false);
                        if self.filter != old {
                            self.cursor = 0;
                            self.refresh()
                        }
                    } else {
                        self.field_caret.edit(&mut self.input, k, false);
                    }
                }
                K::Char(c) if !ctrl => self.paste(&c.to_string()),
                K::Backspace => {
                    if self.focus == Focus::Search {
                        self.filter.pop();
                        self.refresh()
                    } else {
                        self.input.pop();
                        self.palette_cursor = 0
                    }
                }
                _ => {}
            }
            return Ok(());
        }
        if self.screen == "create"
            && (k.code == K::Esc || ctrl && k.code == K::Char('b'))
            && self.creator.back()
        {
            return Ok(());
        }
        if self.screen == "community" && self.community_key(k)? {
            return Ok(());
        }
        if k.code == K::Esc {
            if self.screen == "settings" {
                self.finish_settings()?;
                return Ok(());
            }
            if self.initial == self.screen
                && matches!(self.screen.as_str(), "activity" | "sessions" | "history")
                && !self.filter.is_empty()
            {
                self.filter.clear();
                self.refresh();
                return Ok(());
            }
            if self.compact || self.full {
                self.compact = false;
                self.full = false
            } else if self.screen == "hub" {
                self.exit = true
            } else {
                let s = self
                    .parents
                    .get(&self.screen)
                    .cloned()
                    .unwrap_or_else(|| "hub".into());
                self.open(&s)
            }
            return Ok(());
        }
        if self.screen == "create" {
            if self.creator.raw() && ctrl && k.code == K::Char('r') {
                self.output = self.creator.preview(self.root.as_deref())?;
                self.open("create-preview");
                return Ok(());
            }
            let status = self.creator.key(k, self.root.as_deref())?;
            if !status.is_empty() {
                self.status = status
            }
            return Ok(());
        }
        if self.screen == "compose" {
            match k.code {
                K::Char('s') if ctrl => self.open("vibe"),
                K::Char('n') if ctrl => {
                    self.focus = Focus::Name;
                    self.input = self.name.clone();
                    self.field_caret.end()
                }
                K::Char('d') if ctrl => self.skill = "raw".into(),
                K::Char('r') if ctrl => self.launch()?,
                K::Tab | K::BackTab => {
                    self.compose_focus =
                        (self.compose_focus + if k.code == K::Tab { 1 } else { 3 }) % 4
                }
                K::Left | K::Right | K::Enter | K::Char(' ') if self.compose_focus != 0 => {
                    match self.compose_focus {
                        1 => self.agent = (self.agent + 1) % 5,
                        2 => self.mode = (self.mode + if k.code == K::Left { 3 } else { 1 }) % 4,
                        _ => self.launch()?,
                    }
                }
                _ if self.compose_focus == 0 => {
                    self.caret.edit(&mut self.draft, k, true);
                }
                _ => {}
            }
            return Ok(());
        }
        if self.screen == "settings" {
            return self.settings_key(k);
        }
        let activity = matches!(self.screen.as_str(), "activity" | "sessions" | "history");
        if activity && self.activity_key(k)? {
            return Ok(());
        }
        match k.code {
            K::Char('q') if self.screen == "hub" || activity && self.screen == self.initial => {
                self.exit = true
            }
            K::Char('?') => self.open("help"),

            K::Char('/') if activity || self.screen == "vibe" || self.screen == "help" => {
                self.focus = Focus::Search;
                self.field_caret.end()
            }
            K::Char('f') if ctrl && activity => {
                self.directory = !self.directory;
                self.refresh()
            }
            K::Char('u') if ctrl && activity => {
                self.filter.clear();
                self.refresh()
            }
            K::Char('f') if self.screen == "activity" => {
                self.activity_filter = (self.activity_filter + 1) % 3;
                self.refresh()
            }
            K::Char('s') if activity => {
                self.sort = !self.sort;
                self.refresh()
            }
            K::Char('t') if self.screen == "sessions" => self.open("history"),
            K::Char('t') if self.screen == "history" => self.open("sessions"),
            K::Char('i') if self.screen == "sync" => {
                self.handoff(&["install", "--agent", AGENTS[self.agent].0])?
            }
            K::Char('i') => self.metadata = !self.metadata,
            K::Char('v') | K::Right if self.w < 76 => self.compact = !self.compact,
            K::Char('r') if self.screen == "sync" => self.sync()?,
            K::Char('r') => self.refresh(),
            K::Char('l') if activity => {
                if let Some(id) = self
                    .rows
                    .get(self.cursor)
                    .and_then(|v| v["id"].as_str())
                    .map(str::to_owned)
                {
                    let session = crate::runtime::sessions::load(&id).map_err(|e| e.to_string())?;
                    self.output = crate::runtime::sessions::preview(&session, 0, false)
                        .map_err(|e| e.to_string())?;
                    self.open("log")
                }
            }
            K::Char('l') if self.screen == "community" => self.open("log"),
            K::Char('N') if activity => {
                if let Some(v) = self.rows.get(self.cursor) {
                    self.input = v["name"].as_str().unwrap_or("").into();
                    self.focus = Focus::Name;
                }
            }
            K::Char('c') if self.screen == "hub" => {
                if let Some(v) = self.rows.first() {
                    self.handoff(&["history", "resume", &v["id"].to_string()])?
                }
            }
            K::Char('c') if activity => {
                if let Some(id) = self.rows.get(self.cursor).and_then(|r| r["id"].as_str()) {
                    self.status = activity::copy(id).map_err(|e| e.to_string())?
                }
            }
            K::Char('p') if self.screen == "vibe" => {
                if let Some((n, _)) = self.names.get(self.cursor) {
                    let doc = Catalog::new(self.root.as_deref()).document(n)?;
                    let text = crate::catalog::prompt(&doc, &self.draft, None)?;
                    self.status = activity::copy(&text).map_err(|e| e.to_string())?
                }
            }
            K::Char('p' | 'n') if activity => {
                let pitch = if self.h >= 20 { 3 } else { 2 };
                let page = (self.h.saturating_sub(11) / pitch).max(1);
                self.cursor = if k.code == K::Char('p') {
                    self.cursor.saturating_sub(page)
                } else {
                    (self.cursor + page).min(self.count().saturating_sub(1))
                };
            }
            K::Char('K' | 'X' | 'D' | 'd') if activity => self.confirm(k),
            K::Char(' ') if self.screen == "community" => self.activate()?,
            K::Enter => self.activate()?,
            K::Tab if self.screen == "vibe" => self.activate()?,
            K::Down | K::Char('j') => {
                if self.count() > 0 {
                    self.cursor = (self.cursor + 1).min(self.count() - 1);
                    self.scroll = 0
                } else {
                    self.scroll += 1
                }
            }
            K::Up | K::Char('k') => {
                if self.count() > 0 {
                    self.cursor = self.cursor.saturating_sub(1);
                    self.scroll = 0
                } else {
                    self.scroll = self.scroll.saturating_sub(1)
                }
            }
            K::PageDown => self.scroll = self.scroll.saturating_add(self.h.saturating_sub(8)),
            K::PageUp => self.scroll = self.scroll.saturating_sub(self.h.saturating_sub(8)),
            K::Home => self.scroll = 0,
            K::End => self.scroll = usize::MAX / 2,
            _ => {}
        }
        Ok(())
    }
    fn confirm(&mut self, k: KeyEvent) {
        if let K::Char(c) = k.code {
            let row = self.rows.get(self.cursor);
            if c == 'K' && row.is_none_or(|v| !v["id"].is_string()) || c == 'd' && row.is_none() {
                return;
            }
            if c == 'd' && row.is_some_and(|v| v["running"] == true) {
                self.status = "Kill the running session before deleting its log.".into();
                return;
            }
            self.confirm_scroll = 0;
            self.pending = Some(c.to_string());
            self.focus = Focus::Confirm;
            self.accept = false
        }
    }
    fn confirm_key(&mut self, k: KeyEvent) -> Result<(), String> {
        match k.code {
            K::Esc | K::Char('n') => self.focus = Focus::Normal,
            K::Left | K::Right | K::Tab | K::BackTab => self.accept = !self.accept,
            K::Up | K::Char('k') => self.scroll_confirm(-1, false),
            K::Down | K::Char('j') => self.scroll_confirm(1, false),
            K::PageDown | K::Char(' ') => self.scroll_confirm(1, true),
            K::PageUp => self.scroll_confirm(-1, true),
            K::Enter => {
                self.focus = Focus::Normal;
                if self.accept {
                    match self.pending.as_deref() {
                        Some("R") => return self.reset_settings(None),
                        Some("X") => self.capture(&["kill", "all"])?,
                        Some("K") => {
                            if let Some(id) = self
                                .rows
                                .get(self.cursor)
                                .and_then(|v| v["id"].as_str())
                                .map(str::to_owned)
                            {
                                self.capture(&["kill", &id])?
                            }
                        }
                        Some("D") => self.capture(&["sessions", "--list", "--clean"])?,
                        Some("d") => {
                            if let Some(v) = self.rows.get(self.cursor) {
                                activity::delete(v).map_err(|e| e.to_string())?
                            }
                        }
                        _ => {}
                    }
                    self.refresh();
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn screenshot(&mut self) -> Result<(), String> {
        let path = format!(
            "ashley-{}.svg",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let f = self.view();
        let color = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
        let (fg, bg) = f.colors();
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\"><rect width=\"100%\" height=\"100%\" fill=\"{bg}\"/><g font-family=\"monospace\" font-size=\"14\" fill=\"{fg}\">",
            f.w * 9,
            f.h * 18
        );
        for (i, row) in f.rows().iter().enumerate() {
            let text = color
                .replace_all(row, "")
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            svg.push_str(&format!(
                "<text x=\"0\" y=\"{}\" xml:space=\"preserve\">{text}</text>",
                i * 18 + 14
            ));
        }
        svg.push_str("</g></svg>");
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).truncate(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&path)
            .and_then(|mut file| file.write_all(svg.as_bytes()))
            .map_err(|e| e.to_string())?;
        self.status = format!("Screenshot saved: {path}");
        Ok(())
    }
}
fn stamp(v: &Value) -> &str {
    v["started_at"]
        .as_str()
        .or_else(|| v["timestamp"].as_str())
        .unwrap_or("")
}
fn enter() -> Result<(), String> {
    terminal::enable_raw_mode().map_err(|e| e.to_string())?;
    let mut out = io::stdout();
    execute!(
        out,
        terminal::EnterAlternateScreen,
        cursor::Hide,
        event::EnableMouseCapture,
        event::EnableBracketedPaste
    )
    .map_err(|e| e.to_string())?;
    write!(out, "\x1b[>4;2m\x1b[>1u")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}
fn suspend() -> Result<(), String> {
    let mut out = io::stdout();
    let _ = write!(out, "\x1b[<u\x1b[>4;0m");
    let r = execute!(
        out,
        event::DisableBracketedPaste,
        event::DisableMouseCapture,
        cursor::Show,
        terminal::LeaveAlternateScreen
    );
    let raw = terminal::disable_raw_mode();
    r.and(raw).map_err(|e| e.to_string())
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = suspend();
    }
}
pub fn run(root: Option<&str>, screen: &str) -> Result<(), String> {
    let mut m = Model::new(root, screen);
    m.refresh();
    let mut input = keyboard::Input::new().map_err(|e| {
        let msg = e.to_string();
        format!(
            "could not open a new TTY: open /dev/tty: {}",
            msg.split(" (os error")
                .next()
                .unwrap_or(&msg)
                .to_lowercase()
        )
    })?;
    enter()?;
    let guard = Guard;
    #[cfg(unix)]
    {
        // Terminals without OSC 11 support keep the environment-based fallback.
        print!("\x1b]11;?\x07");
    }
    let mut previous = Vec::<String>::new();
    let mut tick = Instant::now();
    while !m.exit {
        #[cfg(unix)]
        {
            m.auto_light = input.background_light;
        }
        m.poll_operations();
        let (w, h) = terminal::size().unwrap_or((100, 30));
        m.w = usize::from(w).max(20);
        m.h = usize::from(h).max(8);
        m.tick_activity();
        let rows = m.view().rows();
        let mut buf = String::new();
        for (i, row) in rows.iter().enumerate() {
            if previous.get(i) != Some(row) {
                buf.push_str(&format!("\x1b[{};1H{row}", i + 1))
            }
        }
        let mut out = io::stdout().lock();
        out.write_all(buf.as_bytes())
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())?;
        drop(out);
        previous = rows;
        if let Some(ev) = input
            .next(Duration::from_millis(400))
            .map_err(|e| e.to_string())?
        {
            match ev {
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if let Err(e) = m.key(k) {
                        m.status = e
                    };
                    if matches!(k.code, K::Enter | K::Char('r')) {
                        previous.clear()
                    }
                }
                Event::Paste(s) => m.paste(&s),
                Event::Mouse(e) => {
                    if let Err(e) = m.mouse(e.kind, e.column.into(), e.row.into()) {
                        m.status = e
                    }
                }
                Event::Resize(..) => previous.clear(),
                _ => {}
            }
        }
        if tick.elapsed() >= Duration::from_secs(3) {
            if m.focus == Focus::Normal && matches!(m.screen.as_str(), "activity" | "sessions") {
                m.refresh()
            }
            tick = Instant::now()
        }
    }
    drop(guard);
    Ok(())
}

#[cfg(test)]
mod parity;
