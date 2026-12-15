use super::{frame::Rect, *};
use frame::Style::*;
use unicode_width::UnicodeWidthStr;

const TASK: usize = 0;
const AGENT: usize = 1;
const MODE: usize = 2;
const NAME: usize = 3;
const SKILL: usize = 4;
const START: usize = 5;

struct Layout {
    fields: [Rect; 6],
    options: Rect,
    description: Rect,
    bottom: usize,
}

impl Layout {
    fn new(width: usize, height: usize, end: usize, permission_note: &str) -> Self {
        // A typical terminal cell is about twice as tall as it is wide.
        let split = width >= 76 && width >= height.saturating_mul(2);
        let inner = width.saturating_sub(4).min(132);
        let left = (width - inner) / 2;
        let side = if split {
            (inner / 3).clamp(26, 40)
        } else {
            inner
        };
        let main = if split { inner - side - 3 } else { inner };
        let x = if split { left + main + 3 } else { left };
        let spacious = if split { end >= 21 } else { end >= 30 };
        let pitch = if spacious { 2 } else { 1 };
        let desc_h = textwrap::wrap(permission_note, side.saturating_sub(2).max(1)).len();
        let options_h = pitch * 3 + desc_h + usize::from(spacious);
        let editor_h = if split {
            end.saturating_sub(7)
        } else {
            end.saturating_sub(options_h + 12)
        }
        .max(3);
        let task = Rect::new(left, 5, main, editor_h);
        let y = if split { 3 } else { task.y + task.h + 1 };
        let options = Rect::new(x, y, side, 1);
        let row = |n| Rect::new(x, y + pitch + pitch * n, side, 1);
        let description = Rect::new(x, row(1).y + 1, side, desc_h);
        // Keep the permission explanation next to its setting. Name and skill
        // follow it, even after a resize changes the number of visible rows.
        let name_y = description.y + desc_h + usize::from(spacious);
        let name = Rect::new(x, name_y, side, 1);
        let skill = Rect::new(x, name_y + pitch, side, 1);
        let start = Rect::new(x, (skill.y + 2).max(end.saturating_sub(2)), side, 1);
        Self {
            fields: [task, row(0), row(1), name, skill, start],
            options,
            description,
            bottom: start.y + 1,
        }
    }
    fn editor_view(&self, offset: usize, end: usize) -> Option<(Rect, Rect)> {
        let task = self.fields[TASK];
        let top = task.y.saturating_sub(offset).max(2);
        let bottom = (task.y + task.h).saturating_sub(offset).min(end);
        if bottom <= top {
            return None;
        }
        let height = bottom - top;
        let inset = usize::from(height >= 3);
        Some((
            Rect::new(task.x, top, task.w, height),
            Rect::new(task.x + 2, top + inset, task.w - 4, height - 2 * inset),
        ))
    }
    fn max_scroll(&self, end: usize) -> usize {
        self.bottom.saturating_sub(end)
    }
}

impl Model {
    fn compose_layout(&self) -> Layout {
        Layout::new(
            self.w,
            self.h,
            self.footer_top().saturating_sub(1),
            self.tr(PERMISSIONS[self.mode].2),
        )
    }
    fn compose_offset(&self, layout: &Layout) -> usize {
        self.scroll
            .min(layout.max_scroll(self.footer_top().saturating_sub(1)))
    }
    pub(super) fn reveal_compose_focus(&mut self) {
        let layout = self.compose_layout();
        let field = layout.fields[self.compose_focus];
        let end = self.footer_top().saturating_sub(1).max(4);
        let offset = self.compose_offset(&layout);
        self.scroll = if field.y < offset + 2 {
            field.y.saturating_sub(3)
        } else if field.y + field.h > end + offset {
            (field.y + field.h)
                .saturating_sub(end)
                .min(field.y.saturating_sub(2))
        } else {
            offset
        };
    }
    fn compose_select(&mut self, previous: bool) -> Result<(), String> {
        match self.compose_focus {
            AGENT => {
                self.agent =
                    (self.agent + if previous { AGENTS.len() - 1 } else { 1 }) % AGENTS.len()
            }
            MODE => {
                self.mode = (self.mode + if previous { PERMISSIONS.len() - 1 } else { 1 })
                    % PERMISSIONS.len()
            }
            NAME => {
                self.focus = Focus::Name;
                self.input = self.name.clone();
                self.field_caret.end();
            }
            SKILL => self.open("vibe"),
            START => return self.launch(),
            _ => {}
        }
        Ok(())
    }
    pub(super) fn compose_key(&mut self, k: KeyEvent) -> Result<(), String> {
        let ctrl = k.modifiers.contains(M::CONTROL);
        match k.code {
            K::Char('s') if ctrl => self.open("vibe"),
            K::Char('n') if ctrl => {
                self.focus = Focus::Name;
                self.input = self.name.clone();
                self.field_caret.end();
            }
            K::Char('d') if ctrl => self.skill = "raw".into(),
            K::Char('r') if ctrl => return self.launch(),
            K::Tab | K::BackTab => {
                self.compose_focus =
                    (self.compose_focus + if k.code == K::Tab { 1 } else { START }) % (START + 1)
            }
            K::Left | K::Right if matches!(self.compose_focus, AGENT | MODE) => {
                self.compose_select(k.code == K::Left)?
            }
            K::Enter | K::Char(' ') if self.compose_focus != TASK => self.compose_select(false)?,
            _ if self.compose_focus == TASK => {
                self.caret.edit(&mut self.draft, k, true);
            }
            _ => {}
        }
        if self.screen == "compose" {
            self.reveal_compose_focus();
        }
        Ok(())
    }
    pub(super) fn compose_mouse(
        &mut self,
        kind: MouseEventKind,
        x: usize,
        y: usize,
    ) -> Result<(), String> {
        let end = self.footer_top().saturating_sub(1);
        if !(2..end).contains(&y) {
            return Ok(());
        }
        let layout = self.compose_layout();
        let offset = self.compose_offset(&layout);
        match kind {
            MouseEventKind::ScrollUp => self.scroll = offset.saturating_sub(3),
            MouseEventKind::ScrollDown => self.scroll = (offset + 3).min(layout.max_scroll(end)),
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(i) = layout.fields.iter().position(|r| {
                    (r.x..r.x + r.w).contains(&x) && (r.y..r.y + r.h).contains(&(y + offset))
                }) {
                    if i == TASK
                        && let Some((_, editor)) = layout.editor_view(offset, end)
                    {
                        let index = Frame::editor_hit(
                            editor,
                            &self.draft,
                            self.caret.index(&self.draft),
                            self.compose_focus == TASK,
                            x,
                            y,
                        );
                        self.caret.set(index);
                    }
                    self.compose_focus = i;
                    self.compose_select(false)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn compose(&self, f: &mut Frame) {
        let layout = self.compose_layout();
        let offset = self.compose_offset(&layout);
        let end = self.footer_top().saturating_sub(1);
        let row = |y: usize| y.checked_sub(offset).filter(|v| (2..end).contains(v));
        let task = layout.fields[TASK];
        if let Some(y) = row(3) {
            f.section(task.x, y, task.w, self.tr("Task"));
        }
        if let Some(y) = row(4) {
            f.line(task.x, y, task.w, &self.cwd, Muted);
        }
        if let Some((border, content)) = layout.editor_view(offset, end) {
            let focused = self.compose_focus == TASK;
            let style = if focused { Accent } else { Border };
            f.box_at(border.x, border.y, border.w, border.h, style);
            f.fill(content.x, content.y, content.w, content.h, Panel);
            if self.draft.is_empty() {
                let placeholder = self.tr("Describe what you want to build, fix, or understand…");
                f.text(content, placeholder, 0, PanelMuted);
                if focused {
                    f.put(
                        content.x,
                        content.y,
                        &placeholder.chars().next().unwrap_or(' ').to_string(),
                        Cursor,
                    );
                }
            } else {
                f.editor(
                    content,
                    &self.draft,
                    self.caret.index(&self.draft),
                    focused,
                    false,
                );
            }
        }
        let opt = layout.options;
        if let Some(y) = row(opt.y) {
            f.section(opt.x, y, opt.w, self.tr("Run options"));
        }
        let skill = if self.skill == "raw" {
            self.tr("No skill").to_owned()
        } else {
            format!("a-{}", self.skill)
        };
        let labels = [
            self.tr("Agent"),
            self.tr("Permissions"),
            self.tr("Name"),
            self.tr("Skill"),
        ];
        let values = [
            AGENTS[self.agent].1,
            self.tr(PERMISSIONS[self.mode].1),
            if self.name.is_empty() {
                self.tr("Untitled")
            } else {
                &self.name
            },
            &skill,
        ];
        let label_width = labels
            .iter()
            .map(|s| s.width())
            .max()
            .unwrap_or(0)
            .min(opt.w / 2);
        for (n, (label, value)) in labels.iter().zip(values).enumerate() {
            let r = layout.fields[n + 1];
            if let Some(y) = row(r.y) {
                let focus = self.compose_focus == n + 1;
                let st = if focus { Selected } else { Panel };
                f.fill(r.x, y, r.w, 1, st);
                // Use the gap after the label for long agent names on narrow terminals.
                let label_width = if n + 1 == AGENT {
                    label_width.min(r.w.saturating_sub(value.width() + 4).max(label.width()))
                } else {
                    label_width
                };
                f.line(
                    r.x + 1,
                    y,
                    label_width,
                    label,
                    if focus { st } else { PanelMuted },
                );
                let dx = label_width + 2;
                f.line(r.x + dx, y, r.w.saturating_sub(dx + 2), value, st);
                f.put(
                    r.x + r.w - 1,
                    y,
                    if n <= 1 { "↔" } else { "›" },
                    if focus { Selected } else { PanelKey },
                );
            }
        }
        let desc = layout.description;
        let text = self.tr(PERMISSIONS[self.mode].2);
        for (n, line) in textwrap::wrap(text, desc.w.saturating_sub(2).max(1))
            .iter()
            .take(desc.h)
            .enumerate()
        {
            if let Some(y) = row(desc.y + n) {
                f.line(desc.x + 1, y, desc.w - 2, line, Muted);
            }
        }
        let start = layout.fields[START];
        if let Some(y) = row(start.y) {
            let st = if self.compose_focus == START {
                Selected
            } else {
                PanelKey
            };
            f.fill(start.x, y, start.w, 1, st);
            f.line(
                start.x + 1,
                y,
                start.w.saturating_sub(5),
                self.tr("Start conversation"),
                st,
            );
            f.put(start.x + start.w - 3, y, "^R", st);
        }
        if layout.bottom > end {
            f.scrollbar(
                self.w - 1,
                2,
                end.saturating_sub(2),
                layout.bottom.saturating_sub(2),
                offset,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_selector_shows_each_name_and_wraps() {
        let mut model = Model::new(None, "compose");
        (model.w, model.h) = (80, 24);
        model.language = 0;
        model.agent = 0;
        model.compose_focus = AGENT;
        for (_, name) in AGENTS {
            let row = model.compose_layout().fields[AGENT].y;
            let text: String = model.view().cells()[row].iter().map(|(ch, _)| ch).collect();
            assert!(text.contains(*name), "{name} missing from {text}");
            model.key(KeyEvent::from(K::Right)).unwrap();
        }
        assert_eq!(model.agent, 0);
    }

    #[test]
    fn draft_and_focused_fields_survive_orientation_changes() {
        let mut model = Model::new(None, "compose");
        model.prefs = serde_json::json!({"shortcut_bar":"standard"});
        model.language = 0;
        model.agent = 0;
        model.mode = 0;
        model.paste("修理 a long line\nKeep my draft.");
        for (w, h, split) in [
            (120, 32, true),
            (46, 56, false),
            (80, 24, true),
            (76, 52, false),
            (32, 12, false),
            (20, 8, false),
        ] {
            (model.w, model.h) = (w, h);
            model.reveal_compose_focus();
            let layout = model.compose_layout();
            assert_eq!(layout.options.x > layout.fields[TASK].x, split);
            for n in TASK..=START {
                assert_eq!(model.compose_focus, n);
                let field = model.compose_layout().fields[n];
                let y = field.y - model.compose_offset(&layout);
                assert!(
                    (2..model.footer_top() - 1).contains(&y),
                    "{w}×{h} field {n}"
                );
                model.view();
                model.key(KeyEvent::from(K::Tab)).unwrap();
            }
            assert_eq!(model.draft, "修理 a long line\nKeep my draft.");
        }
    }

    #[test]
    fn mouse_targets_and_keyboard_use_the_same_fields() {
        let mut model = Model::new(None, "compose");
        model.language = 0;
        model.agent = 0;
        model.mode = 0;
        model.w = 108;
        model.h = 32;
        model.prefs = serde_json::json!({});
        model.paste("修理a problem");
        let layout = model.compose_layout();
        let (_, editor) = layout.editor_view(0, model.footer_top() - 1).unwrap();
        let click = MouseEventKind::Down(MouseButton::Left);
        model.mouse(click, editor.x + 2, editor.y).unwrap();
        model.paste("好");
        assert_eq!(model.draft, "修好理a problem");
        let agent = layout.fields[AGENT];
        model.mouse(click, agent.x, agent.y).unwrap();
        assert_eq!(model.compose_focus, AGENT);
        assert_eq!(model.agent, 1);
        model.key(KeyEvent::from(K::Left)).unwrap();
        assert_eq!(model.agent, 0);
        let name = layout.fields[NAME];
        model.mouse(click, name.x, name.y).unwrap();
        assert!(model.focus == Focus::Name);
        model.paste("修理");
        model.key(KeyEvent::from(K::Enter)).unwrap();
        assert_eq!(model.name, "修理");
        let skill = layout.fields[SKILL];
        model.mouse(click, skill.x, skill.y).unwrap();
        assert_eq!(model.screen, "vibe");
        model.key(KeyEvent::from(K::Esc)).unwrap();
        assert_eq!(model.screen, "compose");
        assert_eq!(model.draft, "修好理a problem");
        model.draft.clear();
        model.compose_focus = START;
        model.key(KeyEvent::from(K::Right)).unwrap();
        assert_eq!(model.compose_focus, START);
        assert!(model.key(KeyEvent::from(K::Enter)).is_err());
        assert_eq!(model.compose_focus, TASK);
    }
}
