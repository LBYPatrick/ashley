//! Render cursor movement and redraws from a saved terminal session.
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
struct Screen<'a> {
    rows: BTreeMap<usize, BTreeMap<usize, (&'a str, usize)>>,
    x: usize,
    y: usize,
    bottom: usize,
    saved: (usize, usize),
}
impl<'a> Screen<'a> {
    fn write(&mut self, text: &'a str) {
        for glyph in text.graphemes(true) {
            let width = glyph.width();
            if width == 0 {
                continue;
            }
            let row = self.rows.entry(self.y).or_default();
            for col in self.x.saturating_sub(3)..self.x + width {
                if row.get(&col).is_some_and(|(_, w)| col + w > self.x) {
                    row.remove(&col);
                }
            }
            row.insert(self.x, (glyph, width));
            self.x += width;
            self.bottom = self.bottom.max(self.y);
        }
    }
    fn erase(&mut self, start: usize, end: usize) {
        if let Some(row) = self.rows.get_mut(&self.y) {
            row.retain(|&col, (_, width)| col >= end || col + *width <= start)
        }
    }
    fn csi(&mut self, params: &str, command: u8) {
        if !params.bytes().all(|b| b.is_ascii_digit() || b == b';') {
            return;
        }
        let mut params = params.split(';').map(|s| s.parse::<usize>().unwrap_or(0));
        let p = params.next().unwrap_or(0);
        let n = p.max(1);
        match command {
            b'A' => self.y = self.y.saturating_sub(n),
            b'B' => self.y = self.y.saturating_add(n).min(self.bottom + 1000),
            b'C' => self.x = self.x.saturating_add(n).min(16384),
            b'D' => self.x = self.x.saturating_sub(n),
            b'E' => {
                self.y = self.y.saturating_add(n).min(self.bottom + 1000);
                self.x = 0
            }
            b'F' => {
                self.y = self.y.saturating_sub(n);
                self.x = 0
            }
            b'G' => self.x = (n - 1).min(16384),
            b'H' | b'f' => {
                self.y = (n - 1).min(self.bottom + 1000);
                self.x = params.next().unwrap_or(1).saturating_sub(1).min(16384)
            }
            b'K' => match p {
                0 => self.erase(self.x, usize::MAX),
                1 => self.erase(0, self.x + 1),
                2 => {
                    self.rows.remove(&self.y);
                }
                _ => {}
            },
            b'J' => match p {
                0 => {
                    self.erase(self.x, usize::MAX);
                    self.rows.retain(|&row, _| row <= self.y);
                    self.bottom = self.y;
                }
                1 => {
                    self.erase(0, self.x + 1);
                    self.rows.retain(|&row, _| row >= self.y);
                }
                2 | 3 => {
                    self.rows.clear();
                    self.bottom = self.y
                }
                _ => {}
            },
            b's' => self.saved = (self.x, self.y),
            b'u' => (self.x, self.y) = self.saved,
            _ => {}
        }
    }
    fn finish(self) -> String {
        let mut text = String::new();
        for y in 0..=self.bottom {
            if y > 0 {
                text.push('\n')
            }
            let mut x = 0;
            if let Some(row) = self.rows.get(&y) {
                for (&col, &(glyph, width)) in row {
                    text.extend(std::iter::repeat_n(' ', col.saturating_sub(x)));
                    text.push_str(glyph);
                    x = col + width;
                }
            }
        }
        text.truncate(text.trim_end_matches('\n').len());
        text
    }
}
fn control(c: char) -> bool {
    c.is_control()
}
pub fn display_log(mut content: &str) -> String {
    let mut screen = Screen::default();
    while !content.is_empty() {
        let n = content.find(control).unwrap_or(content.len());
        screen.write(&content[..n]);
        content = &content[n..];
        let Some(c) = content.chars().next() else {
            break;
        };
        content = &content[c.len_utf8()..];
        match c {
            '\n' => {
                screen.y += 1;
                screen.x = 0;
                screen.bottom = screen.bottom.max(screen.y)
            }
            '\r' => screen.x = 0,
            '\x08' => screen.x = screen.x.saturating_sub(1),
            '\t' => screen.x = (screen.x / 8 + 1) * 8,
            '\x1b' | '\u{9b}' | '\u{9d}' | '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => {
                let cmd = if c == '\x1b' {
                    let Some(ch) = content.chars().next() else {
                        break;
                    };
                    content = &content[ch.len_utf8()..];
                    ch
                } else {
                    match c {
                        '\u{9b}' => '[',
                        '\u{9d}' => ']',
                        _ => 'P',
                    }
                };
                match cmd {
                    '[' => {
                        let Some(end) = content.bytes().position(|c| (0x40..=0x7e).contains(&c))
                        else {
                            break;
                        };
                        screen.csi(&content[..end], content.as_bytes()[end]);
                        content = &content[end + 1..];
                    }
                    ']' | 'P' | 'X' | '_' | '^' => {
                        let mut rest = content;
                        content = "";
                        while let Some(end) = rest.find(['\x07', '\x1b', '\u{9c}']) {
                            let suffix = &rest[end..];
                            if let Some(s) = suffix
                                .strip_prefix("\x1b\\")
                                .or_else(|| suffix.strip_prefix('\u{9c}'))
                                .or_else(|| suffix.strip_prefix('\x07'))
                            {
                                content = s;
                                break;
                            }
                            rest = &suffix[1..];
                        }
                    }
                    ' '..='/' => {
                        let Some(end) = content.bytes().position(|c| !(0x20..=0x2f).contains(&c))
                        else {
                            break;
                        };
                        if content.as_bytes()[end].is_ascii() {
                            content = &content[end + 1..];
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    screen.finish()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interprets_redraws_without_emitting_controls() {
        for (s, want) in [
            ("\x1b[31mred\x1b[0m\r\nnext\n", "red\nnext"),
            ("progress 10%\r\x1b[2Kdone\n", "done"),
            ("abc\x08D", "abD"),
            ("first\nold\x1b[1A\r\x1b[2Knew", "new\nold"),
            ("abc\rX\x1b[K", "X"),
            ("old\x1b[2J\x1b[Hnew", "new"),
            ("界界\rAB", "AB界"),
            ("a\tb", "a       b"),
            ("\x1b]0;malicious title\x07okay\x1b[?1049h", "okay"),
        ] {
            assert_eq!(display_log(s), want)
        }
    }
}
