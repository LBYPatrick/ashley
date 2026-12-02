use serde_json::Value;
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Base,
    Bold,
    Muted,
    Accent,
    Border,
    Selected,
    Panel,
    PanelMuted,
    PanelKey,
    Cursor,
    Terminal,
    Custom(usize),
}
use Style::*;
impl Style {
    fn index(self) -> usize {
        match self {
            Base => 0,
            Bold => 1,
            Muted => 2,
            Accent => 3,
            Border => 4,
            Selected => 5,
            Panel => 6,
            PanelMuted => 7,
            PanelKey => 8,
            Cursor => 9,
            Terminal => 10,
            Custom(i) => i,
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) w: usize,
    pub(super) h: usize,
}
impl Rect {
    pub(super) fn new(x: usize, y: usize, w: usize, h: usize) -> Self {
        Self { x, y, w, h }
    }
}
struct VisualLine {
    text: String,
    number: Option<usize>,
    start: usize,
}
struct VisualText {
    lines: Vec<VisualLine>,
    cursor: (usize, usize),
    top: usize,
}
fn visual_text(value: &str, caret: usize, width: usize, h: usize, focused: bool) -> VisualText {
    let mut lines = Vec::new();
    let mut offset = 0;
    let mut cursor = (0, 0);
    let options = textwrap::Options::new(width)
        .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
        .word_splitter(textwrap::WordSplitter::NoHyphenation);
    for (n, line) in value.split('\n').enumerate() {
        let mut source = 0;
        let wraps = textwrap::wrap(line, &options);
        for (j, part) in wraps.iter().enumerate() {
            let start = source + line[source..].find(part.as_ref()).unwrap_or(0);
            let end = start + part.len();
            if caret >= offset + start && caret <= offset + line.len() {
                let col = line[start..(caret - offset).min(end)].width();
                cursor = (lines.len(), col);
            }
            lines.push(VisualLine {
                text: part.to_string(),
                number: (j == 0).then_some(n + 1),
                start: offset + start,
            });
            source = end;
        }
        offset += line.len() + 1;
    }
    if cursor.1 >= width && focused {
        lines.insert(
            cursor.0 + 1,
            VisualLine {
                text: String::new(),
                number: None,
                start: caret,
            },
        );
        cursor = (cursor.0 + 1, 0);
    }
    let top = (cursor.0 + 1).saturating_sub(h);
    VisualText { lines, cursor, top }
}
pub struct Frame {
    pub w: usize,
    pub h: usize,
    cells: Vec<(char, Style)>,
    clusters: HashMap<usize, String>,
    styles: Vec<String>,
    fg: Rgb,
    bg: Rgb,
    accent: Rgb,
    chart_accent: Rgb,
    chart_title: Rgb,
    surface: Rgb,
    panel: Rgb,
    mono: bool,
    light: bool,
}
type Rgb = [u8; 3];
fn rgb(s: &str) -> Rgb {
    let c = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}
fn blend(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| (a[i] as f64 * t + b[i] as f64 * (1.0 - t)) as u8)
}
fn mono(c: Rgb, monochrome: bool) -> Rgb {
    if !monochrome {
        return c;
    }
    let g = (0.2126 * f64::from(c[0]) + 0.7152 * f64::from(c[1]) + 0.0722 * f64::from(c[2])).round()
        as u8;
    [g; 3]
}
fn ansi(fg: Rgb, bg: Rgb, attr: &str) -> String {
    // termenv converts each byte through a normalized floating-point color.
    let channel = |v: u8| ((v as f64 * (1.0 / 255.0)) * 255.0) as u8;
    let [r, g, b] = fg.map(channel);
    let [x, y, z] = bg.map(channel);
    format!("\x1b[0;{attr}38;2;{r};{g};{b};48;2;{x};{y};{z}m")
}
impl Frame {
    pub fn new(w: usize, h: usize, palettes: &Value, theme: &Value, monochrome: bool) -> Self {
        let light = theme["mode"] == "light"
            || (theme["mode"] != "dark"
                && std::env::var("COLORFGBG")
                    .ok()
                    .and_then(|s| s.split(';').next_back()?.parse::<u8>().ok())
                    .is_some_and(|c| c > 6 && c != 8));
        let mode = if light { "light" } else { "dark" };
        let preset = theme["preset"].as_str().unwrap_or("blue");
        let p = palettes
            .get(format!("{mode}-{preset}"))
            .unwrap_or(&palettes["dark-blue"]);
        let color = |k: &str| rgb(p[k].as_str().unwrap_or(""));
        let bg = color("surface");
        let accent = mono(color("accent"), monochrome);
        let panel = mono(color("panel"), monochrome);
        let contrast = if light { [0; 3] } else { [255; 3] };
        let fg = blend(contrast, bg, 0.87);
        let gray = blend(contrast, bg, 0.6);
        let styles = [
            ansi(fg, bg, ""),
            ansi(fg, bg, "1;"),
            ansi(gray, bg, ""),
            ansi(accent, bg, "1;"),
            ansi(color("surface-lighten-2"), bg, ""),
            ansi(fg, blend(accent, bg, 0.2), "1;"),
            ansi(fg, panel, ""),
            ansi(gray, panel, ""),
            ansi(accent, panel, ""),
            ansi(fg, panel, "7;"),
            "\x1b[0m".to_owned(),
        ];
        Self {
            w,
            h,
            cells: vec![(' ', Base); w * h],
            clusters: HashMap::new(),
            styles: styles.to_vec(),
            fg,
            bg,
            accent,
            chart_accent: color("accent"),
            chart_title: mono(color("accent-lighten-1"), monochrome),
            panel,
            surface: mono(color("surface-lighten-1"), monochrome),
            mono: monochrome,
            light,
        }
    }
    pub(super) fn appearance(&self) -> &'static str {
        if self.light { "light" } else { "dark" }
    }

    fn dialog_foreground(&self) -> Rgb {
        let rgb = self.panel.map(|c| {
            let s = f64::from(c) / 255.;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        });
        let lum = rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
        if (lum + 0.05) / 0.05 >= 1.05 / (lum + 0.05) {
            [0; 3]
        } else {
            [255; 3]
        }
    }
    pub fn dialog_style(&mut self, bold: bool) -> Style {
        self.custom(
            self.dialog_foreground(),
            self.panel,
            if bold { "1;" } else { "" },
        )
    }
    pub fn dialog_cursor(&mut self) -> Style {
        self.custom(self.dialog_foreground(), self.panel, "7;")
    }
    pub fn colors(&self) -> (String, String) {
        fn hex([r, g, b]: Rgb) -> String {
            format!("#{r:02x}{g:02x}{b:02x}")
        }
        (hex(self.fg), hex(self.bg))
    }
    pub fn dialog_focus(&mut self) -> Style {
        self.custom(self.panel, self.dialog_foreground(), "1;")
    }
    fn custom(&mut self, fg: Rgb, bg: Rgb, attr: &str) -> Style {
        let s = ansi(fg, bg, attr);
        let i = self.styles.iter().position(|v| v == &s).unwrap_or_else(|| {
            self.styles.push(s);
            self.styles.len() - 1
        });
        Custom(i)
    }
    pub fn chart_heading(&mut self) -> Style {
        self.custom(self.chart_title, self.bg, "1;")
    }
    pub fn chart_bar(&mut self, i: usize, n: usize) -> Style {
        let rgb = if n > 1 {
            super::analytics::shade(self.chart_accent, (i as f64 / (n - 1) as f64 - 0.5) * 70.)
        } else {
            self.chart_accent
        };
        self.custom(mono(rgb, self.mono), self.bg, "")
    }
    pub fn control(
        &mut self,
        selected: bool,
        focused: bool,
        surface: bool,
        swatch: Option<&str>,
    ) -> Style {
        let bg = if focused {
            blend(self.accent, self.bg, 0.18)
        } else if surface {
            self.surface
        } else {
            self.bg
        };
        let fg = swatch.map(|s| mono(rgb(s), self.mono)).unwrap_or_else(|| {
            if selected && !self.light {
                self.accent
            } else {
                self.fg
            }
        });
        self.custom(fg, bg, if selected { "1;" } else { "" })
    }
    pub fn selected_plain(&mut self) -> Style {
        self.custom(self.fg, blend(self.accent, self.bg, 0.2), "")
    }
    pub fn panel_bold(&mut self) -> Style {
        let panel = if self.mono {
            mono(self.panel, true)
        } else {
            self.panel
        };
        self.custom(self.fg, panel, "1;")
    }
    pub fn scrollbar(&mut self, x: usize, y: usize, height: usize, total: usize, offset: usize) {
        if height == 0 || total <= height {
            return;
        }
        let thumb = (height * height) as f64 / total as f64;
        let thumb = thumb.max(1.0);
        let start =
            (8.0 * (height as f64 - thumb) * offset as f64 / (total - height) as f64) as usize;
        let end = start + (thumb * 8.0).ceil() as usize;
        let color = blend(self.accent, self.bg, 0.25);
        let bar = self.custom(self.fg, color, "");
        let top = self.custom(color, self.bg, "");
        let bottom = self.custom(color, self.bg, "7;");
        let cap = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", " "];
        for i in 0..height {
            let (s, st) = if i == end / 8 && !end.is_multiple_of(8) {
                (cap[7 - end % 8], bottom)
            } else if i == start / 8 && !start.is_multiple_of(8) {
                (cap[7 - start % 8], top)
            } else if i >= start / 8 && i < end / 8 {
                (" ", bar)
            } else {
                (" ", Base)
            };
            self.put(x, y + i, s, st)
        }
    }
    pub fn put(&mut self, mut x: usize, y: usize, s: &str, style: Style) {
        if y >= self.h {
            return;
        }
        for glyph in s.graphemes(true) {
            let n = glyph.width();
            if n == 0 {
                continue;
            }
            if x + n > self.w {
                break;
            }
            let i = y * self.w + x;
            let c = glyph.chars().next().unwrap();
            self.cells[i] = (c, style);
            if glyph.len() > c.len_utf8() {
                self.clusters.insert(i, glyph.to_owned());
            } else {
                self.clusters.remove(&i);
            }

            for dx in 1..n {
                self.clusters.remove(&(i + dx));
                self.cells[i + dx] = ('\0', style)
            }
            x += n;
        }
    }
    pub fn clip(&mut self, x: usize, y: usize, w: usize, s: &str, style: Style) {
        let mut width = 0;
        let mut end = 0;
        for g in s.graphemes(true) {
            width += g.width();
            if width > w {
                break;
            }
            end += g.len();
        }
        self.put(x, y, &s[..end], style)
    }
    pub fn line(&mut self, x: usize, y: usize, w: usize, s: &str, style: Style) {
        let mut text = String::new();
        let mut used = 0;
        if UnicodeWidthStr::width(s) <= w {
            self.put(x, y, s, style);
            return;
        }
        for c in s.graphemes(true) {
            let cw = c.width();
            if used + cw >= w {
                break;
            }
            used += cw;
            text.push_str(c)
        }
        if w > 0 {
            text.push('…');
            self.put(x, y, &text, style)
        }
    }
    pub fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, style: Style) {
        for row in y..(y + h).min(self.h) {
            for col in x..(x + w).min(self.w) {
                self.clusters.remove(&(row * self.w + col));
                self.cells[row * self.w + col] = (' ', style)
            }
        }
    }
    pub fn section(&mut self, x: usize, y: usize, w: usize, s: &str) {
        self.put(x, y, &"─".repeat(w), Border);
        self.line(x, y, w, &format!("{s}  "), Bold)
    }
    pub fn box_at(&mut self, x: usize, y: usize, w: usize, h: usize, style: Style) {
        if w < 2 || h < 2 {
            return;
        }
        self.put(x, y, &format!("╭{}╮", "─".repeat(w - 2)), style);
        for row in y + 1..y + h - 1 {
            self.put(x, row, "│", style);
            self.put(x + w - 1, row, "│", style)
        }
        self.put(x, y + h - 1, &format!("╰{}╯", "─".repeat(w - 2)), style)
    }
    pub(super) fn editor_hit(
        rect: Rect,
        value: &str,
        caret: usize,
        focused: bool,
        x: usize,
        y: usize,
    ) -> usize {
        let visual = visual_text(value, caret, rect.w, rect.h, focused);
        let row = y.saturating_sub(rect.y).min(rect.h.saturating_sub(1));
        let Some(line) = visual.lines.get(visual.top + row) else {
            return value.len();
        };
        let mut col = 0;
        let wanted = x.saturating_sub(rect.x);
        for (i, ch) in line.text.grapheme_indices(true) {
            col += ch.width();
            if col > wanted {
                return line.start + i;
            }
        }
        line.start + line.text.len()
    }
    pub fn editor(
        &mut self,
        Rect { x, y, w, h }: Rect,
        value: &str,
        caret: usize,
        focused: bool,
        numbered: bool,
    ) {
        let gutter = if numbered { 4 } else { 0 };
        let width = w.saturating_sub(gutter).max(1);
        let VisualText { lines, cursor, top } = visual_text(value, caret, width, h, focused);
        self.fill(x, y, w, h, Panel);
        for (i, line) in lines.iter().skip(top).take(h).enumerate() {
            if numbered && let Some(n) = line.number {
                self.put(x, y + i, &format!(" {n:2} "), Muted)
            }
            self.clip(x + gutter, y + i, width, &line.text, Panel);
        }
        if focused && cursor.0 < top + h {
            let glyph = value[caret..]
                .graphemes(true)
                .next()
                .filter(|s| *s != "\n")
                .unwrap_or(" ");
            self.put(x + gutter + cursor.1, y + cursor.0 - top, glyph, Cursor);
        }
    }
    pub fn text(&mut self, Rect { x, y, w, h }: Rect, s: &str, offset: usize, style: Style) {
        for (i, line) in textwrap::wrap(s, w.max(1))
            .into_iter()
            .skip(offset)
            .take(h)
            .enumerate()
        {
            self.put(x, y + i, &line, style)
        }
    }
    #[cfg(test)]
    pub(super) fn cells(&self) -> Vec<Vec<(char, &str)>> {
        self.cells
            .chunks(self.w)
            .map(|r| {
                r.iter()
                    .map(|(c, s)| (*c, self.styles[s.index()].as_str()))
                    .collect()
            })
            .collect()
    }
    pub fn rows(&self) -> Vec<String> {
        self.cells
            .chunks(self.w)
            .enumerate()
            .map(|(y, row)| {
                let mut out = String::new();
                let mut prev = None;
                for (x, &(c, s)) in row.iter().enumerate() {
                    if c == '\0' {
                        continue;
                    }
                    if prev != Some(s) {
                        out.push_str(&self.styles[s.index()]);
                        prev = Some(s)
                    }
                    if let Some(g) = self.clusters.get(&(y * self.w + x)) {
                        out.push_str(g);
                    } else {
                        out.push(c);
                    }
                }
                out.push_str("\x1b[0m");
                out
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_unicode_graphemes_and_clips_at_cell_boundaries() {
        let mut f = Frame::new(
            10,
            1,
            &serde_json::Value::Null,
            &serde_json::Value::Null,
            false,
        );
        f.put(0, 0, "e\u{301}👩‍💻日a", Base);
        assert!(f.rows()[0].contains("e\u{301}👩‍💻日a"));
        f.fill(0, 0, 10, 1, Panel);
        f.clip(0, 0, 1, "👩‍💻", Bold);
        assert!(!f.rows()[0].contains('👩'));
    }
}
