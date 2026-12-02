use std::{collections::HashSet, path::PathBuf};

fn statements(content: &str, fish: bool) -> Vec<String> {
    let mut result = vec![];
    let mut current = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;
    let mut depth = 0usize;
    let mut chars = content.chars().peekable();
    while let Some(ch) = chars.next() {
        if comment {
            if ch != '\n' {
                continue;
            }
            comment = false;
        }
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\'
            && (quote != Some('\'') || (fish && matches!(chars.peek(), Some('\'' | '\\'))))
        {
            current.push(ch);
            escaped = true;
            continue;
        }
        if quote.is_some() {
            current.push(ch);
            if quote == Some(ch) {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '#' if current.is_empty() || current.ends_with([' ', '\t', '\n', ';', '(']) => {
                comment = true;
                continue;
            }
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ';' | '\n' if depth == 0 => {
                if !current.trim().is_empty() {
                    result.push(current.trim().into());
                }
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    if !current.trim().is_empty() {
        result.push(current.trim().into());
    }
    result
}
fn words(input: &str, home: &str, pnpm: &str, fish: bool) -> Vec<String> {
    let mut result = vec![];
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(&next) = chars.peek()
            && (quote.is_none()
                || (quote == Some('"') && matches!(next, '$' | '`' | '"' | '\\' | '\n'))
                || (fish && quote == Some('\'') && matches!(next, '\'' | '\\')))
        {
            chars.next();
            if next != '\n' {
                word.push(next);
                started = true;
            }
            continue;
        }
        if quote == Some(ch) {
            quote = None;
            continue;
        }
        if quote.is_none() && matches!(ch, '\'' | '"') {
            quote = Some(ch);
            started = true;
            continue;
        }
        if quote.is_none() && ch.is_whitespace() {
            if started {
                result.push(std::mem::take(&mut word));
            }
            started = false;
            continue;
        }
        if ch == '$' && quote != Some('\'') {
            let mut name = String::new();
            if chars.peek() == Some(&'{') {
                let mut braced = chars.clone();
                braced.next();
                if braced.clone().any(|c| c == '}') {
                    for c in braced.by_ref() {
                        if c == '}' {
                            break;
                        }
                        name.push(c);
                    }
                    chars = braced;
                }
            } else {
                while let Some(&c) = chars.peek() {
                    if !c.is_ascii_alphanumeric() && c != '_' {
                        break;
                    }
                    name.push(c);
                    chars.next();
                }
            }
            match name.as_str() {
                "PATH" | "path" | "PATH-" => {}
                p if p.starts_with("PATH:") => {}
                "HOME" if !home.is_empty() => word.push_str(home),
                "PNPM_HOME" if !pnpm.is_empty() => word.push_str(pnpm),
                _ => word.push('\0'),
            }
        } else if ch == '~'
            && quote.is_none()
            && (word.is_empty() || word.ends_with(':'))
            && matches!(chars.peek(), None | Some('/'))
        {
            word.push_str(home);
        } else {
            word.push(ch);
        }
        started = true;
    }
    if started {
        result.push(word);
    }
    result
}

pub(super) fn existing(
    home: &str,
    pnpm: &str,
    shell: &str,
    content: &str,
) -> (HashSet<PathBuf>, bool) {
    let mut paths = HashSet::new();
    let mut pnpm = pnpm.to_string();
    let mut pnpm_set = false;
    let mut add = |word: &str| {
        for path in word.split(':') {
            let path = std::path::Path::new(path);
            if path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0) {
                paths.insert(super::clean(path));
            }
        }
    };
    for statement in statements(content, shell == "fish") {
        if shell == "fish" {
            let args = words(&statement, home, &pnpm, true);
            let Some((command, rest)) = args.split_first() else {
                continue;
            };
            if command == "fish_add_path"
                && !rest
                    .iter()
                    .any(|s| matches!(s.as_str(), "--dry-run" | "-n"))
            {
                for value in rest.iter().filter(|v| !v.starts_with('-')) {
                    add(value);
                }
            }
            if command == "set" {
                let n = rest.iter().take_while(|s| s.starts_with('-')).count();
                if rest[..n].iter().any(|s| {
                    matches!(s.as_str(), "--query" | "--erase")
                        || (!s.starts_with("--") && s.contains(['q', 'e']))
                }) {
                    continue;
                }
                match &rest[n..] {
                    [key, value, ..] if key == "PNPM_HOME" => {
                        pnpm_set = true;
                        pnpm = value.clone();
                    }
                    [key, values @ ..] if key == "PATH" => {
                        for value in values {
                            add(value);
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        let export = statement
            .strip_prefix("export")
            .filter(|tail| tail.starts_with([' ', '\t']));
        let assignment = export.map(str::trim_start).unwrap_or(&statement);
        let Some((key, rhs)) = assignment.split_once('=') else {
            continue;
        };
        let key = key.strip_suffix('+').unwrap_or(key);
        if key == "path" {
            if shell == "zsh"
                && let Some(array) = rhs.strip_prefix('(').and_then(|s| s.strip_suffix(')'))
            {
                for value in words(array, home, &pnpm, false) {
                    add(&value);
                }
            }
            continue;
        }
        if !matches!(key, "PNPM_HOME" | "PATH") {
            continue;
        }
        let values = words(rhs, home, &pnpm, false);
        if export.is_none() && values.len() > 1 {
            continue;
        }
        if key == "PNPM_HOME" {
            pnpm_set = true;
            pnpm = values.first().cloned().unwrap_or_default();
        } else if let Some(value) = values.first() {
            add(value);
        }
    }
    (paths, pnpm_set)
}
