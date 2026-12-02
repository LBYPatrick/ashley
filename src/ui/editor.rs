use crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

/// Byte offset at a UTF-8 character boundary. An absent offset follows the end.
#[derive(Default)]
pub struct Caret(Option<usize>);
impl Caret {
    pub fn end(&mut self) {
        self.0 = None
    }
    pub fn set(&mut self, index: usize) {
        self.0 = Some(index);
    }
    pub fn index(&self, text: &str) -> usize {
        self.0
            .filter(|&i| text.is_char_boundary(i))
            .unwrap_or(text.len())
    }
    pub fn insert(&mut self, text: &mut String, s: &str) {
        let i = self.index(text);
        text.insert_str(i, s);
        self.0 = Some(i + s.len());
    }
    pub fn edit(&mut self, text: &mut String, key: KeyEvent, multiline: bool) -> bool {
        let i = self.index(text);
        let before = &text[..i];
        let after = &text[i..];
        let prev = before.char_indices().next_back().map_or(0, |(i, _)| i);
        let next = i + after.chars().next().map_or(0, char::len_utf8);
        let left = before.rfind('\n').map_or(0, |n| n + 1);
        let right = i + after.find('\n').unwrap_or(after.len());
        let ctrl = key.modifiers.contains(M::CONTROL);
        let new = match key.code {
            K::Home => left,
            K::End => right,
            K::Char('a') if ctrl => left,
            K::Char('e') if ctrl => right,
            K::Left if ctrl => {
                let before = before.trim_end_matches(char::is_whitespace);
                before
                    .rfind(char::is_whitespace)
                    .map_or(0, |p| p + before[p..].chars().next().unwrap().len_utf8())
            }
            K::Left => prev,
            K::Right => next,
            K::Char('b') if ctrl => prev,
            K::Char('f') if ctrl => next,
            K::Up | K::Down if multiline => {
                let column = text[left..i].chars().count();
                let (start, end) = if key.code == K::Up {
                    if left == 0 {
                        return true;
                    }
                    let end = left - 1;
                    (text[..end].rfind('\n').map_or(0, |n| n + 1), end)
                } else {
                    if right == text.len() {
                        return true;
                    }
                    let start = right + 1;
                    (
                        start,
                        start + text[start..].find('\n').unwrap_or(text.len() - start),
                    )
                };
                start
                    + text[start..end]
                        .char_indices()
                        .nth(column)
                        .map_or(end - start, |(i, _)| i)
            }
            K::Backspace => {
                text.replace_range(prev..i, "");
                prev
            }
            K::Delete => {
                text.replace_range(i..next, "");
                i
            }
            K::Char('k') if ctrl => {
                text.replace_range(i..right, "");
                i
            }
            K::Char('u') if ctrl => {
                text.replace_range(left..i, "");
                left
            }
            K::Char(c) if !ctrl => {
                self.insert(text, &c.to_string());
                return true;
            }
            K::Enter if multiline => {
                self.insert(text, "\n");
                return true;
            }
            _ => return false,
        };
        self.0 = Some(new);
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insert_at_previous_unicode_character() {
        let mut s = "one\n二三".to_owned();
        let mut c = Caret::default();
        c.edit(&mut s, KeyEvent::from(K::Left), true);
        c.insert(&mut s, "字");
        assert_eq!(s, "one\n二字三");
        c.edit(&mut s, KeyEvent::from(K::Backspace), true);
        assert_eq!(s, "one\n二三");
    }
}
