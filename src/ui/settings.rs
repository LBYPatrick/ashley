use super::frame::Rect;
use super::{
    Model,
    data::*,
    frame::{Frame, Style::*},
};
use crossterm::event::{KeyCode as K, KeyEvent};
use serde_json::json;
use unicode_width::UnicodeWidthStr;

pub(super) const OPTIONS: [(&str, &[&str], &[&str]); 9] = [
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
        &["↖", "↑", "↗", "↙", "↓", "↘"],
    ),
    ("reset_all", &["reset_all"], &["Reset All"]),
    ("done", &["done"], &["Done"]),
];
#[derive(Clone, Copy)]
struct Item {
    group: usize,
    index: usize,
    x: usize,
    y: usize,
    w: usize,
}
type Section = (usize, usize, usize, &'static str);
fn layout(w: usize) -> (Vec<Section>, Vec<Item>) {
    let inner = (w - 4).min(86);
    let left = if inner >= 70 { inner * 3 / 5 } else { inner };
    let mut headings = vec![(2, 7, left, "Coding agent"), (2, 16, left, "Appearance")];
    let mut controls = vec![];
    let mut grid =
        |group: usize, x: usize, y: usize, cols: usize, width: usize, gap: usize, pitch: usize| {
            for i in 0..OPTIONS[group].1.len() {
                controls.push(Item {
                    group,
                    index: i,
                    x: x + i % cols * (width + gap),
                    y: y + i / cols * pitch,
                    w: width,
                })
            }
        };
    grid(0, 2, 9, 1, left, 0, 1);
    let cols = ((left + 2) / 12).clamp(1, 3);
    grid(1, 2, 18, cols, 12.min((left - 2 * (cols - 1)) / cols), 2, 2);
    let y = 21 + 2 / cols * 2;
    headings.push((2, y, left, "Accent color"));
    let cols = ((left + 2) / 15).clamp(1, 5);
    grid(2, 2, y + 2, cols, (left - 2 * (cols - 1)) / cols, 2, 1);
    let bottom = y + 2 + 9 / cols;
    let (x, y, pw) = if left < inner {
        (left + 6, 7, inner - left - 4)
    } else {
        (2, bottom + 2, inner)
    };
    let cols = (pw / 16).clamp(1, 3);
    headings.push((x, y, pw, "Language"));
    grid(3, x, y + 2, cols, (pw - 2 * (cols - 1)) / cols, 2, 1);
    let y = y + 4 + 5 / cols;
    let c = if pw >= 46 { 3 } else { 1 };
    let cell = (pw - 2 * (c - 1)) / c;
    headings.push((x, y, pw, "Shortcut bar"));
    grid(4, x, y + 2, c, cell, 2, 1);
    let y = y + 4 + 2 / c;
    headings.push((x, y, pw, "Session filter"));
    grid(5, x, y + 2, c, cell, 2, 1);
    let y = y + 4 + 2 / c;
    headings.push((x, y, pw, "Toast position"));
    grid(6, x, y + 3, 3, (pw - 2) / 3, 1, 1);
    let actions_y = (y + 4).max(bottom) + 2;
    let stacked = inner < 32;
    let reset_width = if stacked { inner } else { (inner - 14).min(24) };
    grid(7, 2, actions_y, 1, reset_width, 0, 1);
    grid(8, inner - 10, actions_y + usize::from(stacked), 1, 12, 0, 1);
    (headings, controls)
}
impl Model {
    fn reset_item_button(&self, (x, y, width, label): Section) -> (usize, usize, usize) {
        let button_width = (self.tr("Reset Item").width() + 2).min(width);
        let stacked = self.tr(label).width() + 2 + button_width > width;
        (
            x + width - button_width,
            y + usize::from(stacked),
            button_width,
        )
    }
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
    fn settings_select(&mut self, c: Item) -> Result<(), String> {
        let (key, vals, _) = OPTIONS[c.group];
        let value = vals[c.index];
        if c.group == 7 {
            self.confirm(KeyEvent::from(K::Char('R')));
            return Ok(());
        }
        if c.group == 8 {
            return self.finish_settings();
        }
        if matches!(c.group, 1 | 2) {
            self.theme[key] = json!(value);
            save(&home().join("theme.json"), &self.theme)?;
            self.first_run = false;
        } else {
            let mut prefs = crate::config::prefs();
            prefs[key] = json!(value);
            save(&home().join("prefs.json"), &prefs)?;
            self.prefs = prefs;
            if c.group == 0 {
                self.agent = c.index
            }
            if c.group == 5 {
                self.activity_filter = c.index
            }
            self.language = self.lang();
            if key == "toast_position" {
                self.notify("Toast position saved", "", None)
            }
        }
        Ok(())
    }
    pub(super) fn settings_key(&mut self, k: KeyEvent) -> Result<(), String> {
        let (_, items) = layout(self.w);
        let i = self.settings_cursor.min(items.len() - 1);
        let c = items[i];
        match k.code {
            K::Char('r') if k.modifiers.is_empty() && c.group < 7 => {
                return self.reset_settings(Some(c.group));
            }
            K::Char('R') if (k.modifiers - crossterm::event::KeyModifiers::SHIFT).is_empty() => {
                self.confirm(k);
                return Ok(());
            }
            K::Enter | K::Char(' ') => return self.settings_select(c),
            K::Tab => self.settings_cursor = (i + 1) % items.len(),
            K::BackTab => self.settings_cursor = (i + items.len() - 1) % items.len(),
            K::Left | K::Right | K::Up | K::Down => {
                let mut best = i64::MAX;
                for (j, v) in items.iter().enumerate() {
                    let dx = v.x as i64 - c.x as i64;
                    let dy = v.y as i64 - c.y as i64;
                    let score = match k.code {
                        K::Up if dy < 0 => -dy * 1000 + dx.abs(),
                        K::Down if dy > 0 => dy * 1000 + dx.abs(),
                        K::Left if dy == 0 && dx < 0 => -dx,
                        K::Right if dy == 0 && dx > 0 => dx,
                        _ => continue,
                    };
                    if score < best {
                        best = score;
                        self.settings_cursor = j
                    }
                }
            }
            _ => {}
        }
        let y = items[self.settings_cursor].y;
        if y < self.scroll + 2 {
            self.scroll = y.saturating_sub(2)
        }
        let end = self.footer_top().min(self.h - 1);
        if y + 1 >= end + self.scroll {
            self.scroll = y + 2 - end
        }
        Ok(())
    }
    pub(super) fn settings_mouse(&mut self, x: usize, y: usize) -> Result<(), String> {
        if !(2..self.footer_top().min(self.h - 1)).contains(&y) {
            return Ok(());
        }
        let (heads, items) = layout(self.w);
        for (group, section) in heads.into_iter().enumerate() {
            let (left, row, width) = self.reset_item_button(section);
            if y + self.scroll == row && (left..left + width).contains(&x) {
                if let Some(i) = items.iter().position(|item| item.group == group) {
                    self.settings_cursor = i;
                }
                return self.reset_settings(Some(group));
            }
        }
        for (i, c) in items.into_iter().enumerate() {
            if y + self.scroll == c.y && x >= c.x && x < c.x + c.w {
                self.settings_cursor = i;
                return self.settings_select(c);
            }
        }
        Ok(())
    }
    pub(super) fn settings(&self, f: &mut Frame) {
        let (heads, items) = layout(f.w);
        let off = self.scroll;
        if off == 0 {
            f.put(
                2,
                2,
                self.tr(if self.first_run {
                    "Welcome to Ashley"
                } else {
                    "Settings"
                }),
                Bold,
            );
        }
        if off <= 2 {
            f.text(
                Rect::new(2, 4 - off, (f.w - 4).min(86), 2),
                self.tr(if self.first_run {
                    "Choose your coding agent and appearance to get started."
                } else {
                    "Make Ashley feel like yours. Changes save automatically."
                }),
                0,
                Muted,
            );
        }
        for section @ (x, y, w, label) in heads {
            let (left, row, width) = self.reset_item_button(section);
            if y >= off + 2 {
                let heading_width = if row == y { left - x } else { w };
                f.section(x, y - off, heading_width, self.tr(label));
            }
            if row >= off + 2 && row - off < f.h - 1 {
                f.fill(left, row - off, width, 1, Panel);
                f.line(
                    left + 1,
                    row - off,
                    width - 2,
                    self.tr("Reset Item"),
                    PanelKey,
                );
            }
        }
        let total = items.last().map_or(0, |i| i.y + 3);
        for (i, c) in items.into_iter().enumerate() {
            if c.y < off + 2 || c.y - off >= f.h - 1 {
                continue;
            }
            let (key, vals, labels) = OPTIONS[c.group];
            let fallback = super::settings_reset::DEFAULTS
                .get(c.group)
                .copied()
                .unwrap_or("");
            let v = if matches!(c.group, 1 | 2) {
                &self.theme[key]
            } else {
                &self.prefs[key]
            };
            let selected = v.as_str().unwrap_or(fallback) == vals[c.index];
            let focused = i == self.settings_cursor;
            let surface = matches!(c.group, 0 | 1 | 2 | 6 | 7);
            let st = f.control(selected, focused, surface, None);
            let y = c.y - off;
            f.fill(c.x, y, c.w, 1, st);
            if focused {
                f.put(c.x, y, "›", st)
            }
            if c.group == 2 {
                const SWATCH: [(&str, &str); 10] = [
                    ("#4A9EFF", "#4A9EFF"),
                    ("#3FB950", "#3FB950"),
                    ("#A371F7", "#A371F7"),
                    ("#FEA62B", "#FEA62B"),
                    ("#F85149", "#F85149"),
                    ("#39C5CF", "#39C5CF"),
                    ("#4A9EFF", "#39C5CF"),
                    ("#FEA62B", "#F85149"),
                    ("#A371F7", "#EC6CB9"),
                    ("#3FB950", "#2DD4BF"),
                ];
                for (i, color) in [SWATCH[c.index].0, SWATCH[c.index].1].iter().enumerate() {
                    let ink = f.control(selected, focused, true, Some(color));
                    f.put(c.x + 2 + i, y, "█", ink)
                }
            }
            let x = if c.group == 2 {
                c.x + 5
            } else if c.group == 6 {
                c.x + c.w / 2
            } else {
                c.x + 2
            };
            f.line(
                x,
                y,
                (c.x + c.w).saturating_sub(x + 1),
                self.tr(labels[c.index]),
                st,
            );
            if selected {
                f.put(c.x + c.w - 2, y, "✓", st)
            }
        }
        f.scrollbar(
            2 + (f.w - 4).min(86),
            1,
            f.h - 2,
            total.saturating_sub(2),
            off,
        );
    }
}
