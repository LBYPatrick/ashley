use super::{Catalog, Document, detect, prompt};
use crate::output;
use cap_std::{ambient_authority, fs::Dir};
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
};

fn checked_dir(value: &str) -> Result<PathBuf, String> {
    let path = std::path::absolute(if value.is_empty() { "." } else { value })
        .map_err(|e| e.to_string())?;
    let mut dir = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                dir.pop();
            }
            _ => dir.push(c.as_os_str()),
        }
    }
    let meta = fs::metadata(&dir).map_err(|e| {
        format!(
            "stat {}: {}",
            dir.display(),
            e.to_string()
                .split(" (os error")
                .next()
                .unwrap_or_default()
                .to_lowercase()
        )
    })?;
    if !meta.is_dir() {
        return Err(format!("not a directory: {}", dir.display()));
    }
    Ok(dir)
}
fn generate(
    catalog: &Catalog,
    root: &str,
    project: Option<&serde_json::Value>,
) -> Result<(), String> {
    let docs: Vec<Document> = catalog
        .names()?
        .iter()
        .map(|name| catalog.assemble(name, project))
        .collect::<Result<_, _>>()?;
    for doc in &docs {
        let path = Path::new(&doc.output);
        let mut depth = 0usize;
        for c in path.components() {
            match c {
                Component::Normal(_) => depth += 1,
                Component::ParentDir if depth > 0 => depth -= 1,
                Component::CurDir => {}
                _ => {
                    return Err(format!(
                        "output must stay within the output root: {}",
                        doc.output
                    ));
                }
            }
        }
    }
    let dest = if root.is_empty() { "." } else { root };
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let dir = Dir::open_ambient_dir(dest, ambient_authority()).map_err(|e| e.to_string())?;
    output::heading("Generate");
    for doc in &docs {
        if let Some(parent) = Path::new(&doc.output)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            dir.create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        dir.write(&doc.output, &doc.content)
            .map_err(|e| e.to_string())?;
        output::line(&doc.output);
    }
    output::success(&format!("Generated: {} skills", docs.len()));
    Ok(())
}
pub fn command(root: Option<&str>, name: &str, args: &[String]) -> Result<(), String> {
    let catalog = Catalog::new(root);
    if name == "list" {
        if !args.is_empty() {
            return Err("list does not accept arguments".into());
        }
        let names = catalog.names()?;
        output::heading("Skills");
        let rows = names
            .into_iter()
            .map(|key| Ok(vec![key.clone(), catalog.load(&key)?.description]))
            .collect::<Result<Vec<_>, String>>()?;
        output::table(&["Skill", "Description"], &rows);
        output::section("Next");
        output::line("ash prompt <skill> · Preview a prompt");
        output::line("ash run <skill>    · Start coding");
        return Ok(());
    }
    if name == "detect" {
        if args.len() > 1 {
            return Err("detect accepts one directory".into());
        }
        let dir = if let Some(s) = args.first() {
            checked_dir(s)?
        } else {
            env::current_dir().map_err(|e| e.to_string())?
        };
        let json = serde_json::to_string_pretty(&detect(&dir)).map_err(|e| e.to_string())?;
        println!(
            "{}",
            json.replace('&', "\\u0026")
                .replace('<', "\\u003c")
                .replace('>', "\\u003e")
                .replace('\u{2028}', "\\u2028")
                .replace('\u{2029}', "\\u2029")
        );
        return Ok(());
    }
    let mut project = "";
    let mut destination = root.unwrap_or("");
    let mut i = 0;
    while let Some(s) = args.get(i) {
        if s == "--" {
            i += 1;
            break;
        }
        if !s.starts_with('-') || s == "-" {
            break;
        }
        let raw = s.strip_prefix("--").unwrap_or_else(|| &s[1..]);
        let (key, inline) = raw
            .split_once('=')
            .map_or((raw, None), |(k, v)| (k, Some(v)));
        if matches!(key, "h" | "help") {
            usage(name, root);
            return Ok(());
        }
        if key != "project" && !(name == "generate" && key == "output") {
            let error = format!("flag provided but not defined: -{key}");
            eprintln!("{error}");
            usage(name, root);
            return Err(error);
        }
        let value = if let Some(v) = inline {
            v
        } else {
            i += 1;
            let Some(v) = args.get(i) else {
                let error = format!("flag needs an argument: -{key}");
                eprintln!("{error}");
                usage(name, root);
                return Err(error);
            };
            v
        };
        if key == "project" {
            project = value;
        } else {
            destination = value;
        }
        i += 1;
    }
    let context = if project.is_empty() {
        None
    } else {
        Some(detect(&checked_dir(project)?))
    };
    let args = &args[i..];
    if name == "prompt" {
        let Some(skill) = args.first() else {
            return Err("prompt requires a skill name".into());
        };
        println!(
            "{}",
            prompt(
                &catalog.document(skill)?,
                &args[1..].join(" "),
                context.as_ref()
            )?
        );
        Ok(())
    } else {
        if !args.is_empty() {
            return Err("generate does not accept positional arguments".into());
        }
        generate(&catalog, destination, context.as_ref())
    }
}
fn usage(name: &str, root: Option<&str>) {
    eprintln!("Usage of {name}:");
    if name == "generate" {
        let default = root
            .filter(|r| !r.is_empty())
            .map(|r| format!(" (default {r:?})"))
            .unwrap_or_default();
        eprintln!(
            "  -output string\n    \tOutput root (default: current directory or --root){default}"
        );
    }
    eprintln!("  -project string\n    \tRender templates for a project directory");
}
