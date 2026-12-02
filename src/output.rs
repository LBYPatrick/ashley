use std::io::{self, IsTerminal};
use unicode_width::UnicodeWidthStr;
fn styled(text: &str, code: &str, tty: bool) -> String {
    if tty
        && ["NO_COLOR", "ASHLEY_NO_COLOR"]
            .iter()
            .all(|k| std::env::var(k).unwrap_or_default().is_empty())
        && std::env::var("TERM").as_deref() != Ok("dumb")
    {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.into()
    }
}
fn style(s: &str, c: &str) -> String {
    styled(s, c, io::stdout().is_terminal())
}
fn width(tty: bool) -> usize {
    if tty {
        crossterm::terminal::size().map_or(100, |s| usize::from(s.0).max(20))
    } else {
        100
    }
}
pub fn heading(s: &str) {
    println!("\n  {}\n", style(&format!("Ashley / {s}"), "1;36"))
}
pub fn section(s: &str) {
    println!("\n  {}", style(s, "1"))
}
pub fn success(s: &str) {
    println!("\n  {} {s}", style("✓", "32"))
}
fn wrapped(s: &str, w: usize) -> Vec<String> {
    let mut out = vec![];
    let stripped = String::from_utf8_lossy(&strip_ansi_escapes::strip(s)).into_owned();
    for line in stripped.split('\n') {
        let mut row = String::new();
        let mut len = 0;
        for c in line.chars() {
            let n = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
            if len + n > w {
                out.push(std::mem::take(&mut row));
                len = 0
            }
            row.push(c);
            len += n
        }
        out.push(row);
    }
    out
}
pub fn line(s: &str) {
    for l in wrapped(s, width(io::stdout().is_terminal()) - 4) {
        println!("  {l}")
    }
}
pub fn field(k: &str, v: &str) {
    let value = if v.is_empty() {
        "—".into()
    } else {
        v.replace(&format!("{}/", crate::agents::home().display()), "~/")
    };
    line(&format!("{k:<12} {value}"))
}
pub fn error(s: &str) {
    let tty = io::stderr().is_terminal();
    eprintln!("\n  {}", styled("Error", "1;31", tty));
    for l in wrapped(s, width(tty) - 4) {
        eprintln!("  {l}")
    }
    eprintln!()
}
pub fn table(headers: &[&str], rows: &[Vec<String>]) {
    let cleaned: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|v| String::from_utf8_lossy(&strip_ansi_escapes::strip(v)).into_owned())
                .collect()
        })
        .collect();
    let rows = cleaned.as_slice();
    let w = width(io::stdout().is_terminal());
    let cols: Vec<_> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            rows.iter()
                .map(|r| r[i].width())
                .fold(h.width(), usize::max)
        })
        .collect();
    let total = cols.iter().sum::<usize>() + 2 * cols.len();
    if total > w && cols.len() == 2 && cols[0] < w / 3 {
        line(&format!("{:<n$}  {}", headers[0], headers[1], n = cols[0]));
        for r in rows {
            for (i, l) in textwrap::wrap(
                &r[1],
                textwrap::Options::new((w - cols[0] - 6).max(10))
                    .wrap_algorithm(textwrap::WrapAlgorithm::FirstFit)
                    .word_splitter(textwrap::WordSplitter::NoHyphenation),
            )
            .iter()
            .enumerate()
            {
                line(&format!(
                    "{:<n$}  {l}",
                    if i == 0 { &r[0] } else { "" },
                    n = cols[0]
                ))
            }
        }
        return;
    }
    if total > w {
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                println!()
            }
            for (h, v) in headers.iter().zip(r) {
                field(h, v)
            }
        }
        return;
    }
    let render = |row: &[&str]| {
        row.iter()
            .zip(&cols)
            .map(|(v, n)| format!("{v}{}", " ".repeat(n - v.width())))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
    };
    println!("  {}", style(&render(headers), "1"));
    for r in rows {
        println!(
            "  {}",
            render(&r.iter().map(String::as_str).collect::<Vec<_>>())
        )
    }
}
