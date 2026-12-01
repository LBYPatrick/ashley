use super::frame::Style;
use super::settings_reset::DEFAULTS;
use super::{
    Model,
    data::*,
    frame::{Frame, Style::*},
};
use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use serde_json::json;
use unicode_width::UnicodeWidthStr;

pub(super) const OPTIONS: [(&str, &[&str], &[&str]); 7] = [
    (
        "agent",
        &["claude", "codex", "grok", "opencode", "kilo"],
        &[
            "Claude Code",
            "OpenAI Codex",
            "Grok Build",
            "OpenCode",
            "Kilo Code",
        ],
    ),
    (
        "mode",
        &["auto", "dark", "light"],
        &["Auto", "Dark", "Light"],
    ),
    (
        "preset",
        &[
            "blue", "green", "purple", "orange", "rose", "cyan", "ocean", "sunset", "grape",
            "forest",
        ],
        &[
            "Blue", "Green", "Purple", "Orange", "Rose", "Cyan", "Ocean", "Sunset", "Grape",
            "Forest",
        ],
    ),
    (
        "language",
        &["auto", "en", "zh", "ko", "ja", "vi"],
        &[
            "Terminal",
            "English",
            "简体中文",
            "한국어",
            "日本語",
            "Tiếng Việt",
        ],
    ),
    (
        "shortcut_bar",
        &["standard", "full", "off"],
        &["Standard", "Full", "Off"],
    ),
    (
        "session_filter",
        &["all", "running", "finished"],
        &["All", "Running", "Finished"],
    ),
    (
        "toast_position",
        &[
            "top-left",
            "top-center",
            "top-right",
            "bottom-left",
            "bottom-center",
            "bottom-right",
        ],
        &[
            "Top left",
            "Top center",
            "Top right",
            "Bottom left",
            "Bottom center",
            "Bottom right",
        ],
    ),
];
const LABELS: [&str; 7] = [
    "Coding agent",
    "Appearance",
    "Accent color",
    "Language",
    "Shortcut bar",
    "Session filter",
    "Toast position",
];
// Keep the same symbol beside the saved value and its entry in the choice list.
fn preview(group: usize, choice: usize) -> &'static str {
    match group {
        0 => "",
        1 => ["◐", "●", "○"][choice],
        2 => "██",
        3 => ["›_", "EN", "ZH", "KO", "JA", "VI"][choice],
        4 => ["▁", "≡", "∅"][choice],
        5 => ["●○", "●", "○"][choice],
        6 => ["↖", "↑", "↗", "↙", "↓", "↘"][choice],
        _ => unreachable!(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Group(usize),
    Choice(usize),
    Back,
    ResetItem,
    ResetAll,
    Done,
}

#[derive(Clone, Copy, Debug)]
struct Row {
    target: Target,
    x: usize,
    y: usize,
    width: usize,
}

struct Layout {
    rows: Vec<Row>,
    title: (usize, usize),
    subtitle: bool,
    width: usize,
    detail: Option<(usize, usize, usize)>,
}

impl Layout {
    // Keep the focused row visible even when a resize reduces the window to one row.
    fn list(
        &mut self,
        [x, top, width, height]: [usize; 4],
        target: fn(usize) -> Target,
        count: usize,
        focus: usize,
    ) {
        let pitch = if height > count * 2 { 2 } else { 1 };
        let visible = height.div_ceil(pitch).min(count);
        let first = (focus + 1).saturating_sub(visible);
        for i in first..(first + visible).min(count) {
            self.rows.push(Row {
                target: target(i),
                x,
                y: top + (i - first) * pitch,
                width,
            });
        }
    }
}

impl Model {
    pub(super) fn finish_settings(&mut self) -> Result<(), String> {
        if self.theme["mode"].is_null() {
            self.theme["mode"] = json!("auto")
        }
        if self.theme["preset"].is_null() {
            self.theme["preset"] = json!("blue")
        }
        save(&home().join("theme.json"), &self.theme)?;
        crate::config::save_agent(AGENTS[self.agent].0)?;
        let screen = if self.first_run {
            self.initial.clone()
        } else {
            self.parents
                .get("settings")
                .cloned()
                .unwrap_or_else(|| "hub".into())
        };
        self.first_run = false;
        self.open(&screen);
        Ok(())
    }
    pub(super) fn selected_choice(&self, group: usize) -> usize {
        let (key, values, _) = OPTIONS[group];
        let source = if matches!(group, 1 | 2) {
            &self.theme
        } else {
            &self.prefs
        };
        let value = source[key].as_str().unwrap_or(DEFAULTS[group]);
        values
            .iter()
            .position(|candidate| *candidate == value)
            .unwrap_or_else(|| {
                values
                    .iter()
                    .position(|v| *v == DEFAULTS[group])
                    .unwrap_or(0)
            })
    }

    fn settings_select(&mut self, index: usize) -> Result<(), String> {
        let group = self.settings_cursor;
        let (key, vals, _) = OPTIONS[group];
        let value = vals[index];
        if matches!(group, 1 | 2) {
            let mut theme = self.theme.clone();
            theme[key] = json!(value);
            save(&home().join("theme.json"), &theme)?;
            self.theme = theme;
        } else {
            let mut prefs = crate::config::prefs();
            prefs[key] = json!(value);
            save(&home().join("prefs.json"), &prefs)?;
            self.prefs = prefs;
            if group == 0 {
                self.agent = index
            }
            if group == 5 {
                self.activity_filter = index
            }
            self.language = self.lang();
            if key == "toast_position" {
                self.notify("Toast position saved", "", None)
            }
        }
        self.settings_choice = Some(index);
        Ok(())
    }

    fn settings_layout(&self) -> Layout {
        let width = self.w.saturating_sub(4).min(108);
        let x = (self.w - width) / 2;
        let end = self.footer_top().min(self.h);
        let actions_y = end.saturating_sub(2).max(4);
        let subtitle = actions_y >= 13;
        let mut layout = Layout {
            title: (x, if actions_y > 8 { 3 } else { 2 }),
            subtitle,
            width,
            detail: None,
            rows: Vec::new(),
        };
        let top = layout.title.1 + if subtitle { 4 } else { 1 };
        let height = actions_y.saturating_sub(top + 1);
        let selected = self.settings_cursor;
        let choice = self
            .settings_choice
            .unwrap_or_else(|| self.selected_choice(selected));
        let count = OPTIONS[selected].1.len();
        let wide = width >= 72 && self.w >= self.h.saturating_mul(2);
        if wide {
            let rail = (width * 5 / 11).min(44);
            layout.list(
                [x, top, rail, height],
                Target::Group,
                LABELS.len(),
                selected,
            );
            let left = x + rail + 4;
            let w = width - rail - 4;
            let heading = usize::from(height >= 4) * 2;
            if heading > 0 {
                layout.detail = Some((left, top, w));
            }
            layout.list(
                [left, top + heading, w, height.saturating_sub(heading)],
                Target::Choice,
                count,
                choice,
            );
        } else if height >= LABELS.len() + 4 + 10 {
            // A tall window can show the choices directly below the preference list.
            let groups_height = if height >= LABELS.len() * 2 + 4 + 10 {
                LABELS.len() * 2
            } else {
                LABELS.len()
            };
            layout.list(
                [x, top, width, groups_height + 1],
                Target::Group,
                LABELS.len(),
                selected,
            );
            let y = top + groups_height + 1;
            layout.detail = Some((x, y, width));
            layout.list(
                [x, y + 2, width, height.saturating_sub(groups_height + 3)],
                Target::Choice,
                count,
                choice,
            );
        } else if self.settings_choice.is_some() {
            layout.list(
                [x, top, width, height.max(1)],
                Target::Choice,
                count,
                choice,
            );
            layout.rows.push(Row {
                target: Target::Back,
                x,
                y: layout.title.1,
                width,
            });
        } else {
            layout.list(
                [x, top, width, height.max(1)],
                Target::Group,
                LABELS.len(),
                selected,
            );
        }
        // Size each control by its translated label, then share width in very narrow windows.
        let done = (self.tr("Done").width() + 4).min(width / 3);
        let reset_all = (self.tr("Reset All").width() + 2).min((width - done) / 2);
        let reset_item =
            (self.tr("Reset Item").width() + 2).min(width.saturating_sub(done + reset_all + 2));
        for (target, left, w) in [
            (Target::ResetItem, x, reset_item),
            (Target::ResetAll, x + reset_item + 1, reset_all),
            (Target::Done, x + width - done, done),
        ] {
            layout.rows.push(Row {
                target,
                x: left,
                y: actions_y,
                width: w,
            });
        }
        layout
    }

    fn reset_selected(&mut self) -> Result<(), String> {
        self.reset_settings(Some(self.settings_cursor))?;
        if self.settings_choice.is_some() {
            self.settings_choice = Some(self.selected_choice(self.settings_cursor));
        }
        Ok(())
    }

    pub(super) fn settings_key(&mut self, k: KeyEvent) -> Result<(), String> {
        match k.code {
            K::Char('r') if k.modifiers.is_empty() => return self.reset_selected(),
            K::Char('R') if (k.modifiers - KeyModifiers::SHIFT).is_empty() => self.confirm(k),
            K::Esc if self.settings_choice.is_none() => return self.finish_settings(),
            K::Esc | K::Left => self.settings_choice = None,
            K::Enter | K::Char(' ') if self.settings_choice.is_some() => {
                return self.settings_select(self.settings_choice.unwrap());
            }
            K::Enter | K::Char(' ') | K::Right => {
                self.settings_choice
                    .get_or_insert(self.selected_choice(self.settings_cursor));
            }
            K::Tab | K::BackTab => {
                let n = LABELS.len();
                self.settings_cursor =
                    (self.settings_cursor + if k.code == K::Tab { 1 } else { n - 1 }) % n;
                self.settings_choice = None;
            }
            K::Down | K::Up | K::Home | K::End => {
                let count = OPTIONS[self.settings_cursor].1.len();
                let (cursor, len) = match self.settings_choice.as_mut() {
                    Some(option) => (option, count),
                    None => (&mut self.settings_cursor, LABELS.len()),
                };
                *cursor = match k.code {
                    K::Down => (*cursor + 1).min(len - 1),
                    K::Up => cursor.saturating_sub(1),
                    K::Home => 0,
                    _ => len - 1,
                };
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn settings_mouse(
        &mut self,
        kind: MouseEventKind,
        x: usize,
        y: usize,
    ) -> Result<(), String> {
        let layout = self.settings_layout();
        let Some(row) = layout
            .rows
            .iter()
            .find(|r| r.y == y && (r.x..r.x + r.width).contains(&x))
        else {
            return Ok(());
        };
        if matches!(kind, MouseEventKind::ScrollUp | MouseEventKind::ScrollDown) {
            if matches!(row.target, Target::Group(_)) {
                self.settings_choice = None;
            } else if matches!(row.target, Target::Choice(_)) && self.settings_choice.is_none() {
                self.settings_choice = Some(self.selected_choice(self.settings_cursor));
            }
            return self.settings_key(KeyEvent::from(if kind == MouseEventKind::ScrollUp {
                K::Up
            } else {
                K::Down
            }));
        }
        if kind != MouseEventKind::Down(MouseButton::Left) {
            return Ok(());
        }
        match row.target {
            Target::Group(group) => {
                self.settings_cursor = group;
                self.settings_choice = Some(self.selected_choice(group));
            }
            Target::Choice(i) => return self.settings_select(i),
            Target::Back => self.settings_choice = None,
            Target::ResetItem => return self.reset_selected(),
            Target::ResetAll => self.confirm(KeyEvent::from(K::Char('R'))),
            Target::Done => return self.finish_settings(),
        }
        Ok(())
    }

    fn draw_preview(
        &self,
        f: &mut Frame,
        at: (usize, usize),
        group: usize,
        choice: usize,
        style: Style,
    ) {
        let (x, y) = at;
        if group != 2 {
            f.put(x, y, preview(group, choice), style);
            return;
        }
        let preset = OPTIONS[group].1[choice];
        let base = match preset {
            "ocean" => "blue",
            "sunset" => "orange",
            "grape" => "purple",
            "forest" => "green",
            _ => preset,
        };
        for (offset, tone) in [base, preset].iter().enumerate() {
            let key = format!("{}-{tone}", f.appearance());
            let ink = f.control(false, false, false, self.palettes[key]["accent"].as_str());
            f.put(x + offset, y, "█", ink);
        }
    }

    pub(super) fn settings(&self, f: &mut Frame) {
        let layout = self.settings_layout();
        let (x, y) = layout.title;
        let pushed = layout.rows.iter().any(|r| r.target == Target::Back);
        let title = if pushed {
            LABELS[self.settings_cursor]
        } else if self.first_run {
            "Welcome to Ashley"
        } else {
            "Settings"
        };
        if pushed {
            f.put(x, y, "‹", Accent);
            f.line(
                x + 2,
                y,
                layout.width.saturating_sub(2),
                self.tr(title),
                Bold,
            );
        } else {
            f.line(x, y, layout.width, self.tr(title), Bold);
        }
        if layout.subtitle {
            let hint = if self.first_run {
                "Choose your coding agent and appearance to get started."
            } else {
                "Changes save automatically."
            };
            f.line(x, y + 1, layout.width, self.tr(hint), Muted);
        }
        if let Some((left, top, w)) = layout.detail {
            f.section(left, top, w, self.tr(LABELS[self.settings_cursor]));
        }
        for row in layout.rows {
            let Row { x, y, width, .. } = row;
            match row.target {
                Target::Group(group) => {
                    let active = group == self.settings_cursor;
                    let style = if active { Selected } else { Base };
                    f.fill(x, y, width, 1, style);
                    let label = self.tr(LABELS[group]);
                    let choice = self.selected_choice(group);
                    let value = self.tr(OPTIONS[group].2[choice]);
                    let mark = preview(group, choice);
                    let space = width.saturating_sub(6);
                    let value_width = value
                        .width()
                        .min(space.saturating_sub(label.width().min(space * 3 / 5)));
                    let value_x = x + width.saturating_sub(value_width + 3);
                    let available = value_x.saturating_sub(x + 3);
                    let show_mark = !mark.is_empty() && available > label.width() + mark.width();
                    let mark_space = if show_mark { mark.width() + 1 } else { 0 };
                    f.line(x + 2, y, available - mark_space, label, style);
                    if show_mark {
                        self.draw_preview(f, (value_x - mark_space, y), group, choice, style);
                    }
                    f.line(
                        value_x,
                        y,
                        value_width,
                        value,
                        if active { style } else { Muted },
                    );
                    f.put(x + width - 2, y, "›", if active { style } else { Muted });
                }
                Target::Choice(i) => {
                    let group = self.settings_cursor;
                    let selected = self.selected_choice(group) == i;
                    let focus = self.settings_choice == Some(i);
                    let style = f.control(selected, focus, false, None);
                    f.fill(x, y, width, 1, style);
                    if focus {
                        f.put(x, y, "›", style)
                    }
                    let mut left = x + 2;
                    let mark = preview(group, i);
                    let label = self.tr(OPTIONS[group].2[i]);
                    if !mark.is_empty() && width >= 6 + mark.width() + label.width() {
                        self.draw_preview(f, (left, y), group, i, style);
                        left += mark.width() + 1;
                    }
                    f.line(left, y, (x + width).saturating_sub(left + 3), label, style);
                    if selected {
                        f.put(x + width - 2, y, "✓", style)
                    }
                }
                Target::Back => {}
                target => {
                    let (label, style): (&str, Style) = match target {
                        Target::ResetItem => ("Reset Item", Muted),
                        Target::ResetAll => ("Reset All", Muted),
                        _ => ("Done", Selected),
                    };
                    f.fill(x, y, width, 1, style);
                    if width >= 2 {
                        f.line(x + 1, y, width - 2, self.tr(label), style);
                    }
                }
            }
        }
    }
}
