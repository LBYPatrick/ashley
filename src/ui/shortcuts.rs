use super::frame::Rect;
use super::*;
use frame::Style::*;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Default)]
pub(super) struct State {
    origin: String,
    context: Vec<&'static str>,
    focus: Focus,
    search: String,
    cursor: usize,
    searching: bool,
    offset: usize,
    footer_context: String,
}

fn split(text: &'static str) -> Vec<&'static str> {
    text.split("  ").collect()
}
fn truncate(s: &str, width: usize) -> String {
    let mut used = 0;
    s.chars()
        .take_while(|c| {
            used += c.width().unwrap_or(0);
            used <= width
        })
        .collect()
}
fn wrapped(s: &str, width: usize) -> Vec<String> {
    let options = textwrap::Options::new(width.max(1))
        .word_separator(textwrap::WordSeparator::AsciiSpace)
        .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
        .word_splitter(textwrap::WordSplitter::NoHyphenation);
    textwrap::wrap(s, &options)
        .into_iter()
        .map(|s| s.into_owned())
        .collect()
}
fn key_label(key: &str) -> String {
    if let Some(k) = key.strip_prefix('^') {
        return format!("Ctrl+{}", k.to_uppercase());
    }
    match key {
        "enter" => "Enter",
        "esc" => "Esc",
        "tab" => "Tab",
        "tab/shift+tab" => "Tab / Shift+Tab",
        "pgup/pgdown" => "PgUp / PgDn",
        "pgdn" => "PgDn",
        "home/end" => "Home / End",
        other => other,
    }
    .into()
}
#[derive(Default, Clone)]
struct Cell {
    action: String,
    key: String,
    key_width: usize,
}
#[derive(Default)]
struct Row {
    heading: String,
    cells: [Cell; 2],
}

impl Model {
    fn is_session_page(&self) -> bool {
        matches!(self.screen.as_str(), "activity" | "sessions" | "history")
    }
    fn local_hint(&self, binding: &str) -> String {
        binding
            .split_once(' ')
            .map(|(key, label)| format!("{key} {}", self.tr(label)))
            .unwrap_or_else(|| binding.to_owned())
    }
    fn help_binding(&self) -> &'static str {
        if self.focus != Focus::Normal
            || matches!(
                self.screen.as_str(),
                "compose" | "create" | "about" | "settings" | "sync"
            )
        {
            "^P Commands"
        } else {
            "? All keys"
        }
    }
    fn confirmation_scrolls(&self) -> bool {
        if self.focus != Focus::Confirm {
            return false;
        }
        let width = self.w.max(20).saturating_sub(4).min(62);
        let lines = wrapped(&self.confirmation().1, width - 4).len();
        let height = (self.h.max(8) - 2).min(lines + 7);
        let stacked = width - 4 < self.tr("Cancel").width() + self.tr("Confirm").width() + 10;
        let button = height.saturating_sub(2 + usize::from(stacked));
        let rows = button.saturating_sub(if height < 9 { 2 } else { 4 }).max(1);
        lines > rows
    }
    fn footer_bindings(&self) -> Vec<&'static str> {
        match self.focus {
            Focus::Name => return split("enter Save  esc Cancel"),
            Focus::Palette => return split("↑↓ Move  enter Select  esc Close"),
            Focus::Confirm => {
                return split(if self.confirmation_scrolls() {
                    "↑↓ Read  tab Choose  enter Accept  esc Cancel"
                } else {
                    "tab Choose  enter Accept  esc Cancel"
                });
            }
            _ => {}
        }
        let mut bindings = match self.screen.as_str() {
            "community" if self.bundle_log => {
                return split("esc Back  ↑↓ Scroll  pgup/pgdown Scroll");
            }
            "community" => {
                let mut b = split("↑↓ Move  space Toggle  enter Confirm  esc Back");
                if self
                    .bundle_job
                    .as_ref()
                    .is_some_and(|job| !job.output.is_empty())
                {
                    b.push("l Log");
                }
                return b;
            }
            "skills.sh" => split("esc Back  ↑↓ Move  enter Open / Submit"),
            "vibe" => split("enter Use skill  / Search  pgdn Preview  esc Back"),
            "compose" => split("tab Switch field  ^R Start  ^N Name  ^S Skill  esc Home"),
            "activity" => split(
                "enter Attach/Resume  f Session filter  ↑↓ Move  / Search  ^F Scope  ^U Clear  n/p Pages  N Rename  l Log  c Copy ID  s Sort  r Refresh  i Metadata  K Stop  X Stop all  D Clean finished  d Delete  pgup/pgdown Preview  esc Back",
            ),
            "sessions" => split(
                "enter Attach/Resume  ↑↓ Move  / Search  ^F Scope  ^U Clear  t History  N Rename  l Log  c Copy ID  s Sort  r Refresh  i Metadata  K Stop  X Stop all  D Clean finished  d Delete  pgup/pgdown Preview  esc Back",
            ),
            "history" => split(
                "enter Resume  ↑↓ Move  / Search  ^F Scope  ^U Clear  t Sessions  n/p Pages  N Rename  d Delete  r Refresh  i Metadata  pgup/pgdown Preview  esc Back",
            ),
            "settings" if self.settings_choice.is_some() => {
                split("enter Select  ↑↓ Move  esc Back  tab Next  r Reset Item  R Reset All")
            }
            "settings" => {
                split("enter Options  ↑↓ Move  esc Done  tab Next  r Reset Item  R Reset All")
            }
            "stats" => split("esc Back  r Refresh"),
            "about" => split("esc Back  c Copy URL  ↑↓ Scroll  pgup/pgdown Page  home/end Ends"),
            "create" if self.creator.raw() => split("esc Back  ^s Save  ^r Preview"),
            "create" if self.creator.stage() == 3 => split("esc Back  ^s Save  ^e JSON  ↑↓ Scroll"),
            "create" => split("esc Back  ^n Next  ^s Save  ^e JSON"),
            "create-preview" => split("esc Back to editor  ↑↓ Scroll"),
            "sync" => split("esc Back  enter Sync  r Sync again  i Set up CLI"),
            "help" => split("esc Back  / Search  ↑↓ Scroll  pgup/pgdown Page"),
            "log" => split("esc Back  pgup/pgdown Scroll"),
            "hub" if self.rows.is_empty() => split("enter Open  ↑↓ Move  q Quit"),
            _ => split("enter Open  ↑↓ Move  c Continue latest  q Quit"),
        };
        if self.is_session_page() && self.initial == self.screen {
            bindings.push("q Quit");
        }
        if self.w < 76
            && (self.is_session_page() || self.screen == "vibe" || self.screen == "skills.sh")
        {
            bindings.push("v Details");
        }
        if self.focus == Focus::Search && self.screen != "about" && self.screen != "help" {
            bindings = if self.is_session_page() {
                split("^U Clear  ^F Scope  enter Results  esc Done  tab Done")
            } else {
                split("Type to search  enter Results  esc Done")
            };
        }
        bindings.push("^P Commands");
        if self.help_binding() == "? All keys" {
            bindings.push("? All keys");
        }
        bindings
    }
    fn full_bindings(&self) -> Vec<&'static str> {
        match self.focus {
            Focus::Confirm => {
                let mut b = vec![];
                if self.confirmation_scrolls() {
                    b.extend(["↑↓/jk Read", "pgup/pgdown/space Page"]);
                }
                b.extend(split(
                    "tab/shift+tab Choose  ←→ Choose  enter Accept  esc/n Cancel  ^C Quit",
                ));
                return b;
            }
            Focus::Name => return split("enter Save  esc Cancel  ^C Quit"),
            Focus::Palette => return split("↑↓ Move  enter Select  esc/^P Close  ^C Quit"),
            _ => {}
        }
        let mut b = self.footer_bindings();
        match self.focus {
            Focus::Search if !self.is_session_page() => {
                b = split("enter Results  tab/esc Done  ^P Commands")
            }
            Focus::Search => {}
            Focus::Library => b = split("enter Submit  tab/esc Done  ^P Commands"),
            _ => match self.screen.as_str() {
                "hub" => b.extend(split("j/k Move  esc Quit  r Refresh")),
                "activity" | "sessions" | "history" => {
                    b.push("j/k Move");
                    if self.w < 76 {
                        b.push("→ Details");
                    }
                }
                "vibe" => {
                    b = split(
                        "enter/tab Use skill  ↑↓/jk Move  / Search  pgup/pgdown Preview  p Copy prompt  i Metadata  r Refresh  esc Back  ^P Commands  ? All keys",
                    );
                    if self.w < 76 {
                        b.push("v/→ Details");
                    }
                }
                "skills.sh" => {
                    b.extend(["j/k Move", "r Refresh"]);
                    if self.w < 76 {
                        b.push("→ Details");
                    }
                }
                "compose" => {
                    b = split(
                        "tab Switch field  ^R Start  ^N Name  ^S Skill  ^D Clear skill  shift+tab Previous field  esc Home  ^P Commands",
                    );
                    b.push(match self.compose_focus {
                        0 => "enter New line",
                        5 => "enter Start",
                        3 | 4 => "enter Open",
                        _ => "enter/space/←→ Change",
                    });
                    if self.compose_focus != 0 {
                        b.push("? All keys");
                    }
                }
                "settings" => {
                    b = split(if self.settings_choice.is_some() {
                        "↑↓ Move  enter/space Select  esc/← Back  tab/shift+tab Next  r Reset Item  R Reset All  ^P Commands  ? All keys"
                    } else {
                        "↑↓ Move  enter/→ Options  esc Done  tab/shift+tab Next  r Reset Item  R Reset All  ^P Commands  ? All keys"
                    })
                }
                "stats" => b.push("pgup/pgdown Scroll"),
                "about" => b.extend(["j/k Scroll", "? All keys"]),
                "sync" => b.extend(split(
                    "↑↓ Scroll  pgup/pgdown Page  home/end Ends  ? All keys",
                )),
                "community" => {
                    b = split(
                        "↑↓ Move  tab/shift+tab Move  home/end Ends  esc Back  ^P Commands  ? All keys",
                    );
                    if self.bundle_log {
                        b = split(
                            "↑↓ Scroll  pgup/pgdown Page  home/end Ends  esc/l Back  ^P Commands  ? All keys",
                        );
                    } else if self.bundle_state_error.is_none()
                        && self.bundle_job.as_ref().is_none_or(|job| !job.busy())
                    {
                        b.push(if self.cursor == 3 {
                            "enter/space Confirm"
                        } else {
                            "enter/space Toggle"
                        });
                    }
                    if !self.bundle_log
                        && self
                            .bundle_job
                            .as_ref()
                            .is_some_and(|job| !job.output.is_empty())
                    {
                        b.push("l Log");
                    }
                }
                "help" => {
                    b = split("esc Back  ↑↓ Scroll  pgup/pgdown Page  ^U Clear  ^P Commands");
                    if self.shortcuts.searching {
                        b.push("enter Results");
                    } else {
                        b.extend(split("/ Search  home/end Ends  ? Top"));
                    }
                }
                "create" if self.creator.raw() => {
                    b = split("^S Save  ^R Preview  esc Back  ^P Commands")
                }
                "create" => {
                    b = split("^S Save  ^E JSON  esc/^B Back  ^P Commands");
                    let stage = self.creator.stage();
                    if stage < 3 {
                        b.push("^N Next");
                    }
                    b.extend(split(match stage{0=>"tab/shift+tab Field",1=>"↑↓/jk Move  enter/space Toggle",2=>"tab/shift+tab Field  ^A Add step  ^D Remove step  ^←/^→ Switch step",_=>"↑↓/jk Scroll  ←→/hl Scroll  pgup/pgdown Page  space/f/b Page  u/d/^U/^D Half page"}));
                }
                "create-preview" => {
                    b = split("esc Back to editor  pgup/pgdown Scroll  ^P Commands  ? All keys")
                }
                _ => {}
            },
        }
        b.push("^C Quit");
        b
    }
    fn wrap_footer(&self, bindings: &[&str], width: usize) -> Vec<String> {
        let mut rows = vec![];
        let mut row = String::new();
        for binding in bindings {
            let hint = self.local_hint(binding);
            if !row.is_empty() && row.width() + 2 + hint.width() <= width {
                row.push_str("  ");
                row.push_str(&hint);
                continue;
            }
            if !row.is_empty() {
                rows.push(std::mem::take(&mut row));
            }
            let mut lines = wrapped(&hint, width);
            row = lines.pop().unwrap_or_default();
            rows.extend(lines);
        }
        if !row.is_empty() {
            rows.push(row);
        }
        rows
    }
    fn footer_layout(&self) -> (Vec<String>, usize) {
        let width = self.w.saturating_sub(4).max(16);
        let limit = if matches!(self.focus, Focus::Confirm | Focus::Name | Focus::Palette) {
            1
        } else {
            self.h.saturating_sub(15).max(1)
        };
        let b = self.full_bindings();
        let rows = self.wrap_footer(&b, width);
        if rows.len() <= limit {
            let count = rows.len();
            return (rows, count);
        }
        (self.wrap_footer(&b, width - "  F6 ›".width()), limit)
    }
    pub(super) fn next_footer_page(&mut self) {
        if self.prefs["shortcut_bar"] != "full" {
            return;
        }
        let (rows, visible) = self.footer_layout();
        if visible == 0 || rows.len() <= visible {
            return;
        }
        let context = rows.join("\n");
        if self.shortcuts.footer_context != context {
            self.shortcuts.footer_context = context;
            self.footer_page = 0;
        }
        self.footer_page = (self.footer_page + 1) % rows.len().div_ceil(visible);
    }
    pub(super) fn footer(&self) -> Vec<String> {
        if self.prefs["shortcut_bar"] == "off"
            || self.prefs["shortcut_bar"].is_null() && self.prefs["hide_shortcuts"] == true
        {
            return vec![];
        }
        if self.prefs["shortcut_bar"] == "full" {
            let (rows, visible) = self.footer_layout();
            if rows.len() <= visible {
                return rows;
            }
            let page = if self.shortcuts.footer_context == rows.join("\n") {
                self.footer_page.min((rows.len() - 1) / visible)
            } else {
                0
            };
            let mut result: Vec<_> = rows
                .into_iter()
                .skip(page * visible)
                .take(visible)
                .collect();
            result.resize(visible, String::new());
            result[visible - 1].push_str("  F6 ›");
            return result;
        }
        let width = self.w.saturating_sub(4).max(16);
        let bindings = self.footer_bindings();
        let mut help = self.help_binding();
        let primary = if matches!(self.focus, Focus::Confirm | Focus::Name | Focus::Palette) {
            help = "";
            bindings
        } else if self.screen == "help" {
            help = "esc Back";
            split("/ Search  ↑↓ Scroll")
        } else if self.focus == Focus::Search {
            help = "";
            split("enter Results  esc Done")
        } else if self.screen == "activity" {
            let hints = ["f Session filter", "N Rename", "K Stop", "X Stop all", help];
            let mut parts = hints.map(|hint| hint.split_once(' ').unwrap().0.to_string());
            let mut remaining = width.saturating_sub(
                2 * (parts.len() - 1) + parts.iter().map(|s| s.width()).sum::<usize>(),
            );
            for (i, hint) in hints.iter().enumerate() {
                let label = self.local_hint(hint);
                let extra = label.width() - parts[i].width();
                if extra <= remaining {
                    parts[i] = label;
                    remaining -= extra;
                }
            }
            let mut row = parts.join("  ");
            for hint in ["↑↓ Move", "/ Search", bindings[0]] {
                let label = self.local_hint(hint);
                let used = label.width() + 2;
                if used <= remaining {
                    row = format!("{label}  {row}");
                    remaining -= used;
                }
            }
            return vec![row];
        } else if self.is_session_page() {
            vec![bindings[0], "/ Search", "t Tabs"]
        } else if matches!(self.screen.as_str(), "compose" | "settings" | "about") {
            let mut row = String::new();
            for hint in bindings {
                let text = self.local_hint(hint);
                if row.width() + text.width() + usize::from(!row.is_empty()) * 2 <= width {
                    if !row.is_empty() {
                        row.push_str("  ");
                    }
                    row.push_str(&text);
                }
            }
            return vec![row];
        } else {
            bindings.into_iter().take(3).collect()
        };
        let mut row = self.local_hint(help);
        if row.width() > width {
            row = help.split_whitespace().next().unwrap_or("").into();
        }
        for binding in primary.into_iter().rev() {
            let hint = self.local_hint(binding);
            if row.is_empty() {
                row = hint;
            } else if hint.width() + 2 + row.width() <= width {
                row = format!("{hint}  {row}");
            } else if help.is_empty() {
                return vec![match self.focus {
                    Focus::Confirm if self.confirmation_scrolls() => format!(
                        "{} tab↵ esc",
                        truncate(&self.local_hint("↑↓ Read"), width.saturating_sub(9))
                    ),
                    Focus::Confirm => "tab  ↵  esc".into(),
                    Focus::Palette => "↑↓  ↵  esc".into(),
                    _ => "↵  esc".into(),
                }];
            }
        }
        vec![truncate(&row, width)]
    }
}

impl Model {
    pub(super) fn open_help(&mut self) {
        if self.screen == "help" {
            self.shortcuts.offset = 0;
            return;
        }
        let context = self.full_bindings();
        self.shortcuts = State {
            origin: std::mem::replace(&mut self.screen, "help".to_owned()),
            context,
            focus: std::mem::take(&mut self.focus),
            ..Default::default()
        };
    }
    fn help_columns(&self) -> (usize, usize, usize) {
        let w = self.w.max(20);
        let width = w.saturating_sub(4).min(108);
        (
            (w - width) / 2,
            width,
            self.footer_top().saturating_sub(5).max(1),
        )
    }
    fn shortcut_cells(&self, binding: &str, width: usize) -> Vec<Cell> {
        let Some((key, label)) = binding.split_once(' ') else {
            return vec![];
        };
        let key = key_label(key);
        let key_width = key.width().min((width / 2).saturating_sub(1)).max(1);
        let mut keys = vec![];
        let mut part = String::new();
        let mut n = 0;
        for c in key.chars() {
            let cw = c.width().unwrap_or(0);
            if n + cw > key_width && !part.is_empty() {
                keys.push(std::mem::take(&mut part));
                n = 0;
            }
            part.push(c);
            n += cw;
        }
        if !part.is_empty() {
            keys.push(part);
        }
        let actions = wrapped(self.tr(label), width.saturating_sub(key_width + 3).max(1));
        let mut cells = vec![Cell::default(); actions.len().max(keys.len())];
        for (cell, key) in cells.iter_mut().zip(keys) {
            cell.key = key;
            cell.key_width = key_width;
        }
        for (cell, action) in cells.iter_mut().zip(actions) {
            cell.action = action;
        }
        cells
    }
    fn help_rows(&self, width: usize) -> Vec<Row> {
        let text = self.shortcuts.search.to_lowercase();
        let words: Vec<_> = text.split_whitespace().collect();
        let mut groups = vec![("Current screen", self.shortcuts.context.clone())];
        for section in include_str!("shortcuts.txt").trim().split("\n\n") {
            let mut lines = section.lines();
            if let Some(title) = lines.next() {
                groups.push((title, lines.collect()));
            }
        }
        let mut rows = vec![];
        for (title, b) in groups {
            let matches: Vec<_> = b
                .into_iter()
                .filter(|binding| {
                    let Some((key, label)) = binding.split_once(' ') else {
                        return false;
                    };
                    let search = format!(
                        "{title} {} {key} {} {label} {}",
                        self.tr(title),
                        key_label(key),
                        self.tr(label)
                    )
                    .to_lowercase();
                    words.iter().all(|w| search.contains(w))
                })
                .collect();
            if matches.is_empty() {
                continue;
            }
            if !rows.is_empty() {
                rows.push(Row::default());
            }
            rows.push(Row {
                heading: self.tr(title).into(),
                ..Default::default()
            });
            let (cols, left) = if width >= 86 {
                ((width - 4) / 2, matches.len().div_ceil(2))
            } else {
                (width, matches.len())
            };
            for (i, binding) in matches[..left].iter().enumerate() {
                let a = self.shortcut_cells(binding, cols);
                let b = matches
                    .get(i + left)
                    .map(|s| self.shortcut_cells(s, cols))
                    .unwrap_or_default();
                let count = a.len().max(b.len());
                let mut a = a.into_iter();
                let mut b = b.into_iter();
                for _ in 0..count {
                    rows.push(Row {
                        cells: [a.next().unwrap_or_default(), b.next().unwrap_or_default()],
                        ..Default::default()
                    });
                }
            }
        }
        rows
    }
    fn help_limit(&self) -> usize {
        let (_, w, h) = self.help_columns();
        self.help_rows(w).len().saturating_sub(h)
    }
    pub(super) fn help_paste(&mut self, text: &str) {
        if !self.shortcuts.searching {
            return;
        }
        let state = &mut self.shortcuts;
        let mut chars: Vec<char> = state.search.chars().collect();
        let add: Vec<_> = text
            .chars()
            .filter_map(|c| {
                if matches!(c, '\n' | '\r' | '\t') {
                    Some(' ')
                } else if c.is_control() {
                    None
                } else {
                    Some(c)
                }
            })
            .take(120usize.saturating_sub(chars.len()))
            .collect();
        let at = state.cursor.min(chars.len());
        state.cursor = at + add.len();
        chars.splice(at..at, add);
        state.search = chars.into_iter().collect();
        state.offset = 0;
    }
    pub(super) fn help_key(&mut self, k: KeyEvent) -> Result<(), String> {
        let ctrl = k.modifiers.contains(M::CONTROL);
        let (_, _, height) = self.help_columns();
        match k.code {
            K::Esc => {
                let state = std::mem::take(&mut self.shortcuts);
                self.screen = if state.origin.is_empty() {
                    "hub".into()
                } else {
                    state.origin
                };
                self.focus = state.focus;
            }
            K::Enter => self.shortcuts.searching = false,
            K::Char('u') if ctrl => {
                self.shortcuts.search.clear();
                self.shortcuts.cursor = 0;
                self.shortcuts.offset = 0;
            }
            K::Up | K::PageUp => {
                let n = if k.code == K::Up { 1 } else { height };
                self.shortcuts.offset = self.shortcuts.offset.saturating_sub(n);
            }
            K::Down | K::PageDown => {
                let n = if k.code == K::Down { 1 } else { height };
                self.shortcuts.offset = (self.shortcuts.offset + n).min(self.help_limit());
            }
            _ if !self.shortcuts.searching => match k.code {
                K::Home | K::Char('?') => self.shortcuts.offset = 0,
                K::End => self.shortcuts.offset = self.help_limit(),
                K::Char('/') => self.shortcuts.searching = true,
                _ => {}
            },
            K::Char(c) if !ctrl && !k.modifiers.contains(M::ALT) => self.help_paste(&c.to_string()),
            _ => {
                let state = &mut self.shortcuts;
                let mut text: Vec<_> = state.search.chars().collect();
                let pos = state.cursor.min(text.len());
                match k.code {
                    K::Home | K::Char('a') if ctrl || k.code == K::Home => state.cursor = 0,
                    K::End | K::Char('e') if ctrl || k.code == K::End => state.cursor = text.len(),
                    K::Left | K::Char('b') if ctrl || k.code == K::Left => {
                        state.cursor = pos.saturating_sub(1)
                    }
                    K::Right | K::Char('f') if ctrl || k.code == K::Right => {
                        state.cursor = (pos + 1).min(text.len())
                    }
                    K::Backspace if pos > 0 => {
                        text.remove(pos - 1);
                        state.cursor = pos - 1;
                    }
                    K::Delete | K::Char('d')
                        if pos < text.len() && (ctrl || k.code == K::Delete) =>
                    {
                        text.remove(pos);
                    }
                    K::Char('k') if ctrl => text.truncate(pos),
                    K::Char('w') if ctrl => {
                        let mut start = pos;
                        while start > 0 && text[start - 1].is_whitespace() {
                            start -= 1;
                        }
                        while start > 0 && !text[start - 1].is_whitespace() {
                            start -= 1;
                        }
                        text.drain(start..pos);
                        state.cursor = start;
                    }
                    _ => {}
                }
                let updated: String = text.into_iter().collect();
                if updated != state.search {
                    state.search = updated;
                    state.offset = 0;
                }
            }
        }
        Ok(())
    }
    pub(super) fn help_mouse(&mut self, event: event::MouseEvent) -> bool {
        if self.screen != "help" {
            return false;
        }
        let (x, w, h) = self.help_columns();
        let col = usize::from(event.column);
        let y = usize::from(event.row);
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) if y == 3 && (x..x + w - 7).contains(&col) => {
                self.shortcuts.searching = true;
                true
            }
            MouseEventKind::Down(MouseButton::Left)
                if y == 3 && (x + w - 5..x + w).contains(&col) =>
            {
                let _ = self.help_key(KeyEvent::new(K::Esc, M::NONE));
                true
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                if (5..5 + h).contains(&y) && (x..x + w).contains(&col) =>
            {
                self.shortcuts.offset = if event.kind == MouseEventKind::ScrollUp {
                    self.shortcuts.offset.saturating_sub(3)
                } else {
                    (self.shortcuts.offset + 3).min(self.help_limit())
                };
                true
            }
            _ => false,
        }
    }
    pub(super) fn help_view(&self, f: &mut Frame) {
        let (x, w, h) = self.help_columns();
        let search_width = w - 7;
        let state = &self.shortcuts;
        let placeholder = self.tr("Search shortcuts…");
        let value = if state.search.is_empty() {
            if state.searching {
                placeholder.to_string()
            } else {
                format!("/ {placeholder}")
            }
        } else {
            state.search.clone()
        };
        let cursor = if state.search.is_empty() {
            0
        } else {
            state.cursor
        };
        let caret: usize = value.chars().take(cursor).filter_map(|c| c.width()).sum();
        let shift = if state.searching {
            caret.saturating_sub(search_width.saturating_sub(4).max(1))
        } else {
            0
        };
        let mut column = 0;
        let mut view = String::new();
        for c in value.chars() {
            let next = column + c.width().unwrap_or(0);
            if next > shift + search_width.saturating_sub(3).max(1) {
                break;
            }
            if column >= shift {
                view.push(c);
            }
            column = next;
        }
        f.fill(x, 3, search_width, 1, Panel);
        f.put(
            x + 1,
            3,
            &view,
            if state.search.is_empty() {
                PanelMuted
            } else {
                Panel
            },
        );
        if state.searching {
            let c = value.chars().nth(cursor).unwrap_or(' ');
            f.put(x + 1 + caret - shift, 3, &c.to_string(), Cursor);
        }
        let badge = f.panel_bold();
        f.put(x + w - 5, 3, " Esc ", badge);
        let rows = self.help_rows(w);
        if rows.is_empty() {
            f.text(
                Rect::new(x, 5, w, h),
                self.tr("No matching shortcuts"),
                0,
                Muted,
            );
            return;
        }
        let top = state.offset.min(rows.len().saturating_sub(h));
        let column = if w >= 86 { (w - 4) / 2 } else { w };
        for (i, row) in rows.iter().skip(top).take(h).enumerate() {
            let y = i + 5;
            if !row.heading.is_empty() {
                f.line(x, y, w, &row.heading, Accent);
                continue;
            }
            for (j, cell) in row.cells.iter().enumerate() {
                let x = x + j * (column + 4);
                if !cell.key.is_empty() {
                    let label = format!(
                        " {}{}",
                        cell.key,
                        " ".repeat(cell.key_width - cell.key.width() + 1)
                    );
                    f.put(x + column - cell.key_width - 2, y, &label, badge);
                }
                f.put(x, y, &cell.action, Base);
            }
        }
        f.scrollbar(x + w, 5, h, rows.len(), top);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_run_shows_field_switch_on_first_footer_page() {
        let mut model = Model::new(None, "compose");
        model.language = 0;
        for mode in ["standard", "full"] {
            model.prefs = serde_json::json!({"shortcut_bar": mode});
            for (w, h) in [(100, 30), (40, 24), (32, 12)] {
                (model.w, model.h) = (w, h);
                assert!(model.footer()[0].starts_with("tab Switch field"));
            }
        }
    }

    #[test]
    fn session_footer_sizes() {
        let mut model = Model::new(Some(env!("CARGO_MANIFEST_DIR")), "activity");
        model.language = 0;
        model.prefs = serde_json::json!({});
        model.w = 40;
        assert_eq!(model.footer(), ["f Session filter  N Rename  K  X  ?"]);
        model.prefs["shortcut_bar"] = "full".into();
        model.w = 20;
        model.h = 8;
        let first = model.footer();
        assert_eq!(first.len(), 1);
        assert!(first[0].ends_with("  F6 ›"));
        model.next_footer_page();
        assert_ne!(model.footer(), first);
    }
    #[test]
    fn contextual_help_keeps_search_and_position() {
        let mut model = Model::new(Some(env!("CARGO_MANIFEST_DIR")), "sessions");
        model.language = 0;
        model.focus = Focus::Search;
        model.filter = "old search".into();
        model.cursor = 2;
        model.open_help();
        model
            .help_key(KeyEvent::new(K::Char('/'), M::NONE))
            .unwrap();
        model.help_paste("copy prompt");
        let rows = model.help_rows(96);
        assert!(rows.iter().any(|r| r.heading == "Skill browser"));
        assert!(!rows.iter().any(|r| r.heading == "Navigation"));
        model.help_key(KeyEvent::new(K::Esc, M::NONE)).unwrap();
        assert_eq!(model.screen, "sessions");
        assert_eq!(model.filter, "old search");
        assert!(model.focus == Focus::Search);
        assert_eq!(model.cursor, 2);
    }

    // Check the Go reference screens, including the updated scrollbars for the longer help index.
    #[test]
    fn help_reference_cells() {
        use sha2::{Digest, Sha256};
        use std::fmt::Write;
        for (label, w, h, screen, lang, query, full, expected) in [
            (
                "wide",
                100,
                30,
                "hub",
                0,
                "",
                false,
                "2062d3c51413b13839c20e9232b8ff1c5a9807b62384ae28fcb14d7e5acfb117",
            ),
            (
                "narrow",
                40,
                24,
                "activity",
                0,
                "",
                false,
                "9f5587d67963356a2a9ca2293b596760d4cb7a88375c4cf08d6c3e1ccb1ee44d",
            ),
            (
                "filter",
                100,
                30,
                "vibe",
                0,
                "copy prompt",
                false,
                "df2ad47295e1298ed0d32805060fdb73edd8ab520d8876f137b6ee83240783ca",
            ),
            (
                "full",
                20,
                8,
                "sessions",
                0,
                "",
                true,
                "c24d2c944f0c11101369395809fc866910cc8a61a28bbcf616a8f158058c4255",
            ),
            (
                "ja",
                90,
                30,
                "hub",
                3,
                "名前を変更",
                false,
                "8c312a9cccfb30c406ae5f7c4b7aff8465b93342087bec8eb7e3eeb5f6b19bd8",
            ),
        ] {
            let mut m = Model::new(Some(env!("CARGO_MANIFEST_DIR")), "hub");
            m.w = w;
            m.h = h;
            m.language = lang;
            m.mono = false;
            m.prefs = serde_json::json!({"shortcut_bar":if full{"full"}else{"standard"}});
            m.theme = serde_json::json!({"mode":"dark","preset":"blue"});
            m.screen = screen.into();
            m.open_help();
            if !query.is_empty() {
                m.shortcuts.searching = true;
                m.help_paste(query);
            }
            let mut out = String::new();
            let f = m.view();
            for (y, row) in f.cells().iter().enumerate().skip(2) {
                for (x, (glyph, style)) in row.iter().enumerate() {
                    if *glyph == '\0' {
                        writeln!(&mut out, "{x},{y}  \x1b[0m").unwrap();
                    } else {
                        writeln!(&mut out, "{x},{y} {glyph} {style}").unwrap();
                    }
                }
            }
            assert_eq!(format!("{:x}", Sha256::digest(out)), expected, "{label}");
        }
    }
}
