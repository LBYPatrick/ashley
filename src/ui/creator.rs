use super::frame::Rect;
use super::{
    data::home,
    frame::{Frame, Style::*},
};
use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};

pub struct Creator {
    stage: usize,
    field: usize,
    basics: [String; 4],
    workflow: String,
    checklist: String,
    steps: Vec<[String; 3]>,
    step: usize,
    files: Vec<String>,
    selected: std::collections::BTreeSet<String>,
    cursor: usize,
    raw: Option<String>,
    preview: String,
    caret: super::editor::Caret,
    scroll: usize,
}
impl Creator {
    pub fn new() -> Self {
        Self {
            stage: 0,
            field: 0,
            basics: Default::default(),
            workflow: String::new(),
            checklist: concat!(
                "Task completed as specified.\n",
                "Code follows project conventions.\n",
                "Tests pass (if configured)."
            )
            .into(),
            steps: Vec::new(),
            step: 0,
            files: Vec::new(),
            selected: Default::default(),
            cursor: 0,
            raw: None,
            preview: String::new(),
            caret: Default::default(),
            scroll: 0,
        }
    }
    pub fn files(&mut self, root: Option<&str>) {
        let catalog = crate::catalog::Catalog::new(root);
        for pattern in ["components/**/*.md", "res/**/*"] {
            self.files.extend(
                catalog
                    .matches(pattern)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|s| {
                        !s.split('/').any(|p| p.starts_with('.')) && catalog.read(s).is_ok()
                    }),
            );
        }
        self.files.sort();
        self.files.dedup()
    }
    fn field(&mut self) -> Option<&mut String> {
        if let Some(ref mut s) = self.raw {
            return Some(s);
        }
        match (self.stage, self.field) {
            (0, i) => Some(&mut self.basics[i]),
            (2, 0) => Some(&mut self.workflow),
            (2, 1) => Some(&mut self.checklist),
            (2, i) => Some(&mut self.steps[self.step][i - 2]),
            _ => None,
        }
    }
    pub fn paste(&mut self, s: &str) {
        let mut caret = std::mem::take(&mut self.caret);
        if let Some(f) = self.field() {
            caret.insert(f, s)
        }
        self.caret = caret;
    }
    fn definition(&self) -> Result<Value, String> {
        if let Some(raw) = &self.raw {
            return json5::from_str(raw).map_err(|e| e.to_string());
        }
        let name = self.basics[0].trim().trim_start_matches("a-");
        valid(name)?;
        if self.basics[1].trim().is_empty() {
            return Err("enter a description".into());
        }
        let mut def = json!({"name":format!("a-{name}"),"description":self.basics[1].trim(),"checklist":lines(&self.checklist)});
        let (mut components, resources): (Vec<_>, Vec<_>) = self
            .selected
            .iter()
            .cloned()
            .partition(|s| s.starts_with("components/"));
        if self.basics[2].trim().is_empty() {
            if components.is_empty() {
                components = vec![
                    "components/guidelines-coding.md".into(),
                    "components/quality-assurance.md".into(),
                ]
            }
            def["components"] = json!(components);
            def["resources"] = json!(resources)
        } else {
            def["extends"] = json!(self.basics[2].trim().trim_start_matches("a-"));
            if !components.is_empty() {
                def["components+"] = json!(components)
            }
            if !resources.is_empty() {
                def["resources+"] = json!(resources)
            }
        }
        if !self.basics[3].is_empty() {
            def["preamble"] = json!(self.basics[3])
        }
        if !self.steps.is_empty() {
            let mut steps = vec![];
            for (i, s) in self.steps.iter().enumerate() {
                if s[0].trim().is_empty() {
                    return Err(format!("enter a name for workflow step {}", i + 1));
                }
                steps.push(json!({"name":s[0],"instructions":lines(&s[1]),"validation":s[2]}));
            }
            let workflow = if self.workflow.is_empty() {
                format!("Run {name}")
            } else {
                self.workflow.clone()
            };
            def["workflow"] = json!({"name":workflow,"steps":steps});
        }
        Ok(def)
    }
    fn assembled(&self, root: Option<&str>) -> Result<(String, Value, String), String> {
        let mut v = self.definition()?;
        let name = v["name"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches("a-")
            .to_owned();
        valid(&name)?;
        v["name"] = json!(format!("a-{name}"));
        v["output"] = json!(format!("generated/a-{name}/SKILL.md"));
        let def =
            serde_json::from_value(v.clone()).map_err(|e| format!("parse skill {name:?}: {e}"))?;
        let doc = crate::catalog::Catalog::new(root).render_definition(&name, def, None)?;
        Ok((name, v, doc.content))
    }
    pub fn stage(&self) -> usize {
        self.stage
    }
    pub fn raw(&self) -> bool {
        self.raw.is_some()
    }
    pub fn back(&mut self) -> bool {
        if self.stage > 0 && self.raw.is_none() {
            self.stage -= 1;
            self.field = 0;
            true
        } else {
            false
        }
    }
    pub fn preview(&self, root: Option<&str>) -> Result<String, String> {
        self.assembled(root).map(|(_, _, s)| s)
    }
    fn save(&self, root: Option<&str>) -> Result<String, String> {
        let (name, v, _) = self.assembled(root)?;
        let dir = root.map(PathBuf::from).unwrap_or_else(home).join("skills");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{name}.jsonc"));
        let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut tmp, &v).map_err(|e| e.to_string())?;
        writeln!(tmp).map_err(|e| e.to_string())?;
        tmp.persist_noclobber(&path)
            .map_err(|e| format!("Could not create skill (existing files are preserved): {e}"))?;
        Ok(format!("Skill saved: {}", path.display()))
    }
    pub fn key(&mut self, k: KeyEvent, root: Option<&str>) -> Result<String, String> {
        let ctrl = k.modifiers.contains(M::CONTROL);
        if let Some(raw) = &mut self.raw {
            if ctrl && k.code == K::Char('s') {
                return self.save(root);
            }
            self.caret.edit(raw, k, true);
            return Ok(String::new());
        }
        let old = (self.stage, self.field, self.step, self.raw.is_some());
        match k.code {
            K::Char('s') if ctrl => return self.save(root),
            K::Char('n') if ctrl && self.raw.is_none() => {
                if self.stage == 0 || self.stage == 2 {
                    self.preview = self.preview(root)?;
                }
                self.stage = (self.stage + 1).min(3);
                self.field = 0;
            }
            K::Char('e') if ctrl && self.raw.is_none() => {
                self.raw = Some(
                    serde_json::to_string_pretty(&self.definition()?).map_err(|e| e.to_string())?,
                )
            }
            K::Char('a') if ctrl && self.stage == 2 => {
                self.steps.push(Default::default());
                self.step = self.steps.len() - 1;
                self.field = 2;
            }
            K::Char('d') if ctrl && self.stage == 2 && !self.steps.is_empty() => {
                self.steps.remove(self.step);
                self.step = self.step.saturating_sub(1);
                self.field = 0
            }
            K::Left | K::Right if ctrl && self.stage == 2 => {
                self.step = if k.code == K::Left {
                    self.step.saturating_sub(1)
                } else {
                    (self.step + 1).min(self.steps.len().saturating_sub(1))
                }
            }
            K::Tab | K::BackTab if self.raw.is_none() => {
                let n = if self.stage == 0 {
                    4
                } else if self.steps.is_empty() {
                    2
                } else {
                    5
                };
                self.field = (self.field + if k.code == K::Tab { 1 } else { n - 1 }) % n
            }
            K::Up | K::Char('k') if self.stage == 1 => self.cursor = self.cursor.saturating_sub(1),
            K::Down | K::Char('j') if self.stage == 1 => {
                self.cursor = (self.cursor + 1).min(self.files.len().saturating_sub(1))
            }
            K::Char(' ') | K::Enter if self.stage == 1 => {
                if let Some(s) = self.files.get(self.cursor)
                    && !self.selected.remove(s)
                {
                    self.selected.insert(s.clone());
                }
            }
            _ if self.stage == 3 && self.raw.is_none() => {
                self.scroll = match k.code {
                    K::Up | K::Char('k') => self.scroll.saturating_sub(1),
                    K::Down | K::Char('j') => self.scroll + 1,
                    K::PageUp => self.scroll.saturating_sub(10),
                    K::PageDown => self.scroll + 10,
                    K::Home => 0,
                    K::End => usize::MAX / 2,
                    _ => self.scroll,
                };
            }
            _ => {
                let mut caret = std::mem::take(&mut self.caret);
                if let Some(s) = self.field() {
                    caret.edit(s, k, true);
                }
                self.caret = caret;
            }
        }
        if old != (self.stage, self.field, self.step, self.raw.is_some()) {
            self.caret.end();
            self.scroll = 0
        }
        Ok(String::new())
    }
    pub(super) fn mouse(
        &mut self,
        kind: super::MouseEventKind,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        root: Option<&str>,
    ) -> Result<(), String> {
        use super::{MouseButton, MouseEventKind as E};
        let click = kind == E::Down(MouseButton::Left);
        let inside = (2..w - 2).contains(&x);
        if self.raw.is_some() {
            return Ok(());
        }
        match self.stage {
            0 => {
                let offset = self.basics_offset(h);
                match kind {
                    E::ScrollUp => self.scroll = offset.saturating_sub(3),
                    E::ScrollDown => self.scroll = (offset + 3).min(33usize.saturating_sub(h)),
                    _ if click && inside && y > 0 && y < h - 1 => {
                        let y = y + offset;
                        for (i, top) in [8, 13, 18, 23].into_iter().enumerate() {
                            if (top..top + if i == 3 { 5 } else { 3 }).contains(&y) {
                                self.field = i;
                                self.caret.end();
                                return Ok(());
                            }
                        }
                        if y == 30 {
                            self.key(KeyEvent::new(K::Char('n'), M::CONTROL), root)?;
                        }
                    }
                    _ => {}
                }
            }
            1 => {
                let visible = h.saturating_sub(11).max(1);
                let start = (self.cursor + 1).saturating_sub(visible);
                let k = match kind {
                    E::ScrollUp => K::Up,
                    E::ScrollDown => K::Down,
                    _ if click
                        && inside
                        && (9..9 + visible).contains(&y)
                        && start + y - 9 < self.files.len() =>
                    {
                        self.cursor = start + y - 9;
                        K::Enter
                    }
                    _ => return Ok(()),
                };
                self.key(KeyEvent::from(k), root)?;
            }
            2 if click && (2..2 + ((w - 4) / 3).clamp(10, 22)).contains(&x) && y >= 9 => {
                let i = (y - 9) / 2;
                if i < if self.steps.is_empty() { 2 } else { 5 } {
                    self.field = i;
                    self.caret.end();
                }
            }
            3 => match kind {
                E::ScrollUp => self.scroll = self.scroll.saturating_sub(3),
                E::ScrollDown => self.scroll = self.scroll.saturating_add(3),
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
    fn basics_offset(&self, h: usize) -> usize {
        if self.stage != 0 {
            return 0;
        }
        self.scroll.max(if self.field > 0 {
            (13 + 5 * self.field).saturating_sub(h.saturating_sub(2))
        } else {
            0
        })
    }
    pub fn view(&self, f: &mut Frame, model: &super::Model) {
        let w = f.w - 4;
        if let Some(raw) = &self.raw {
            f.put(2, 3, model.tr("Edit skill JSON"), Bold);
            let h = f.h.saturating_sub(9).max(3);
            f.editor(
                Rect::new(2, 5, w, h),
                raw,
                self.caret.index(raw),
                true,
                true,
            );
            return;
        }
        let stages = ["Basics", "Files", "Workflow", "Preview"];
        let offset = self.basics_offset(f.h);
        let mut put = |x: usize, y: usize, s: &str, style| {
            if y >= offset + 2 {
                let visible = w.saturating_sub(x.saturating_sub(2));
                f.clip(x, y - offset, visible, s, style)
            }
        };
        put(
            2,
            3,
            &model
                .tr("Create skill · Step %d/4 — %s")
                .replacen("%d", &(self.stage + 1).to_string(), 1)
                .replacen("%s", model.tr(stages[self.stage]), 1),
            Bold,
        );
        let mut x = 2;
        for (i, s) in stages.iter().enumerate() {
            let label = format!("{} {}", i + 1, model.tr(s));
            put(x, 5, &label, if i == self.stage { Accent } else { Muted });
            x += unicode_width::UnicodeWidthStr::width(label.as_str()) + 3;
        }
        match self.stage {
            0 => {
                for (i, (label, placeholder)) in [
                    ("Name", "my-skill"),
                    ("Description", "What this skill does"),
                    ("Extends (optional)", "Parent skill name, or leave blank"),
                    ("Preamble", "Instructions for the coding agent"),
                ]
                .iter()
                .enumerate()
                {
                    let y = 8 + 5 * i;
                    let h = if i == 3 { 5 } else { 3 };
                    if y > offset {
                        f.put(2, y - 1 - offset, model.tr(label), Bold);
                        f.fill(2, y - offset, w, h, Panel);
                        f.put(
                            2,
                            y + h - 1 - offset,
                            &"─".repeat(w),
                            if i == self.field { Accent } else { Border },
                        );
                        let active = i == self.field;
                        let value = if active || !self.basics[i].is_empty() {
                            self.basics[i].as_str()
                        } else {
                            model.tr(placeholder)
                        };
                        f.text(
                            Rect::new(4, y + 1 - offset, w - 4, h - 2),
                            value,
                            0,
                            if !active && self.basics[i].is_empty() {
                                PanelMuted
                            } else {
                                Panel
                            },
                        );
                        if active {
                            f.editor(
                                Rect::new(4, y + 1 - offset, w - 4, h - 2),
                                value,
                                self.caret.index(value),
                                true,
                                false,
                            );
                        }
                    }
                }
                if 30 >= offset {
                    f.put(2, 30 - offset, " Next → ", Selected);
                    f.put(15, 30 - offset, "Ctrl+N Next · Ctrl+S Save", Muted)
                }
            }
            1 => {
                f.line(
                    2,
                    7,
                    w,
                    "Space selects · leave empty to use defaults or inherited files",
                    Muted,
                );
                let visible = f.h.saturating_sub(11).max(1);
                let start = (self.cursor + 1).saturating_sub(visible);
                for (i, s) in self.files.iter().enumerate().skip(start).take(visible) {
                    if i == self.cursor {
                        f.fill(2, 9 + i - start, w, 1, Selected)
                    }
                    f.line(
                        2,
                        9 + i - start,
                        w,
                        &format!(
                            "{} {} {s}",
                            if i == self.cursor { "›" } else { " " },
                            if self.selected.contains(s) {
                                "✓"
                            } else {
                                "○"
                            }
                        ),
                        if i == self.cursor { Selected } else { Base },
                    )
                }
            }
            2 => {
                f.line(
                    2,
                    7,
                    w,
                    &format!(
                        "Step {}/{} · Ctrl+A add · Ctrl+D remove · Ctrl+←/→ switch",
                        (self.step + 1).min(self.steps.len()),
                        self.steps.len()
                    ),
                    Muted,
                );
                let labels = [
                    "Workflow name",
                    "Checklist (one item per line)",
                    "Step name",
                    "Instructions (one per line)",
                    "Validation",
                ];
                f.line(2, 8, w, labels[self.field], Muted);
                for (i, s) in [
                    "Workflow name",
                    "Checklist",
                    "Step name",
                    "Instructions",
                    "Validation",
                ]
                .iter()
                .take(if self.steps.is_empty() { 2 } else { 5 })
                .enumerate()
                {
                    f.put(
                        2,
                        9 + 2 * i,
                        &format!("{} {s}", if self.field == i { "›" } else { " " }),
                        if self.field == i { Selected } else { Base },
                    );
                }
                let text = match self.field {
                    0 => &self.workflow,
                    1 => &self.checklist,
                    i => &self.steps[self.step][i - 2],
                };
                let x = (w / 3).clamp(10, 22) + 4;
                let h = f.h.saturating_sub(12).max(1);
                f.fill(x, 9, f.w - x - 2, h, Panel);
                f.text(
                    Rect::new(x + 1, 10, f.w - x - 4, h.saturating_sub(1)),
                    text,
                    0,
                    Panel,
                );
                let prefix = &text[..self.caret.index(text)];
                let pos =
                    unicode_width::UnicodeWidthStr::width(prefix.rsplit('\n').next().unwrap_or(""));
                let row = prefix.bytes().filter(|b| *b == b'\n').count();
                if pos < f.w - x - 4 && row < h.saturating_sub(1) {
                    let c = text[self.caret.index(text)..].chars().next().unwrap_or(' ');
                    f.put(x + 1 + pos, 10 + row, &c.to_string(), Cursor)
                }
            }
            _ => {
                let h = f.h.saturating_sub(11).max(1);
                let offset = self
                    .scroll
                    .min(textwrap::wrap(&self.preview, w).len().saturating_sub(h));
                for (i, line) in textwrap::wrap(
                    &self.preview,
                    textwrap::Options::new(w).wrap_algorithm(textwrap::WrapAlgorithm::FirstFit),
                )
                .iter()
                .skip(offset)
                .take(h)
                .enumerate()
                {
                    f.clip(2, 8 + i, w.saturating_sub(2).max(20), line, Base)
                }
            }
        }
    }
}
fn lines(s: &str) -> Vec<&str> {
    s.lines().map(str::trim).filter(|s| !s.is_empty()).collect()
}
fn valid(name: &str) -> Result<(), String> {
    if name.split('-').all(|p| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    }) {
        Ok(())
    } else {
        Err("enter a name using lowercase letters, digits, and hyphens".into())
    }
}
