use super::frame::Rect;
use super::*;
use frame::Style::*;
use unicode_width::UnicodeWidthStr;
impl Model {
    fn nav(&self) -> Vec<(usize, usize, String, &'static str)> {
        let mut items = vec![];
        let mut x = 2;
        for (i, (key, label)) in NAV.iter().enumerate() {
            let s = if self.w < 32 {
                format!("{}", i + 1)
            } else if self.w < 76 {
                format!("^{}", i + 1)
            } else {
                format!("^{} {}", i + 1, self.tr(label))
            };
            let w = if self.w < 32 { 2 } else { s.width() + 2 };
            if x + w >= self.w {
                break;
            }
            items.push((x, w, s, *key));
            x += w + usize::from(self.w >= 32);
        }
        items
    }
    fn home_y(&self, i: usize) -> usize {
        let gap = if self.footer_top() + 1 >= 28 { 3 } else { 2 };
        if i < 2 { 8 + i * gap } else { 8 + 2 * gap + i }
    }
    fn home_control(&self, i: usize) -> (usize, usize, usize, usize) {
        let width = self.w - 4;
        let left = if self.w >= 90 { (width - 6) / 2 } else { width };
        let pos = |i| {
            if i < 8 {
                self.home_y(i)
            } else {
                self.home_y(7) + 3 + 2 * (i - 8)
            }
        };
        if i >= 8 && self.w >= 90 {
            return (left + 8, 8 + (i - 8) * 3, width - left - 6, 2);
        }
        let off = if self.w < 90 || self.cursor < 8 {
            pos(self.cursor).saturating_sub(self.footer_top().saturating_sub(3))
        } else {
            0
        };
        (2, pos(i).saturating_sub(off), left, 1)
    }
    fn home(&self, f: &mut Frame) {
        let w = f.w - 4;
        let left = if f.w >= 90 { (w - 6) / 2 } else { w };
        let rx = left + 8;
        let rw = f.w.saturating_sub(rx + 2);
        f.line(2, 3, w, self.tr("What would you like to work on?"), Bold);
        f.line(
            2,
            4,
            w,
            self.tr(if self.first_run {
                "Welcome to Ashley. Choose New run to get started."
            } else {
                "Start something new, or pick up where you left off."
            }),
            Muted,
        );
        f.section(2, 6, left, self.tr("01  WORKSPACE"));
        for (i, (_, name, desc)) in HOME.iter().enumerate() {
            let (_, y, _, _) = self.home_control(i);
            if y < 6 || y >= f.h - 2 {
                continue;
            }
            if i == 2 {
                f.section(2, y - 1, left, self.tr("03  YOUR TOOLS"))
            }
            self.row(f, 2, y, left, self.tr(name), i == self.cursor);
            if i < 2 && self.h >= 28 {
                f.line(4, y + 1, left - 2, self.tr(desc), Muted)
            }
        }
        if f.w >= 90 {
            f.section(rx, 6, rw, self.tr("02  RECENT CONVERSATIONS"));
            if self.rows.is_empty() {
                f.text(
                    Rect::new(rx, 8, rw, 4),
                    self.tr("Start a run to see it here or in Activity."),
                    0,
                    Muted,
                )
            }
            if f.h >= 28 {
                f.line(
                    rx,
                    f.h - 4,
                    rw,
                    &format!("{} · Ctrl+5 to change defaults", AGENTS[self.agent].1),
                    Muted,
                )
            }
        }
        for (i, v) in self.rows.iter().enumerate() {
            let (x, y, w, _) = self.home_control(i + 8);
            if y < 6 || y >= f.h.saturating_sub(2) {
                continue;
            }
            self.row(f, x, y, w, title(v), self.cursor == i + 8);
            if f.w >= 90 {
                f.line(
                    x + 2,
                    y + 1,
                    w.saturating_sub(2),
                    &format!("{} · {}", v["skill"].as_str().unwrap_or(""), label(v)),
                    Muted,
                )
            }
        }
    }
    fn row(&self, f: &mut Frame, x: usize, y: usize, w: usize, text: &str, on: bool) {
        let st = if on { Selected } else { Base };
        f.fill(x, y, w, 1, st);
        f.line(
            x,
            y,
            w,
            &format!("{} {text}", if on { "›" } else { " " }),
            st,
        )
    }
    fn compose(&self, f: &mut Frame) {
        let w = f.w - 4;
        f.section(2, 3, w, self.tr("Start a new conversation"));
        f.line(2, 4, w, &self.cwd, Muted);
        f.line(
            2,
            5,
            w,
            &format!(
                "{}  {}   ^N edit",
                self.tr("Name"),
                if self.name.is_empty() {
                    self.tr("Untitled")
                } else {
                    &self.name
                }
            ),
            Muted,
        );
        let skill = if self.skill == "raw" {
            self.tr("No skill · a direct conversation").into()
        } else {
            format!("a-{}", self.skill)
        };
        f.line(
            2,
            6,
            w,
            &format!("{}  {skill}   ^S choose · ^D clear", self.tr("Skill")),
            Accent,
        );
        let h = f.h.saturating_sub(18).clamp(3, 10);
        f.box_at(
            2,
            8,
            w,
            h,
            if self.compose_focus == 0 {
                Accent
            } else {
                Border
            },
        );
        f.fill(4, 9, w - 4, h - 2, Terminal);
        if !self.draft.is_empty() {
            f.fill(4, 9, w - 4, h - 2, Panel);
        }
        for y in 9..(9 + h - 2) {
            f.put(4, y, " ", Panel)
        }
        if self.draft.is_empty() {
            let placeholder = self.tr("Describe what you want to build, fix, or understand…");
            if placeholder.width() > w - 4 {
                let n = textwrap::wrap(placeholder, w - 4).len().min(h - 2);
                f.fill(4, 9, w - 4, n, PanelMuted)
            }
            f.text(Rect::new(4, 9, w - 4, h - 2), placeholder, 0, PanelMuted);
            if self.compose_focus == 0 {
                f.put(
                    4,
                    9,
                    &placeholder.chars().next().unwrap_or(' ').to_string(),
                    Cursor,
                )
            }
        } else {
            f.editor(
                Rect::new(4, 9, w - 4, h - 2),
                &self.draft,
                self.caret.index(&self.draft),
                self.compose_focus == 0,
                false,
            )
        }
        let y = 9 + h;
        for (i, text) in [
            format!("{}  {}", self.tr("Agent"), AGENTS[self.agent].1),
            format!(
                "{}  {}",
                self.tr("Permissions"),
                self.tr(PERMISSIONS[self.mode].1)
            ),
        ]
        .iter()
        .enumerate()
        {
            f.line(
                2,
                y + i,
                w,
                &format!(
                    "{} {text}",
                    if self.compose_focus == i + 1 {
                        "›"
                    } else {
                        " "
                    }
                ),
                if self.compose_focus == i + 1 {
                    Selected
                } else {
                    Base
                },
            )
        }
        f.line(4, y + 3, w - 2, self.tr(PERMISSIONS[self.mode].2), Muted);
        f.line(
            2,
            y + 5,
            w,
            &format!(" {}  ^R ", self.tr("Start conversation")),
            if self.compose_focus == 3 {
                Selected
            } else {
                Accent
            },
        );
        if w > 65 {
            f.put(
                32,
                y + 5,
                &format!(
                    "{} · {}",
                    AGENTS[self.agent].1,
                    self.tr(PERMISSIONS[self.mode].1)
                ),
                Muted,
            )
        }
    }
    fn detail(&self) -> String {
        match self.screen.as_str() {
            "skills.sh" => {
                let (l, d, _) = LIBRARY[self.cursor];
                format!(
                    "{}\n\n{}\n\n{}",
                    self.tr(l),
                    self.tr(d),
                    self.tr("Press Enter to continue.")
                )
            }
            "vibe" => {
                let Some((_, v)) = self.names.get(self.cursor) else {
                    return self.tr("No skills found.").into();
                };
                let mut s = format!(
                    "▸ {}\n{}\n\nOverview\n",
                    v["name"].as_str().unwrap_or(""),
                    v["description"]
                        .as_str()
                        .unwrap_or("No description provided.")
                );
                if let Some(x) = v["extends"].as_str() {
                    s.push_str(&format!("  {:11}{x}\n", "Extends"))
                }
                for (label, k) in [("Components", "components"), ("Resources", "resources")] {
                    let n = v[k]
                        .as_array()
                        .or_else(|| v[format!("{k}+")].as_array())
                        .map_or(0, Vec::len);
                    s.push_str(&format!("  {label:11}{n}\n"))
                }
                let steps = v["workflow"]["steps"].as_array();
                s.push_str(&format!("  {:11}{}", "Steps", steps.map_or(0, Vec::len)));
                if let Some(steps) = steps.filter(|s| !s.is_empty()) {
                    s.push_str("\n\nWorkflow");
                    for (i, step) in steps.iter().enumerate() {
                        s.push_str(&format!(
                            "\n  {:2}  {}",
                            i + 1,
                            step["name"].as_str().unwrap_or("")
                        ))
                    }
                }
                s.push_str("\n\nEnter to use this skill in your conversation");
                s
            }
            _ => {
                let Some(v) = self.rows.get(self.cursor) else {
                    return self.tr("Nothing here yet.").into();
                };
                let mut s = format!(
                    "{}\n\n{}\n{} · {}\n\n{}",
                    title(v),
                    self.tr(if v["running"] == true {
                        "Running · Enter to attach"
                    } else {
                        "Finished · Enter to resume"
                    }),
                    label(v),
                    v["skill"].as_str().unwrap_or(""),
                    v["cwd"].as_str().unwrap_or("")
                );
                if self.metadata {
                    s.push_str(&format!(
                        "\n\nSession ID: {}\nHistory: {}\n{}",
                        v["session_id"]
                            .as_str()
                            .or_else(|| v["id"].as_str())
                            .unwrap_or("—"),
                        v["id"],
                        stamp(v)
                    ))
                }
                s
            }
        }
    }
    fn sidebar(&self) -> usize {
        let w = self.w - 4;
        if self.full || self.w < 76 {
            return w;
        }
        if matches!(self.screen.as_str(), "activity" | "sessions" | "history") {
            (w * 42 / 100).clamp(34, 52).min(w / 2)
        } else {
            28.min((w * 2 / 5).max(12))
        }
    }
    fn browser(&self, f: &mut Frame) {
        let w = self.sidebar();
        let rx = w + 5;
        let rw = f.w.saturating_sub(rx + 2);
        let library = self.screen == "skills.sh";
        let vibe = self.screen == "vibe";
        let activity = !library && !vibe;
        let y = if library { 6 } else { 8 };
        let titles: Vec<String> = if library {
            LIBRARY.iter().map(|l| self.tr(l.0).into()).collect()
        } else if vibe {
            self.names.iter().map(|n| format!("a-{}", n.0)).collect()
        } else {
            self.rows
                .iter()
                .map(|v| {
                    format!(
                        "{} {}",
                        if v["running"] == true { "●" } else { "○" },
                        title(v)
                    )
                })
                .collect()
        };
        if !self.compact {
            let header = if library {
                "Skill library"
            } else if vibe {
                "Choose a skill"
            } else {
                ["Activity", "Running sessions", "Finished sessions"][self.activity_filter]
            };
            f.section(2, 3, w, self.tr(header));
            if activity && self.h >= 12 && w >= 30 {
                f.put(2 + w - 9, 3, &format!(" {} ", self.tr("Actions")), Panel);
            }
            if library {
                f.line(2, 4, w, self.tr("Discover · maintain · create"), Muted)
            } else if vibe {
                self.input_box(
                    f,
                    (2, 4),
                    w,
                    &self.filter,
                    "Search skills…",
                    self.focus == Focus::Search,
                )
            } else {
                f.fill(2, 5, w, 1, Panel);
                let scope = if self.directory {
                    "[Directory]"
                } else {
                    "[All fields]"
                };
                f.put(2 + w - scope.len(), 5, scope, Panel);
                f.line(
                    3,
                    5,
                    w.saturating_sub(scope.len() + 2),
                    if self.filter.is_empty() {
                        self.tr(if self.directory {
                            "Search directory…"
                        } else {
                            "Search sessions…"
                        })
                    } else {
                        &self.filter
                    },
                    PanelMuted,
                );
                f.put(
                    2,
                    7,
                    &format!(
                        "{} {}",
                        titles.len(),
                        self.tr(if titles.len() == 1 {
                            "entry"
                        } else {
                            "entries"
                        })
                    ),
                    Muted,
                );
            }
            let pitch = if activity {
                if self.h >= 20 {
                    3
                } else if self.h >= 13 {
                    2
                } else {
                    1
                }
            } else {
                1
            };
            let visible = (f.h.saturating_sub(y + if library { 6 } else { 3 }) / pitch).max(1);
            let start = (self.cursor + 1).saturating_sub(visible);
            if titles.is_empty() {
                let text = if self.filter.is_empty() {
                    "Nothing here yet.\nCtrl+2 starts a new conversation."
                } else {
                    "No matching results.\nCtrl+U clears the search."
                };
                f.text(Rect::new(2, y, w, 4), text, 0, Muted)
            }
            for (i, title) in titles.iter().enumerate().skip(start).take(visible) {
                let row = y + (i - start) * pitch;
                self.row(f, 2, row, w, title, self.cursor == i);
                if activity && pitch > 1 {
                    f.line(
                        6,
                        row + 1,
                        w - 4,
                        self.rows[i]["cwd"].as_str().unwrap_or(""),
                        Muted,
                    )
                }
            }
            if titles.len() > visible {
                f.put(
                    2,
                    f.h - 3,
                    &format!("{} of {}", self.cursor + 1, titles.len()),
                    Muted,
                )
            }
        }
        if rw > 0 || self.compact {
            let (x, w) = if self.compact {
                (2, self.w - 4)
            } else {
                (rx, rw)
            };
            if !self.compact {
                for y in 3..f.h.saturating_sub(3) {
                    f.put(rx - 2, y, "│", Border)
                }
            }
            f.section(x, 3, w, self.tr("DETAILS"));
            let text = self.detail();
            let lines = textwrap::wrap(
                &text,
                textwrap::Options::new(w.max(1)).wrap_algorithm(textwrap::WrapAlgorithm::FirstFit),
            );
            let mut height = f.h.saturating_sub(if library { 11 } else { 8 });
            if activity && !self.session_log_id.is_empty() {
                let pane = (height / 2).clamp(7, 12);
                height = lines.len().min(height.saturating_sub(pane).max(1));
                let log_y = 5 + height + 1;
                f.put(x, log_y, &"─".repeat(w), Border);
                f.line(
                    x,
                    log_y + 1,
                    w,
                    self.tr("Recent output · l opens full log"),
                    Muted,
                );
                f.text(
                    Rect::new(x, log_y + 3, w, f.h.saturating_sub(log_y + 6)),
                    &self.session_log,
                    self.log_scroll,
                    Base,
                );
            }

            let offset = self.scroll.min(lines.len().saturating_sub(height));
            f.scrollbar(x + w, 5, height, lines.len(), offset);
            for (i, line) in lines.iter().enumerate().skip(offset).take(height) {
                f.line(
                    x,
                    5 + i - offset,
                    w,
                    line,
                    if i == 0 || line == "Overview" || line == "Workflow" {
                        Bold
                    } else {
                        Base
                    },
                )
            }
        }
        if library && matches!(LIBRARY[self.cursor].2, "add" | "find") {
            self.input_box(
                f,
                (2, f.h.saturating_sub(5)),
                f.w - 4,
                &self.input,
                if self.cursor == 4 {
                    "Repository or URL, e.g. emilkowalski/skills"
                } else {
                    "Optional search term, e.g. animations"
                },
                self.focus == Focus::Library,
            )
        }
    }
    fn input_box(
        &self,
        f: &mut Frame,
        (x, y): (usize, usize),
        w: usize,
        val: &str,
        placeholder: &str,
        on: bool,
    ) {
        f.fill(x, y, w, 3, Panel);
        f.put(x, y + 2, &"─".repeat(w), if on { Accent } else { Border });
        let text = if val.is_empty() {
            self.tr(placeholder)
        } else {
            val
        };
        let width = w.saturating_sub(5).max(1);
        let caret = if val.is_empty() {
            0
        } else {
            self.field_caret.index(val)
        };
        let mut start = 0;
        for (i, _) in text[..caret].char_indices() {
            if text[i..caret].width() < width {
                start = i;
                break;
            }
            start = caret;
        }
        f.clip(
            x + 3,
            y + 1,
            width,
            &text[start..],
            if val.is_empty() { PanelMuted } else { Panel },
        );
        if on {
            let pos = text[start..caret].width();
            let glyph = unicode_segmentation::UnicodeSegmentation::graphemes(&text[caret..], true)
                .next()
                .unwrap_or(" ");
            f.put(x + 3 + pos, y + 1, glyph, Cursor);
        }
    }
    pub(super) fn reading_height(&self) -> usize {
        self.h.min(self.footer_top() + 1).saturating_sub(6).max(1)
    }
    fn reading(&self, f: &mut Frame, text: &str) {
        let text = text
            .lines()
            .map(|s| self.tr(s))
            .collect::<Vec<_>>()
            .join("\n");
        let lines = textwrap::wrap(
            &text,
            textwrap::Options::new(f.w - 4)
                .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
                .word_splitter(textwrap::WordSplitter::NoHyphenation),
        );
        let h = self.reading_height();
        let offset = self.scroll.min(lines.len().saturating_sub(h));
        for (i, l) in lines.iter().enumerate().skip(offset).take(h) {
            let style = if l.starts_with('✓') {
                Accent
            } else if i == 0
                || matches!(
                    l.as_ref(),
                    "Overview" | "Workflow" | "Destination" | "Result" | "Keyboard shortcuts"
                )
            {
                Bold
            } else {
                Base
            };
            f.line(2, 3 + i - offset, f.w - 4, l, style);
        }
        f.scrollbar(f.w - 2, 3, h, lines.len(), offset);
    }
    pub(super) fn view(&self) -> Frame {
        let mut theme = self.theme.clone();
        if !matches!(theme["mode"].as_str(), Some("dark" | "light"))
            && let Some(light) = self.auto_light
        {
            theme["mode"] = if light { "light" } else { "dark" }.into();
        }
        let mut f = Frame::new(self.w, self.h, &self.palettes, &theme, self.mono);
        f.h = (self.footer_top() + 1).min(self.h);
        match self.screen.as_str() {
            "hub" => self.home(&mut f),
            "compose" => self.compose(&mut f),
            "activity" | "sessions" | "history" => self.activity_view(&mut f),
            "vibe" | "skills.sh" => self.browser(&mut f),
            "create" => self.creator.view(&mut f, self),
            "settings" => self.settings(&mut f),
            "log" | "create-preview" => {
                let h = self.reading_height();
                let max = textwrap::wrap(&self.output, self.w - 4)
                    .len()
                    .saturating_sub(h);
                f.text(
                    Rect::new(2, 3, self.w - 4, h),
                    &self.output,
                    self.scroll.min(max),
                    Base,
                )
            }
            "about" => self.reading(
                &mut f,
                &format!(
                    concat!(
                        "Ashley\nVersion: {}\n\nAshley runs coding agents with shared skills.\n",
                        "Start tasks, manage sessions, and resume conversations.\n\nProject\n",
                        "https://github.com/LBYPatrick/ashley\n\nLicense: MIT\n",
                        "Copyright (c) 2025 Ashley Contributors"
                    ),
                    crate::VERSION.trim()
                ),
            ),
            "stats" => self.analytics(&mut f),
            "sync" => self.reading(&mut f, &self.sync_text()),
            "community" => self.community_view(&mut f),
            "help" => self.help_view(&mut f),
            _ => self.reading(&mut f, &self.output),
        }
        f.h = self.h;
        f.fill(0, 0, self.w, 2, Base);
        f.line(
            2,
            0,
            self.w.saturating_sub(18),
            &format!("Ashley  /  {}", self.tr(nav_title(&self.screen))),
            Bold,
        );
        f.line(
            self.w.saturating_sub(15),
            0,
            13,
            &format!("^P {}", self.tr("Commands")),
            Muted,
        );
        for (x, w, s, key) in self.nav() {
            let on = self.screen == key
                || (key == "skills.sh"
                    && matches!(
                        self.screen.as_str(),
                        "vibe" | "create" | "sync" | "community"
                    ))
                || (key == "activity"
                    && matches!(self.screen.as_str(), "sessions" | "history" | "log"));
            f.clip(
                x,
                1,
                w,
                &format!(" {s} "),
                if on { Selected } else { Muted },
            )
        }
        if !self.status.is_empty() {
            f.line(
                self.w.saturating_sub(self.status.width() + 2).max(1),
                self.footer_top().saturating_sub(1),
                self.w - 4,
                &self.status,
                Panel,
            )
        }
        let footer = self.footer();
        let (body, key) = if self.focus == Focus::Confirm {
            (f.dialog_style(false), f.dialog_style(true))
        } else {
            (Panel, PanelKey)
        };
        for (i, s) in footer.iter().enumerate() {
            let y = self.h - footer.len() + i;
            f.fill(0, y, self.w, 1, body);
            f.put(2, y, s, body);
            let mut x = 2;
            for b in s.split("  ") {
                if let Some(k) = b.split_whitespace().next() {
                    f.put(x, y, k, key)
                }
                x += b.width() + 2
            }
        }
        self.draw_toast(&mut f, self.footer_top());
        self.overlay(&mut f);
        f
    }
    fn overlay(&self, f: &mut Frame) {
        match self.focus {
            Focus::Palette if self.activity_state.actions => self.session_palette(f),
            Focus::Palette => {
                let w = (self.w - 6).min(76);
                let h = (self.h - 4).clamp(6, 18);
                let x = (self.w - w) / 2;
                f.fill(x, 2, w, h, Panel);
                f.box_at(x, 2, w, h, Border);
                self.input_box(
                    f,
                    (x + 2, 3),
                    w - 4,
                    &self.input,
                    "Search for commands…",
                    true,
                );
                let list = self.palette();
                let n = h.saturating_sub(7).max(1);
                let start = (self.palette_cursor + 1).saturating_sub(n);
                for (j, i) in list.iter().enumerate().skip(start).take(n) {
                    self.row(
                        f,
                        x + 3,
                        7 + j - start,
                        w - 6,
                        self.tr(PALETTE[*i].0),
                        j == self.palette_cursor,
                    )
                }
                if let Some(i) = list.get(self.palette_cursor) {
                    f.line(x + 3, h, w - 6, self.tr(PALETTE[*i].1), Muted)
                } else {
                    f.line(x + 3, 7, w - 6, self.tr("No matching commands"), Muted)
                }
            }
            Focus::Name => {
                let w = (self.w - 4).min(66);
                let x = (self.w - w) / 2;
                let y = ((self.h - 8) / 2).max(2);
                f.fill(x, y, w, 7, Panel);
                f.box_at(x, y, w, 7, Border);
                f.section(x + 2, y + 1, w - 4, self.tr("Session name"));
                self.input_box(
                    f,
                    (x + 2, y + 2),
                    w - 4,
                    &self.input,
                    "Optional · leave blank for task title",
                    true,
                );
                f.put(x + 2, y + 5, "enter Save   esc Cancel", Muted);
            }
            Focus::Confirm => self.confirm_view(f),
            _ => {}
        }
    }
    pub(super) fn mouse(&mut self, kind: MouseEventKind, x: usize, y: usize) -> Result<(), String> {
        if self.focus == Focus::Confirm {
            return self.confirm_mouse(kind, x, y);
        }
        if self.focus == Focus::Name {
            return Ok(());
        }
        let click = kind == MouseEventKind::Down(MouseButton::Left);
        if click
            && y == 0
            && x >= self.w.saturating_sub(15).max(2)
            && (self.screen != "help" || self.w >= 64)
        {
            self.activity_state.actions = false;
            self.focus = Focus::Palette;
            self.input.clear();
            self.palette_cursor = 0;
            return Ok(());
        }
        if self.focus == Focus::Palette {
            return self.palette_mouse(kind, x, y);
        }
        if kind == MouseEventKind::Down(MouseButton::Left) && self.dismiss_toast(x, y) {
            return Ok(());
        }
        if click && y == 1 {
            if let Some((_, _, _, s)) = self
                .nav()
                .into_iter()
                .find(|(left, w, _, _)| (*left..left + w).contains(&x))
            {
                self.open(s)
            }
            return Ok(());
        }
        if self.screen == "create" {
            let h = self.footer_top().saturating_add(1).min(self.h);
            return self
                .creator
                .mouse(kind, x, y, self.w, h, self.root.as_deref());
        }
        if self.screen == "compose" {
            if click && (2..self.w - 2).contains(&x) {
                let height = (self.footer_top() + 1).saturating_sub(18).clamp(3, 10);
                match y {
                    6 => self.open("vibe"),
                    y if (8..8 + height).contains(&y) => self.compose_focus = 0,
                    y if y == 9 + height => {
                        self.compose_focus = 1;
                        self.agent = (self.agent + 1) % AGENTS.len()
                    }
                    y if y == 10 + height => {
                        self.compose_focus = 2;
                        self.mode = (self.mode + 1) % PERMISSIONS.len()
                    }
                    y if y == 14 + height => return self.launch(),
                    _ => {}
                }
            }
            return Ok(());
        }
        if self.screen == "hub" {
            match kind {
                MouseEventKind::ScrollUp => self.cursor = self.cursor.saturating_sub(1),
                MouseEventKind::ScrollDown => self.cursor = (self.cursor + 1).min(self.count() - 1),
                _ if click => {
                    for i in 0..self.count() {
                        let (left, top, w, h) = self.home_control(i);
                        if (left..left + w).contains(&x) && (top..top + h).contains(&y) {
                            self.cursor = i;
                            return self.activate();
                        }
                    }
                }
                _ => {}
            }
            return Ok(());
        }
        if self.screen == "community" && self.community_mouse(kind, x, y)? {
            return Ok(());
        }
        if matches!(self.focus, Focus::Search | Focus::Normal) {
            if matches!(self.screen.as_str(), "activity" | "sessions" | "history")
                && self.activity_mouse(kind, x, y)?
            {
                return Ok(());
            }
            if self.screen == "help"
                && self.help_mouse(event::MouseEvent {
                    kind,
                    column: x as u16,
                    row: y as u16,
                    modifiers: M::NONE,
                })
            {
                return Ok(());
            }
        }
        if matches!(self.screen.as_str(), "skills.sh" | "vibe") && click {
            let h = (self.footer_top() + 1).min(self.h);
            let library = self.screen == "skills.sh";
            if library
                && matches!(LIBRARY[self.cursor].2, "add" | "find")
                && (h.saturating_sub(5)..h.saturating_sub(2)).contains(&y)
                && (2..self.w - 2).contains(&x)
            {
                self.focus = Focus::Library;
                return Ok(());
            }
            if self.compact || !(2..self.sidebar() + 2).contains(&x) {
                return Ok(());
            }
            if !library && (4..7).contains(&y) {
                self.focus = Focus::Search;
                return Ok(());
            }
            let top = if library { 6 } else { 8 };
            let visible = h.saturating_sub(top + if library { 6 } else { 3 }).max(1);
            if (top..top + visible).contains(&y) {
                let start = (self.cursor + 1).saturating_sub(visible);
                let i = start + y - top;
                if i < self.count() {
                    let active = i == self.cursor;
                    self.cursor = i;
                    self.focus = Focus::Normal;
                    self.scroll = 0;
                    if active {
                        return self.activate();
                    }
                }
            }
            return Ok(());
        }
        match kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = kind == MouseEventKind::ScrollUp;
                if x > self.sidebar() + 3 || self.count() == 0 {
                    self.scroll = if up {
                        self.scroll.saturating_sub(3)
                    } else {
                        self.scroll + 3
                    }
                } else {
                    self.cursor = if up {
                        self.cursor.saturating_sub(1)
                    } else {
                        (self.cursor + 1).min(self.count().saturating_sub(1))
                    }
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if self.focus != Focus::Normal {
                    return Ok(());
                }
                if self.screen == "settings" {
                    return self.settings_mouse(x, y);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
