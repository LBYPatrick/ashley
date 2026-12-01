//! Parse options accepted by commands that used Go's flag.FlagSet.
use std::collections::BTreeMap;
#[derive(Clone, Copy)]
enum Kind {
    Bool,
    Integer,
    Text,
}
use Kind::*;
struct Flag(&'static str, &'static str, Kind, &'static str, &'static str);
pub struct Parsed<'a> {
    pub values: BTreeMap<String, String>,
    pub args: &'a [String],
}
impl Parsed<'_> {
    pub fn text(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }
    pub fn number(&self, key: &str, default: i64) -> i64 {
        self.text(key).parse().unwrap_or(default)
    }
    pub fn boolean(&self, key: &str) -> bool {
        self.text(key) == "true"
    }
}
fn flags(scope: &str) -> Vec<Flag> {
    let mut f = match scope {
        "update" => vec![
            Flag("branch", "branch", Text, "main", "Release channel (main)"),
            Flag(
                "check",
                "check",
                Bool,
                "false",
                "Check latest release without changing files",
            ),
            Flag(
                "install-dir",
                "install-dir",
                Text,
                "",
                "Install into a directory instead of replacing this executable",
            ),
            Flag(
                "skip-tools",
                "skip-tools",
                Bool,
                "false",
                "Do not upgrade agent CLIs",
            ),
            Flag(
                "version",
                "version",
                Text,
                "",
                "Install a specific release version",
            ),
        ],
        "sessions" => vec![
            Flag("json", "json", Bool, "false", "Print JSON"),
            Flag("list", "list", Bool, "false", "Print sessions"),
            Flag("clean", "clean", Bool, "false", "Remove exited sessions"),
            Flag("sort", "sort", Text, "time", "Sort by time or skill"),
            Flag("search", "search", Text, "", "Search session text"),
            Flag(
                "cwd",
                "cwd",
                Text,
                "",
                "Filter by working directory substring",
            ),
        ],
        "history show" | "history stats" => vec![
            Flag("skill", "skill", Text, "", "Filter by skill"),
            Flag("agent", "agent", Text, "", "Filter by coding agent"),
            Flag(
                "cwd",
                "cwd",
                Text,
                "",
                "Filter by working directory substring",
            ),
            Flag("json", "json", Bool, "false", "Print JSON"),
        ],
        "history clear" => vec![Flag(
            "yes",
            "yes",
            Bool,
            "false",
            "Delete all entries without prompting",
        )],
        _ => vec![],
    };
    if scope == "history show" {
        f.extend([
            Flag(
                "search",
                "search",
                Text,
                "",
                "Search skill, question, or directory",
            ),
            Flag("s", "search", Text, "", "Search"),
            Flag("limit", "limit", Integer, "20", "Maximum entries"),
            Flag("n", "limit", Integer, "20", "Maximum entries"),
            Flag("offset", "offset", Integer, "0", "Entries to skip"),
        ])
    }
    f.sort_by_key(|s| s.0);
    f
}
fn usage(scope: &str, f: &[Flag], defaults: &BTreeMap<String, String>) {
    eprintln!("Usage of {scope}:");
    for Flag(key, canonical, kind, _, description) in f {
        let ty = match kind {
            Bool => "",
            Integer => " int",
            Text => " string",
        };
        let default = &defaults[*canonical];
        let suffix = match kind {
            Text if !default.is_empty() => format!(" (default {default:?})"),
            Integer if default != "0" => format!(" (default {default})"),
            _ => String::new(),
        };
        let indent = if key.len() == 1 && ty.is_empty() {
            "\t"
        } else {
            "\n    \t"
        };
        eprintln!("  -{key}{ty}{indent}{description}{suffix}");
    }
}
fn integer(value: &str) -> Result<String, &'static str> {
    let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value);
    if unsigned.starts_with(['-', '+']) {
        return Err("parse error");
    }
    let lower = unsigned.to_ascii_lowercase();
    let (base, digits) = if let Some(d) = lower.strip_prefix("0x") {
        (16, d)
    } else if let Some(d) = lower.strip_prefix("0b") {
        (2, d)
    } else if let Some(d) = lower.strip_prefix("0o") {
        (8, d)
    } else if unsigned.starts_with('0') && unsigned.len() > 1 {
        (8, unsigned)
    } else {
        (10, unsigned)
    };
    let prefix = unsigned.len() != digits.len();
    let mut previous_digit = prefix;
    for c in digits.chars() {
        if c == '_' && previous_digit {
            previous_digit = false;
        } else if c.is_digit(base) {
            previous_digit = true;
        } else {
            return Err("parse error");
        }
    }
    if !previous_digit || digits.is_empty() {
        return Err("parse error");
    }
    let n =
        u64::from_str_radix(&digits.replace('_', ""), base).map_err(|_| "value out of range")?;
    let signed = if value.starts_with('-') {
        -i128::from(n)
    } else {
        i128::from(n)
    };
    i64::try_from(signed)
        .map(|i| i.to_string())
        .map_err(|_| "value out of range")
}
pub fn parse<'a>(scope: &str, args: &'a [String]) -> Result<Option<Parsed<'a>>, String> {
    let flags = flags(scope);
    let mut values: BTreeMap<String, String> =
        flags.iter().map(|f| (f.1.into(), f.3.into())).collect();
    if scope == "update" {
        values.insert(
            "install-dir".into(),
            std::env::var("ASHLEY_INSTALL_DIR").unwrap_or_default(),
        );
    }
    let defaults = values.clone();
    let fail = |msg: String| {
        eprintln!("{msg}");
        usage(scope, &flags, &defaults);
        msg
    };
    let mut pos = 0;
    while let Some(arg) = args.get(pos) {
        if arg == "--" {
            pos += 1;
            break;
        }
        if arg == "-" || !arg.starts_with('-') {
            break;
        }
        let raw = arg
            .strip_prefix("--")
            .or_else(|| arg.strip_prefix('-'))
            .unwrap();
        if raw.starts_with(['-', '=']) {
            return Err(fail(format!("bad flag syntax: {arg}")));
        }
        let (key, inline) = raw
            .split_once('=')
            .map_or((raw, None), |(k, v)| (k, Some(v)));
        if matches!(key, "h" | "help") {
            usage(scope, &flags, &defaults);
            return Ok(None);
        }
        let f = flags
            .iter()
            .find(|f| f.0 == key)
            .ok_or_else(|| fail(format!("flag provided but not defined: -{key}")))?;
        pos += 1;
        let val = if let Some(s) = inline {
            s
        } else if matches!(f.2, Bool) {
            "true"
        } else {
            let s = args
                .get(pos)
                .ok_or_else(|| fail(format!("flag needs an argument: -{key}")))?;
            pos += 1;
            s
        };
        let normalized = match f.2 {
            Text => val.into(),
            Integer => integer(val)
                .map_err(|e| fail(format!("invalid value {val:?} for flag -{key}: {e}")))?,
            Bool => match val {
                "1" | "true" | "True" | "TRUE" | "t" | "T" => "true",
                "0" | "false" | "False" | "FALSE" | "f" | "F" => "false",
                _ => {
                    return Err(fail(format!(
                        "invalid boolean value {val:?} for -{key}: parse error"
                    )));
                }
            }
            .into(),
        };
        values.insert(f.1.into(), normalized);
    }
    Ok(Some(Parsed {
        values,
        args: &args[pos..],
    }))
}
