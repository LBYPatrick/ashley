use super::frame::Rect;
use super::{
    activity::{history_row, session_row, task},
    *,
};
use crate::runtime::{history, sessions};
use chrono::{DateTime, Local};
use frame::Style::*;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) struct Layout {
    header: usize,
    search: usize,
    list: usize,
    bottom: usize,
    left: usize,
    right: usize,
    width: usize,
    detail_y: usize,
    pitch: usize,
}
impl Layout {
    pub(super) fn visible(&self) -> usize {
        (self.bottom.saturating_sub(self.list) / self.pitch).max(1)
    }
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn clipped(s: &str, w: usize, ellipsis: bool) -> String {
    if s.width() <= w {
        return s.into();
    }
    let mut result = String::new();
    let mut width = 0;
    let room = w.saturating_sub(usize::from(ellipsis));
    for ch in s.graphemes(true) {
        width += ch.width();
        if width > room {
            break;
        }
        result.push_str(ch)
    }
    if ellipsis && w > 0 {
        result.push('…')
    }
    result
}
fn cut(s: &str, left: usize, width: usize) -> String {
    let mut x = 0;
    let mut text = String::new();
    for g in s.graphemes(true) {
        let w = g.width();
        if x + w > left + width {
            break;
        }
        if x >= left {
            text.push_str(g)
        }
        x += w
    }
    text
}
fn directory(row: &Value, width: usize) -> String {
    let s = row["cwd"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| history_row(row)["cwd"].as_str())
        .filter(|v| !v.is_empty())
        .unwrap_or("Directory unavailable");
    if s.width() > width {
        format!(
            "…{}",
            cut(s, s.width() - width + 1, width.saturating_sub(1))
        )
    } else {
        s.into()
    }
}
fn elapsed(row: &Value) -> String {
    let s = sessions::Session {
        started_at: string(row, "started_at").into(),
        ..Default::default()
    };
    s.elapsed()
}
fn state(row: &Value, unified: bool) -> (&'static str, &'static str) {
    if session_row(row) {
        if row["running"].is_null() {
            return ("?", "Checking session status…");
        }
        if row["running"] == true {
            return ("●", "Running · Enter to attach");
        }
    }
    (
        "○",
        if unified && history_row(row)["id"].is_null() {
            "Finished"
        } else {
            "Finished · Enter to resume"
        },
    )
}
fn wrapped(text: &str, width: usize) -> Vec<std::borrow::Cow<'_, str>> {
    textwrap::wrap(
        text,
        textwrap::Options::new(width.max(1))
            .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
            .word_splitter(textwrap::WordSplitter::NoHyphenation),
    )
}
impl Model {
    pub(super) fn activity_layout(&self) -> Layout {
        let w = self.w.saturating_sub(4);
        let narrow = self.w < 76;
        let left = if narrow || self.full {
            w
        } else {
            (w * 42 / 100).clamp(34, 52).min(w / 2)
        };
        let short = self.h < 12;
        let bottom = self.footer_top().saturating_sub(2);
        let list = if short { 5 } else { 8 };
        let width = if narrow && self.compact {
            w
        } else if narrow || self.full {
            0
        } else {
            w.saturating_sub(left + 3)
        };
        Layout {
            header: if short { 2 } else { 3 },
            search: if short { 3 } else { 5 },
            list,
            bottom,
            left,
            right: if narrow { 2 } else { left + 5 },
            width,
            detail_y: if short {
                3
            } else if narrow {
                4
            } else {
                5
            },
            pitch: (if self.h >= 20 {
                3
            } else if self.h >= 13 {
                2
            } else {
                1
            })
            .min(bottom.saturating_sub(list).max(1)),
        }
    }
    fn scope(&self, left: usize) -> (usize, String, Option<usize>) {
        let s = self.tr(match (self.directory, left < 30) {
            (true, true) => "Dir",
            (true, false) => "Directory",
            (false, true) => "All",
            (false, false) => "All fields",
        });
        let label = format!("[{}]", clipped(s, (left / 2).min(16), true));
        let clear = (!self.filter.is_empty()).then_some(2 + left - 3);
        (
            clear
                .map_or(2 + left, |x| x - 1)
                .saturating_sub(label.width()),
            label,
            clear,
        )
    }
    fn activity_search(&self, f: &mut Frame, l: &Layout) {
        let (x, label, clear) = self.scope(l.left);
        let width = x.saturating_sub(3).max(1);
        f.fill(2, l.search, l.left, 1, Panel);
        let placeholder = if width < 21 {
            "Search…"
        } else if self.directory {
            "Search directory…"
        } else if self.screen == "history" {
            "Search history…"
        } else {
            "Search sessions…"
        };
        let empty = self.filter.is_empty();
        let text = if empty {
            self.tr(placeholder)
        } else {
            &self.filter
        };
        let focused = self.focus == Focus::Search;
        if width >= 4 {
            let caret = self.field_caret.index(&self.filter);
            let pos = self.filter[..caret].width();
            let shift = if focused {
                pos.saturating_sub(width.saturating_sub(4).max(1))
            } else {
                0
            };
            f.put(
                3,
                l.search,
                &cut(text, shift, width.saturating_sub(3).max(1)),
                if empty { PanelMuted } else { Panel },
            );
            if focused {
                let glyph = text
                    .get(caret..)
                    .and_then(|s| s.graphemes(true).next())
                    .unwrap_or(" ");
                f.put(3 + pos - shift, l.search, glyph, Cursor)
            }
        }
        f.put(x, l.search, &label, Panel);
        if let Some(pos) = clear {
            f.put(pos, l.search, "[x]", Panel)
        }
    }
    pub(super) fn activity_detail(&self) -> String {
        let Some(row) = self.rows.get(self.cursor) else {
            if self.screen == "activity" {
                return self.tr("Nothing here yet.").into();
            }
            if !self.filter.trim().is_empty() {
                return format!(
                    "{}\n\n{}",
                    self.tr("No results for %q")
                        .replace("%q", &format!("{:?}", self.filter)),
                    self.tr("Ctrl+U clears the search.")
                );
            }
            return match self.screen.as_str() {
                "sessions" => {
                    "No sessions found.\n\nStart one with: ash run --detached <skill> <question>"
                }
                _ if self.initial == "history" => {
                    "No invocation history yet.\n\nRun a skill with: ash run <skill> <question>"
                }
                _ => "No history yet.\n\nRun a skill with: ash run <skill> <question>",
            }
            .into();
        };
        let h = history_row(row);
        let label = crate::agents::label(if session_row(row) {
            string(row, "agent")
        } else {
            string(row, "agent_type")
        });
        let skill = string(row, "skill");
        let cwd = if string(row, "cwd").is_empty() {
            string(h, "cwd")
        } else {
            string(row, "cwd")
        };
        if self.screen == "history" {
            let ts = string(row, "timestamp");
            let time = DateTime::parse_from_rfc3339(ts)
                .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_else(|_| ts.chars().take(19).collect());
            let conversation = string(row, "agent_session_id");
            if !self.metadata {
                return format!(
                    "{}\n\n{label} · {skill}\n{time}\n\n{cwd}\n\n{}\n\n{}",
                    task(row),
                    self.tr(if conversation.is_empty() {
                        "No conversation ID saved. Enter can still attach a running session."
                    } else {
                        "Enter to resume this conversation"
                    }),
                    self.tr("I shows invocation details")
                );
            }
            let q = string(row, "question");
            let sid = string(row, "session_id");
            let detach = if row["detached"] == true {
                if sid.is_empty() {
                    "Yes".into()
                } else {
                    format!("Yes (session: {sid})")
                }
            } else {
                "No".into()
            };
            let db = history::path().unwrap_or_default();
            let size = db
                .metadata()
                .map(|m| format!("{:.1} KB", m.len() as f64 / 1024.0))
                .unwrap_or_else(|_| "0 B".into());
            return format!(
                "Invocation #{}\n\nTime:       {time} UTC\nSkill:      {skill}\nAgent:      {label}\nQuestion:   {}\nDirectory:  {cwd}\nPermission: {}\nDetached:   {detach}\nConversation: {}\n\nEnter to attach or resume\n\nDatabase: {} ({size})",
                row["id"],
                if q.is_empty() { "(none)" } else { q },
                string(row, "permission"),
                if conversation.is_empty() {
                    "Unavailable (running sessions can still attach)"
                } else {
                    conversation
                },
                db.display()
            );
        }
        if self.screen == "sessions" && self.metadata {
            let q = string(row, "question");
            let started = string(row, "started_at")
                .chars()
                .take(19)
                .collect::<String>()
                .replace('T', " ");
            let backend = if row["backend"] == "zellij" {
                format!("Zellij:     {}", string(row, "zellij_session"))
            } else {
                format!("tmux:       {}", string(row, "tmux_session"))
            };
            return format!(
                "Session {}\n\nStatus:     {}\nSkill:      {skill}\nQuestion:   {}\nStarted:    {started} UTC\nElapsed:    {}\nDirectory:  {cwd}\nAgent:      {label}\nPermission: {}\n{backend}\nLog:        {}\n\nEnter attaches or resumes · L opens the log",
                string(row, "id"),
                match row["running"].as_bool() {
                    Some(true) => "RUNNING",
                    Some(false) => "EXITED",
                    None => "CHECKING",
                },
                if q.is_empty() { "(no question)" } else { q },
                elapsed(row),
                string(row, "permission_mode"),
                string(row, "log_file")
            );
        }
        let mut detail = format!(
            "{}\n\n{}\n{label} · {skill}\n\n{cwd}",
            task(row),
            self.tr(state(row, self.screen == "activity").1)
        );
        if self.screen == "sessions" {
            detail += &format!(
                "\n\n{}",
                self.tr("L opens the log · I shows session details")
            )
        } else if self.metadata {
            let id = if session_row(row) {
                string(row, "id")
            } else {
                string(row, "session_id")
            };
            let hist = h["id"]
                .as_i64()
                .map_or_else(|| "—".into(), |id| format!("#{id}"));
            detail += &format!(
                "\n\n{}: {id}\n{}: {hist}\n{}",
                self.tr("Session ID"),
                self.tr("History"),
                stamp(row)
            );
            let conv = string(h, "agent_session_id");
            if !conv.is_empty() {
                detail += &format!("\n{}: {conv}", self.tr("Conversation ID"))
            }
        }
        detail
    }
    fn panels(&self, l: &Layout, text: &str) -> (usize, usize) {
        let h = l.bottom.saturating_sub(l.detail_y).max(1);
        let height = if self.rows.get(self.cursor).is_some_and(session_row)
            || self.screen == "sessions" && !self.session_log.is_empty()
        {
            wrapped(text, l.width)
                .len()
                .min(h.saturating_sub((h / 2).clamp(7, 12)).max(1))
        } else {
            h
        };
        (height, l.detail_y + height + 1)
    }
    pub(super) fn activity_view(&self, f: &mut Frame) {
        let l = self.activity_layout();
        if !self.compact {
            if self.screen == "activity" {
                f.section(
                    2,
                    l.header,
                    l.left,
                    self.tr(
                        ["Activity", "Running sessions", "Finished sessions"][self.activity_filter]
                    ),
                )
            } else {
                let narrow = l.left < 23;
                let step = if narrow { 7 } else { 12 };
                for (i, (s, title)) in [
                    ("sessions", if narrow { "Sess" } else { "Sessions" }),
                    ("history", if narrow { "Hist" } else { "History" }),
                ]
                .iter()
                .enumerate()
                {
                    f.put(
                        2 + i * step,
                        l.header,
                        &format!(" {} ", clipped(self.tr(title), step - 2, false)),
                        if self.screen == *s { Selected } else { Muted },
                    )
                }
            }
            self.activity_search(f, &l);
            if self.screen != "history" && self.h >= 12 && l.left >= 30 {
                f.put(
                    2 + l.left - 9,
                    l.header,
                    &format!(" {} ", clipped(self.tr("Actions"), 7, true)),
                    Panel,
                )
            }
            if self.h >= 12 {
                let n = if self.screen == "history" {
                    self.activity_state.total
                } else {
                    self.rows.len()
                };
                let mut summary = format!(
                    "{n} {}",
                    self.tr(if self.screen == "sessions" {
                        if n == 1 { "session" } else { "sessions" }
                    } else if n == 1 {
                        "entry"
                    } else {
                        "entries"
                    })
                );
                if self.screen == "activity" && self.activity_filter == 0 && n > 0 {
                    let legend = format!("● {}   ○ {}", self.tr("Running"), self.tr("Finished"));
                    if legend.width() <= l.left {
                        summary = legend
                    }
                }
                f.line(2, l.list - 1, l.left, &summary, Muted)
            }
            let first = (self.cursor + 1).saturating_sub(l.visible());
            for (i, row) in self.rows.iter().enumerate().skip(first).take(l.visible()) {
                let selected = i == self.cursor;
                let y = l.list + (i - first) * l.pitch;
                let style = if selected { Selected } else { Base };
                let secondary = if selected { f.selected_plain() } else { Muted };
                let marker = if selected { "› " } else { "  " };
                let when = if session_row(row) {
                    elapsed(row)
                } else {
                    DateTime::parse_from_rfc3339(stamp(row))
                        .map(|t| {
                            if self.screen == "activity" {
                                t.with_timezone(&Local).format("%b %-d").to_string()
                            } else {
                                t.format("%b %-d").to_string()
                            }
                        })
                        .unwrap_or_default()
                };
                let suffix = if l.left >= 12 && !when.is_empty() {
                    format!(" {when}")
                } else {
                    String::new()
                };
                let width = l.left.saturating_sub(suffix.width()).max(4);
                let prefix = if self.screen == "history" {
                    String::new()
                } else {
                    format!("{} ", state(row, self.screen == "activity").0)
                };
                f.fill(2, y, width, 1, style);
                f.line(
                    2,
                    y,
                    width,
                    &format!("{marker}{prefix}{}", task(row)),
                    style,
                );
                f.put(2 + width, y, &suffix, secondary);
                if l.pitch > 1 {
                    let w = l.left.saturating_sub(4).max(1);
                    f.fill(2, y + 1, l.left, 1, secondary);
                    f.put(6, y + 1, &directory(row, w), secondary)
                }
            }
            if self.rows.is_empty() {
                let (a, b) = if self.filter.trim().is_empty() {
                    ("Nothing here yet.", "Ctrl+2 starts a new conversation.")
                } else {
                    ("No matching results.", "Ctrl+U clears the search.")
                };
                f.text(
                    Rect::new(
                        2,
                        l.list,
                        l.left,
                        l.bottom.saturating_sub(l.list).clamp(1, 4),
                    ),
                    &format!("{}\n{}", self.tr(a), self.tr(b)),
                    0,
                    Muted,
                );
            }
            if self.h >= 12 && l.bottom > l.list {
                if self.rows.len() > l.visible() {
                    f.put(
                        2,
                        l.bottom,
                        &format!("{} of {}", self.cursor + 1, self.rows.len()),
                        Muted,
                    )
                }
                if self.screen == "history" {
                    let pages = self.activity_state.total.div_ceil(50).max(1);
                    let fmt = self.tr(if pages == 1 {
                        "Page %d/%d"
                    } else {
                        "Page %d/%d · n Next · p Previous"
                    });
                    let line = fmt
                        .replacen("%d", &(self.activity_state.offset / 50 + 1).to_string(), 1)
                        .replacen("%d", &pages.to_string(), 1);
                    f.line(2, l.bottom, l.left, &line, Muted)
                }
            }
        }
        if l.width == 0 || self.full {
            return;
        }
        f.section(l.right, l.header, l.width, self.tr("DETAILS"));
        if !self.compact {
            for y in 3..l.bottom {
                f.put(l.right - 2, y, "│", Border)
            }
        }
        let text = self.activity_detail();
        let (height, log_y) = self.panels(&l, &text);
        let lines = wrapped(&text, l.width);
        let offset = self.scroll.min(lines.len().saturating_sub(height));
        for (i, line) in lines.iter().enumerate().skip(offset).take(height) {
            f.line(
                l.right,
                l.detail_y + i - offset,
                l.width,
                line,
                if i == 0 { Bold } else { Base },
            )
        }
        f.scrollbar(l.right + l.width, l.detail_y, height, lines.len(), offset);
        if self.rows.get(self.cursor).is_some_and(session_row)
            || self.screen == "sessions" && !self.session_log.is_empty()
        {
            if log_y < l.bottom {
                f.put(l.right, log_y, &"─".repeat(l.width), Border)
            }
            if log_y + 1 < l.bottom {
                f.line(
                    l.right,
                    log_y + 1,
                    l.width,
                    self.tr("Recent output · l opens full log"),
                    Muted,
                )
            }
            let h = l.bottom.saturating_sub(log_y + 3);
            let lines = wrapped(&self.session_log, l.width);
            for (i, line) in lines
                .iter()
                .skip(self.log_scroll.min(lines.len().saturating_sub(h)))
                .take(h)
                .enumerate()
            {
                f.line(l.right, log_y + 3 + i, l.width, line, Base)
            }
        }
    }
    pub(super) fn activity_mouse(
        &mut self,
        k: MouseEventKind,
        x: usize,
        y: usize,
    ) -> std::result::Result<bool, String> {
        let l = self.activity_layout();
        if y <= 1 || !matches!(self.focus, Focus::Normal | Focus::Search) {
            return Ok(false);
        }
        let left = 2..2 + l.left;
        match k {
            MouseEventKind::Down(MouseButton::Left) if !self.compact && left.contains(&x) => {
                if y == l.search {
                    let (sx, label, clear) = self.scope(l.left);
                    if (sx..sx + label.width()).contains(&x) {
                        self.directory = !self.directory;
                        self.refresh()
                    } else if clear.is_some_and(|c| x >= c) {
                        self.filter.clear();
                        self.refresh()
                    } else {
                        self.focus = Focus::Search;
                        self.field_caret.end()
                    }
                } else if y == l.header {
                    if self.screen != "history"
                        && self.h >= 12
                        && l.left >= 30
                        && x >= 2 + l.left - 9
                    {
                        self.activity_state.actions = true;
                        self.input.clear();
                        self.palette_cursor = 0;
                        self.focus = Focus::Palette
                    } else if self.screen != "activity" {
                        let step = if l.left < 23 { 7 } else { 12 };
                        if x < 2 + step {
                            self.open("sessions")
                        } else if x < 2 + 2 * step {
                            self.open("history")
                        }
                    }
                } else if y >= l.list && y < l.bottom {
                    let i = (self.cursor + 1).saturating_sub(l.visible()) + (y - l.list) / l.pitch;
                    if i < self.count() {
                        self.cursor = i;
                        self.focus = Focus::Normal;
                        self.scroll = 0;
                    }
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                let down = k == MouseEventKind::ScrollDown;
                let shift = |a: usize, n: usize| {
                    if down {
                        a.saturating_add(n)
                    } else {
                        a.saturating_sub(n)
                    }
                };
                let log = self.panels(&l, &self.activity_detail()).1;
                if l.width > 0 && x >= l.right {
                    if y >= log
                        && (self.screen == "sessions"
                            || self.rows.get(self.cursor).is_some_and(session_row))
                    {
                        self.log_scroll = shift(self.log_scroll, 3).min(
                            wrapped(&self.session_log, l.width)
                                .len()
                                .saturating_sub(l.bottom.saturating_sub(log + 3)),
                        )
                    } else {
                        self.scroll = shift(self.scroll, 3)
                    }
                } else {
                    self.cursor = shift(self.cursor, 1).min(self.count().saturating_sub(1));
                    self.scroll = 0
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

pub(super) struct ConfirmLayout {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    body_y: usize,
    body_h: usize,
    buttons: [(usize, usize, String); 2],
    max_scroll: usize,
}
impl Model {
    fn confirm_layout(&self, body: &str) -> ConfirmLayout {
        let w = self.w.saturating_sub(4).min(62);
        let lines = wrapped(body, w.saturating_sub(4)).len();
        let h = self.h.saturating_sub(2).min(lines + 7);
        let (x, y) = ((self.w - w) / 2, (self.h - h) / 2);
        let labels = [self.tr("Cancel"), self.tr("Confirm")];
        let stacked = w.saturating_sub(4) < labels.iter().map(|s| s.width()).sum::<usize>() + 10;
        let (mut bx, mut by) = (x + 2, y + h - 2 - usize::from(stacked));
        let buttons = std::array::from_fn(|i| {
            let caption = clipped(labels[i], w.saturating_sub(8), true);
            let width = caption.width() + 4;
            let text = if (i == 1) == self.accept {
                format!("> {caption} <")
            } else {
                format!("[ {caption} ]")
            };
            let result = (bx, by, text);
            if stacked {
                by += 1
            } else {
                bx += width + 2
            }
            result
        });
        let body_y = y + if h < 9 { 2 } else { 3 };
        let body_h = buttons[0]
            .1
            .saturating_sub(body_y + usize::from(h >= 9))
            .max(1);
        ConfirmLayout {
            x,
            y,
            w,
            h,
            body_y,
            body_h,
            buttons,
            max_scroll: lines.saturating_sub(body_h),
        }
    }
    pub(super) fn confirm_view(&self, f: &mut Frame) {
        let (title, body) = self.confirmation();
        let l = self.confirm_layout(&body);
        let text = f.dialog_style(false);
        let bold = f.dialog_style(true);
        f.fill(l.x, l.y, l.w, l.h, text);
        f.box_at(l.x, l.y, l.w, l.h, text);
        f.line(l.x + 2, l.y + 1, l.w.saturating_sub(4), &title, bold);
        let pos = self.confirm_scroll.min(l.max_scroll);
        let w = l.w.saturating_sub(4);
        for (i, line) in wrapped(&body, w)
            .iter()
            .skip(pos)
            .take(l.body_h)
            .enumerate()
        {
            f.put(l.x + 2, l.body_y + i, line, text)
        }
        if l.max_scroll > 0 {
            f.put(
                l.x + 2 + w,
                l.body_y,
                if pos == 0 {
                    "↓"
                } else if pos == l.max_scroll {
                    "↑"
                } else {
                    "↕"
                },
                text,
            )
        }
        for (i, (x, y, s)) in l.buttons.into_iter().enumerate() {
            let style = if (i == 1) == self.accept {
                f.dialog_focus()
            } else {
                text
            };
            f.put(x, y, &s, style)
        }
    }
    pub(super) fn confirm_mouse(
        &mut self,
        k: MouseEventKind,
        x: usize,
        y: usize,
    ) -> std::result::Result<(), String> {
        let (_, body) = self.confirmation();
        let l = self.confirm_layout(&body);
        if (l.x..l.x + l.w).contains(&x) && (l.y..l.y + l.h).contains(&y) {
            match k {
                MouseEventKind::ScrollUp => {
                    self.confirm_scroll = self.confirm_scroll.min(l.max_scroll).saturating_sub(3)
                }
                MouseEventKind::ScrollDown => {
                    self.confirm_scroll = (self.confirm_scroll + 3).min(l.max_scroll)
                }
                MouseEventKind::Down(MouseButton::Left) => {
                    for (i, (bx, by, s)) in l.buttons.into_iter().enumerate() {
                        if y == by && (bx..bx + s.width()).contains(&x) {
                            self.accept = i == 1;
                            return self.confirm_key(KeyEvent::from(K::Enter));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub(super) fn scroll_confirm(&mut self, delta: isize, page: bool) {
        let (_, body) = self.confirmation();
        let l = self.confirm_layout(&body);
        let d = if page {
            delta * l.body_h as isize
        } else {
            delta
        };
        self.confirm_scroll = self
            .confirm_scroll
            .min(l.max_scroll)
            .saturating_add_signed(d)
            .min(l.max_scroll)
    }
}

impl Model {
    fn palette_rect(&self) -> (usize, usize, usize) {
        let mut w = self.w.saturating_sub(6).clamp(12, 76);
        let mut h = self.h.saturating_sub(4).clamp(6, 18);
        if self.activity_state.actions {
            w = w.min(54);
            h = h.min(9)
        }
        ((self.w - w) / 2, w, h)
    }
    pub(super) fn session_palette(&self, f: &mut Frame) {
        let (x, w, h) = self.palette_rect();
        let body = f.dialog_style(false);
        let bold = f.dialog_style(true);
        let active = f.dialog_focus();
        f.fill(x, 2, w, h, body);
        f.box_at(x, 2, w, h, body);
        f.fill(x + 2, 3, w - 4, 3, body);
        f.put(x + 2, 5, &"─".repeat(w - 4), bold);
        let text = if self.input.is_empty() {
            self.tr("Session actions…")
        } else {
            &self.input
        };
        let caret = self.field_caret.index(&self.input);
        let col = self.input[..caret].width();
        let shift = col.saturating_sub(w.saturating_sub(10).max(1));
        f.put(
            x + 5,
            4,
            &cut(text, shift, w.saturating_sub(9).max(1)),
            body,
        );
        let glyph = text[caret..].graphemes(true).next().unwrap_or(" ");
        let cursor = f.dialog_cursor();
        f.put(x + 5 + col - shift, 4, glyph, cursor);
        let items = self.palette();
        let visible = h.saturating_sub(7).max(1);
        let start = (self.palette_cursor + 1).saturating_sub(visible);
        for (i, idx) in items.iter().enumerate().skip(start).take(visible) {
            let selected = self.palette_cursor == i;
            let style = if selected { active } else { body };
            let y = 7 + i - start;
            f.fill(x + 3, y, w - 6, 1, style);
            let text = format!(
                "{}{}",
                if selected { "› " } else { "  " },
                self.tr(PALETTE[*idx].0)
            );
            f.put(x + 3, y, &clipped(&text, w - 6, false), style);
        }
        if let Some(idx) = items.get(self.palette_cursor) {
            f.line(x + 3, h, w - 6, self.tr(PALETTE[*idx].1), body)
        } else {
            f.put(x + 3, 7, self.tr("No matching commands"), body)
        }
    }
    pub(super) fn palette_mouse(
        &mut self,
        k: MouseEventKind,
        x: usize,
        y: usize,
    ) -> std::result::Result<(), String> {
        let click = k == MouseEventKind::Down(MouseButton::Left);
        if click
            && y == 0
            && x >= self.w.saturating_sub(15).max(2)
            && (self.screen != "help" || self.w >= 64)
        {
            self.activity_state.actions = false;
            self.input.clear();
            self.palette_cursor = 0;
            return Ok(());
        }
        let (left, w, h) = self.palette_rect();
        let count = self.palette().len();
        let visible = h.saturating_sub(7).max(1);
        let start = (self.palette_cursor + 1).saturating_sub(visible);
        match k {
            MouseEventKind::ScrollUp => self.palette_cursor = self.palette_cursor.saturating_sub(1),
            MouseEventKind::ScrollDown => {
                self.palette_cursor = (self.palette_cursor + 1).min(count.saturating_sub(1))
            }
            MouseEventKind::Down(MouseButton::Left)
                if (left + 2..left + w - 2).contains(&x) && (7..7 + visible).contains(&y) =>
            {
                let index = start + y - 7;
                if index < count {
                    self.palette_cursor = index;
                    return self.key(KeyEvent::from(K::Enter));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::parity::{Reference, ansi};
    use serde_json::json;
    #[test]
    fn populated_activity_matches_go_terminal_cells() {
        let reference: Reference =
            serde_json::from_str(include_str!("testdata/go-activity.json")).unwrap();
        let styles: Vec<_> = reference.styles.iter().map(ansi).collect();
        let mut failures = Vec::new();
        for (scene, rows) in reference.screens {
            let compact = scene.ends_with("compact");
            let tiny = matches!(scene.as_str(), "tiny" | "confirm-small");
            let screen = if scene.starts_with("history") {
                "history"
            } else if scene == "sessions" {
                "sessions"
            } else {
                "activity"
            };
            let mut m = Model::new(Some(env!("CARGO_MANIFEST_DIR")), screen);
            m.w = if tiny {
                20
            } else if compact {
                40
            } else {
                100
            };
            m.h = if tiny {
                8
            } else if compact {
                24
            } else {
                30
            };
            m.first_run = false;
            m.agent = 0;
            m.mode = 0;
            m.language = 0;
            m.mono = true;
            m.theme = json!({"mode":"dark","preset":"blue"});
            m.prefs = json!({});
            m.activity_filter = 0;
            let hist = json!({"id":7,"skill":"debug","question":"Fix the command behavior","timestamp":"2025-02-03T14:30:00Z","cwd":"/workspace/tools","agent_type":"grok","session_id":"earlier","agent_session_id":"assistant123"});
            let session = json!({"name":"Review billing changes","id":"42bdd","skill":"feat","question":"Task","cwd":"/workspace/billing","agent":"codex","tmux_session":"ashley-42bdd","log_file":"/tmp/run.log","started_at":"unknown","running":true,"history":{"id":8,"skill":"feat","session_id":"42bdd","agent_type":"codex","agent_session_id":"inv123"}});
            m.session_log = "First line\nSecond line".into();
            m.session_log_id = "42bdd".into();
            m.compact = scene == "activity-compact";
            m.metadata = scene == "activity-meta";
            m.rows = match screen {
                "sessions" => vec![session],
                "history" => vec![hist],
                _ => vec![session, hist],
            };
            m.activity_state.total = 1;
            if scene == "activity-search" {
                m.focus = Focus::Search;
                m.filter = "billing".into();
                m.rows.truncate(1)
            }
            if scene.starts_with("confirm-") {
                m.focus = Focus::Confirm;
                m.pending = Some("X".into());
                if tiny {
                    m.accept = true;
                    m.confirm_scroll = 1;
                }
            }
            if scene.starts_with("actions") {
                m.focus = Focus::Palette;
                m.activity_state.actions = true;
                if scene == "actions-filter" {
                    m.input = "clean".into()
                }
            }
            let f = m.view();
            let got = f.cells();
            let mut diffs = Vec::new();
            let mut n = 0;
            for (y, row) in rows.into_iter().enumerate() {
                let mut x = 0;
                for (style, text) in row {
                    for ch in text.chars() {
                        let actual = got[y][x];
                        if actual != (ch, styles[style].as_str()) {
                            n += 1;
                            if diffs.len() < 8 {
                                diffs.push(format!(
                                    "({x},{y}) {:?} != {:?}",
                                    actual,
                                    (ch, &styles[style])
                                ));
                            }
                        }
                        x += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0)
                    }
                }
            }
            if n > 0 {
                failures.push(format!("{scene}: {n} cells\n{}", diffs.join("\n")))
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"))
    }
}
