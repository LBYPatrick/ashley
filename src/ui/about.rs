use super::frame::{Frame, Style, Style::*};
use super::{AGENTS, K, Model};
use unicode_width::UnicodeWidthStr;

const PROJECT_URL: &str = "https://github.com/LBYPatrick/ashley";

struct Line {
    x: usize,
    y: usize,
    width: usize,
    text: String,
    style: Style,
    copy_url: bool,
}

// A line with a bold section title gets a rule. Body text wraps before scrolling.
fn paragraph(
    lines: &mut Vec<Line>,
    x: usize,
    y: usize,
    width: usize,
    text: &str,
    style: Style,
) -> usize {
    let options = textwrap::Options::new(width.max(1))
        .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
        .word_splitter(textwrap::WordSplitter::NoHyphenation);
    let mut next = y;
    for part in textwrap::wrap(text, options) {
        lines.push(Line {
            x,
            y: next,
            width,
            text: part.into_owned(),
            style,
            copy_url: false,
        });
        next += 1;
    }
    next
}

impl Model {
    fn about_lines(&self) -> (Vec<Line>, usize) {
        let width = self.w.saturating_sub(6).clamp(12, 90);
        let x = self.w.saturating_sub(width) / 2;
        let mut lines = Vec::new();
        let inset = 2;
        let inner = width - inset * 2;
        let version = format!("v{}  ·  Rust", crate::VERSION.trim());
        let mut y = paragraph(&mut lines, x + inset, 1, inner, "Ashley", PanelKey);
        if inner >= "Ashley".width() + version.width() + 4 {
            paragraph(
                &mut lines,
                x + width - inset - version.width(),
                1,
                version.width(),
                &version,
                PanelMuted,
            );
        } else {
            y = paragraph(&mut lines, x + inset, y, inner, &version, PanelMuted);
        }
        let y = paragraph(
            &mut lines,
            x + inset,
            y + 1,
            inner,
            self.tr("Run coding agents with shared skills and resume their sessions."),
            Panel,
        );
        let hero_height = y + 1;
        let top = hero_height + 1;
        let side_by_side = width >= 76 && self.w >= self.h.saturating_mul(2);
        let left_width = if side_by_side { width * 2 / 5 } else { width };
        let mut row = paragraph(
            &mut lines,
            x,
            top,
            left_width,
            self.tr("Your installation"),
            Bold,
        );
        let agent = AGENTS[self.selected_choice(0)].1;
        let count = self
            .about_skill_count
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into());
        for (label, value) in [
            ("Default agent", agent),
            ("Available skills", count.as_str()),
        ] {
            let label = self.tr(label);
            if label.width() + value.width() + 2 <= left_width {
                paragraph(&mut lines, x, row, label.width(), label, Muted);
                row = paragraph(
                    &mut lines,
                    x + left_width - value.width(),
                    row,
                    value.width(),
                    value,
                    Base,
                );
            } else {
                row = paragraph(&mut lines, x, row, left_width, label, Muted);
                row = paragraph(&mut lines, x, row, left_width, value, Base);
            }
        }
        row = paragraph(
            &mut lines,
            x,
            row + 1,
            left_width,
            self.tr("Supported agents"),
            Bold,
        );
        let mut names = String::new();
        for (_, name) in AGENTS {
            if !names.is_empty() {
                if names.width() + 3 + name.width() > left_width {
                    row = paragraph(&mut lines, x, row, left_width, &names, Base);
                    names.clear();
                } else {
                    names.push_str(" · ");
                }
            }
            names.push_str(name);
        }
        row = paragraph(&mut lines, x, row, left_width, &names, Base);
        let (left, start, right_width) = if side_by_side {
            let offset = left_width + 4;
            (x + offset, top, width - offset)
        } else {
            (x, row + 1, width)
        };
        let row = paragraph(
            &mut lines,
            left,
            start,
            right_width,
            self.tr("Project"),
            Bold,
        );
        let first_link_line = lines.len();
        let row = paragraph(&mut lines, left, row, right_width, PROJECT_URL, Accent);
        let button = format!("[c] {}", self.tr("Copy URL"));
        let row = paragraph(&mut lines, left, row + 1, right_width, &button, PanelKey);
        for line in &mut lines[first_link_line..] {
            line.copy_url = true;
        }
        let row = paragraph(
            &mut lines,
            left,
            row + 1,
            right_width,
            self.tr("License"),
            Bold,
        );
        let row = paragraph(
            &mut lines,
            left,
            row,
            right_width,
            env!("CARGO_PKG_LICENSE"),
            Base,
        );
        paragraph(
            &mut lines,
            left,
            row,
            right_width,
            "Copyright (c) 2025 Ashley Contributors",
            Muted,
        );
        (lines, hero_height)
    }

    pub(super) fn about_copy_at(&self, x: usize, y: usize) -> bool {
        let height = self.about_viewport();
        if !(3..3 + height).contains(&y) {
            return false;
        }
        let (lines, _) = self.about_lines();
        let offset = self.scroll.min(
            lines
                .iter()
                .map(|l| l.y + 1)
                .max()
                .unwrap_or(0)
                .saturating_sub(height),
        );
        lines.iter().any(|line| {
            line.copy_url
                && line.y == y - 3 + offset
                && (line.x..line.x + line.text.width()).contains(&x)
        })
    }

    pub(super) fn copy_project_url(&mut self) {
        match super::activity::copy(PROJECT_URL) {
            Ok(message) if message == "Clipboard request sent to your terminal" => {
                self.notify(&message, "", None);
            }
            Ok(_) => self.notify("Project URL copied", "", None),
            Err(error) => self.notify("", "Could not copy project URL", Some(error.to_string())),
        }
    }

    fn about_viewport(&self) -> usize {
        self.footer_top().saturating_sub(4).max(1)
    }

    pub(super) fn about(&self, f: &mut Frame) {
        let (lines, hero_height) = self.about_lines();
        let length = lines.iter().map(|l| l.y + 1).max().unwrap_or(0);
        let height = self.about_viewport();
        let offset = self.scroll.min(length.saturating_sub(height));
        let top = 3;
        let hero = &lines[0];
        f.fill(
            hero.x - 2,
            top,
            hero.width + 4,
            hero_height.saturating_sub(offset).min(height),
            Panel,
        );
        for line in lines
            .iter()
            .filter(|l| (offset..offset + height).contains(&l.y))
        {
            let y = top + line.y - offset;
            if line.style == Bold && line.text.width() + 2 <= line.width {
                f.section(line.x, y, line.width, &line.text);
            } else {
                f.line(line.x, y, line.width, &line.text, line.style);
            }
        }
        f.scrollbar(f.w - 2, top, height, length, offset);
    }

    pub(super) fn about_scroll(&mut self, key: K, step: usize) -> bool {
        if !matches!(
            key,
            K::Up | K::Down | K::Char('j' | 'k') | K::PageUp | K::PageDown | K::Home | K::End
        ) {
            return false;
        }
        let height = self.about_viewport();
        let max = self
            .about_lines()
            .0
            .iter()
            .map(|l| l.y + 1)
            .max()
            .unwrap_or(0)
            .saturating_sub(height);
        let at = self.scroll.min(max);
        self.scroll = match key {
            K::Up | K::Char('k') => at.saturating_sub(step),
            K::Down | K::Char('j') => at.saturating_add(step).min(max),
            K::PageUp => at.saturating_sub(height),
            K::PageDown => (at + height).min(max),
            K::End => max,
            _ => 0,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_copy_targets_follow_wrapping_and_scroll() {
        let mut model = Model::new(None, "about");
        model.language = 0;
        (model.w, model.h) = (36, 13);
        let (lines, _) = model.about_lines();
        for line in lines.iter().filter(|line| line.copy_url) {
            model.scroll = line.y;
            let offset = model
                .scroll
                .min(lines.last().unwrap().y + 1 - model.about_viewport());
            let y = 3 + line.y - offset;
            assert!(model.about_copy_at(line.x, y));
            assert!(model.about_copy_at(line.x + line.text.width() - 1, y));
            assert!(!model.about_copy_at(line.x + line.text.width(), y));
        }
        assert!(!model.about_copy_at(3, 1));
    }

    #[test]
    fn about_reflows_and_scrolls_back_from_the_end() {
        let mut model = Model::new(None, "about");
        model.language = 0;
        model.prefs = serde_json::json!({"shortcut_bar": "standard"});
        for (w, h, columns) in [
            (112, 28, true),
            (46, 48, false),
            (36, 13, false),
            (20, 8, false),
        ] {
            (model.w, model.h) = (w, h);
            let (lines, _) = model.about_lines();
            let heading = |name| lines.iter().find(|line| line.text == name).unwrap();
            let agents = lines.iter().find(|line| line.style == Bold).unwrap();
            let project = heading("Project");
            assert_eq!(agents.y == project.y, columns);
            assert_eq!(agents.x < project.x, columns);
            assert!(lines.iter().all(|l| l.x + l.text.width() <= w));
            assert!(lines.iter().any(|l| l.text.contains(crate::VERSION.trim())));
            model.about_scroll(K::End, 1);
            let end = model.scroll;
            model.about_scroll(K::Up, 1);
            assert_eq!(model.scroll, end.saturating_sub(1));
            model.about_scroll(K::Home, 1);
            assert_eq!(model.scroll, 0);
        }
    }
}
