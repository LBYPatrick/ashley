use super::{
    Frame, Model,
    frame::Style::{self, *},
};
use unicode_width::UnicodeWidthStr;

type Line = Vec<(String, Style)>;

impl Model {
    pub(super) fn analytics(&self, f: &mut Frame) {
        let total = self.stats["total"].as_u64().unwrap_or_default();
        let mut lines: Vec<Line> = vec![
            vec![(self.tr("◆ Analytics").into(), Accent)],
            vec![],
            vec![
                ("  ".into(), Base),
                (self.tr("Total invocations").into(), Muted),
                ("   ".into(), Terminal),
                (total.to_string(), Bold),
            ],
        ];
        if self.stats["top_skills"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            lines.extend([
                vec![],
                vec![(self.tr("No invocations recorded yet.").into(), Muted)],
            ]);
        }
        let agent_width = crate::agents::LABELS
            .map(str::len)
            .into_iter()
            .max()
            .unwrap();
        for (field, title) in [("top_skills", "Top skills"), ("by_agent", "By agent")] {
            let Some(rows) = self.stats[field].as_array().filter(|v| !v.is_empty()) else {
                continue;
            };
            lines.extend([vec![], vec![(self.tr(title).into(), f.chart_heading())]]);
            let max = rows
                .iter()
                .filter_map(|r| r["count"].as_u64())
                .max()
                .unwrap_or(1)
                .max(1);
            for (i, r) in rows.iter().enumerate() {
                let count = r["count"].as_u64().unwrap_or_default();
                let name = r["name"].as_str().unwrap_or("");
                let label = if field == "by_agent" {
                    format!("{:<agent_width$}", crate::agents::label(name))
                } else {
                    format!("{name:<12}")
                };
                let width = (count as f64 / max as f64 * 24.).round_ties_even().max(1.) as usize;
                lines.push(vec![
                    ("  ".into(), Base),
                    (label, Bold),
                    (" ".into(), Terminal),
                    ("█".repeat(width), f.chart_bar(i, rows.len())),
                    (" ".into(), Terminal),
                    (count.to_string(), Muted),
                ]);
            }
        }
        let width = f.w - 4;
        let height = self.reading_height();
        let rows: Vec<Line> = lines.into_iter().flat_map(|l| wrap(l, width)).collect();
        let offset = self.scroll.min(rows.len().saturating_sub(height));
        for (y, row) in rows.iter().skip(offset).take(height).enumerate() {
            let mut x = 2;
            for (s, style) in row {
                f.put(x, 3 + y, s, *style);
                x += s.width()
            }
        }
        f.scrollbar(f.w - 2, 3, height, rows.len(), offset);
    }
}

// Keep text styles when a chart row wraps on a narrow terminal.
fn wrap(line: Line, width: usize) -> Vec<Line> {
    let text = line.iter().map(|s| s.0.as_str()).collect::<String>();
    if text.width() <= width {
        return vec![line];
    }
    let mut spans = Vec::new();
    let mut end = 0;
    for (s, style) in &line {
        let start = end;
        end += s.len();
        spans.push((start..end, *style))
    }
    let mut consumed = 0;
    let mut rows = Vec::new();
    for slice in textwrap::wrap(
        &text,
        textwrap::Options::new(width)
            .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
            .word_splitter(textwrap::WordSplitter::NoHyphenation),
    ) {
        let start = consumed + text[consumed..].find(slice.as_ref()).unwrap_or(0);
        consumed = start + slice.len();
        rows.push(
            spans
                .iter()
                .filter_map(|(span, style)| {
                    let a = start.max(span.start);
                    let b = consumed.min(span.end);
                    (a < b).then(|| (text[a..b].into(), *style))
                })
                .collect(),
        )
    }
    rows
}

// Convert sRGB to CIELAB, adjust lightness, and convert back to sRGB.
pub(super) fn shade(rgb: [u8; 3], delta: f64) -> [u8; 3] {
    let [r, g, b] = rgb.map(|v| {
        let c = f64::from(v) / 255.;
        if c > 0.04045 {
            ((c + 0.055) / 1.055).powf(2.4)
        } else {
            c / 12.92
        }
    });
    let lab = |v: f64| {
        if v > 0.008856 {
            v.cbrt()
        } else {
            7.787 * v + 16. / 116.
        }
    };
    let x = lab((r * 41.24 + g * 35.76 + b * 18.05) / 95.047);
    let y = lab((r * 21.26 + g * 71.52 + b * 7.22) / 100.);
    let z = lab((r * 1.93 + g * 11.92 + b * 95.05) / 108.883);
    let next_y = (116. * y + delta) / 116.;
    let xyz = |v: f64, white: f64, slope: f64| {
        if v > 0.2068930344 {
            white * v.powi(3)
        } else {
            slope * (v - 16. / 116.)
        }
    };
    let nx = xyz(x - y + next_y, 0.95047, 0.122059);
    let ny = xyz(next_y, 1., 1. / 7.787);
    let nz = xyz(next_y - (y - z), 1.08883, 0.139827);
    [
        nx * 3.2406 - ny * 1.5372 - nz * 0.4986,
        -nx * 0.9689 + ny * 1.8758 + nz * 0.0415,
        nx * 0.0557 - ny * 0.2040 + nz * 1.0570,
    ]
    .map(|v| {
        let c = if v > 0.0031308 {
            1.055 * v.powf(1. / 2.4) - 0.055
        } else {
            v * 12.92
        };
        (c * 255.).clamp(0., 255.) as u8
    })
}
