mod agents;
mod catalog;
mod community;
mod config;
mod flags;
mod output;
mod platform;
mod runtime;
mod setup;
mod shell;
mod subprocess;
mod ui;
mod update;
mod zellij;

use std::{
    io::{self, Write},
    process::Command,
};
const VERSION: &str = include_str!("../VERSION");
fn print_help() {
    print!("{}", include_str!("help.txt"));
    println!("Agent options: --{}", agents::KEYS.join(", --"));
}
fn run(cmd: &mut Command) -> Result<(), String> {
    let status = cmd.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("exit status {}", status.code().unwrap_or(1)))
    }
}
fn enabled(name: &str) -> bool {
    matches!(std::env::var(name).as_deref(), Ok("1" | "true" | "yes"))
}
fn skills() -> Command {
    let mut c = Command::new("bash");
    c.args(["-c", include_str!("../scripts/skills.sh"), "ash skills"]);
    c
}
fn run_skills(cmd: &mut Command) -> Result<(), String> {
    if cfg!(windows) {
        return Err("ash skills requires macOS or Linux; run Ashley inside WSL on Windows".into());
    }
    let status = cmd.status().map_err(|e| format!("run skills.sh: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "agent exited with status {}",
            status.code().unwrap_or(1)
        ))
    }
}
fn dispatch(root: Option<&str>, name: &str, args: &[String]) -> Result<(), String> {
    match name {
        "__runtime" if args.is_empty() => {
            println!("rust");
            Ok(())
        }
        "help" => {
            print_help();
            Ok(())
        }
        "version" => {
            if !args.is_empty() {
                return Err("version does not accept arguments".into());
            }
            println!("ashley {}", VERSION.trim());
            Ok(())
        }
        "vibe" | "create" if !args.is_empty() => Err(format!("{name} does not accept arguments")),
        "hub" | "vibe" | "create" => ui::run(root, name),
        "sessions" if args.is_empty() => ui::run(root, "activity"),
        "history" if args == ["browse"] || args == ["show", "--tui"] => ui::run(root, "activity"),
        "list" | "prompt" | "generate" | "detect" => catalog::command(root, name, args),
        "run"
        | "pipe"
        | "history"
        | "attach"
        | "logs"
        | "kill"
        | "sessions"
        | "__execute"
        | "__record-agent-session"
        | "__record-agent-session-env" => runtime::command(root, name, args),
        "agent" | "config" => config::command(name, args),
        "skills" => run_skills(skills().args(args)),
        "install" | "uninstall" | "upgrade" => {
            setup::command(root, name, args).map_err(|e| e.to_string())
        }
        "update" => update::command(root, args).map_err(|e| e.to_string()),
        "__validate-automation" => setup::automation().map(|_| ()).map_err(|e| e.to_string()),
        "__ensure-zellij" => zellij::ensure(),
        "__setup-shell" => match args {
            [s] if s == "--check" => Ok(()),
            [dir] if !dir.is_empty() => {
                shell::setup(Some(dir), &agents::KEYS.map(String::from)).map_err(|e| e.to_string())
            }
            _ => Err("shell setup requires the installation directory".into()),
        },
        "__community-bundles" => setup::bundles(root, args).map_err(|e| e.to_string()),
        "__tui-command" => {
            let Some((sub, rest)) = args.split_first() else {
                return Err("unsupported TUI command".into());
            };
            if sub != "install" && sub != "skills" {
                return Err("unsupported TUI command".into());
            }
            let ensure = if sub == "install" {
                run_skills(skills().env("ASHLEY_SKILLS_ENSURE", "1"))
            } else {
                Ok(())
            };
            let result = ensure.and_then(|_| dispatch(root, sub, rest));
            if let Err(e) = &result {
                eprintln!("{e}")
            }
            print!("\nPress Enter to return to Ashley…");
            let _ = io::stdout().flush();
            let _ = io::stdin().read_line(&mut String::new());
            result
        }
        _ => Err(format!("unknown command {name:?} (see ash --help)")),
    }
}
fn cli(args: &[String]) -> Result<(), String> {
    let mut pos = 0;
    let mut root = None;
    let mut interactive = false;
    let mut version = false;
    while let Some(arg) = args.get(pos) {
        if arg == "--" {
            pos += 1;
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            break;
        }
        let flag = arg
            .strip_prefix("--")
            .or_else(|| arg.strip_prefix('-'))
            .unwrap();
        if flag.starts_with(['-', '=']) {
            let message = format!("bad flag syntax: {arg}");
            eprintln!("{message}");
            print_help();
            return Err(message);
        }
        let (key, value) = flag
            .split_once('=')
            .map_or((flag, None), |(k, v)| (k, Some(v)));
        match key {
            "root" => {
                let v = if let Some(v) = value {
                    v
                } else {
                    pos += 1;
                    args.get(pos).ok_or_else(|| {
                        eprintln!("flag needs an argument: -root");
                        print_help();
                        "flag needs an argument: -root".to_owned()
                    })?
                };
                root = Some(v).filter(|v| !v.is_empty());
            }
            "i" | "interactive" | "version" => {
                let val = match value {
                    None | Some("1" | "true" | "True" | "TRUE" | "t" | "T") => true,
                    Some("0" | "false" | "False" | "FALSE" | "f" | "F") => false,
                    Some(s) => {
                        let msg = format!("invalid boolean value {s:?} for -{key}: parse error");
                        eprintln!("{msg}");
                        print_help();
                        return Err(msg);
                    }
                };
                if key == "version" {
                    version = val
                } else {
                    interactive = val
                }
            }
            "h" | "help" => {
                print_help();
                return Ok(());
            }
            _ => {
                let msg = format!("flag provided but not defined: -{key}");
                eprintln!("{msg}");
                print_help();
                return Err(msg);
            }
        }
        pos += 1;
    }
    if version {
        return dispatch(root, "version", &[]);
    }
    if interactive || pos == args.len() {
        return ui::run(root, "hub");
    }
    if args[pos] == "hub" {
        return Err("unknown command \"hub\" (see ash --help)".into());
    }
    dispatch(root, &args[pos], &args[pos + 1..])
}
fn main() {
    #[cfg(unix)]
    // Match normal shell pipeline behavior when the reader closes its input.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }

    if let Err(err) = cli(&std::env::args().skip(1).collect::<Vec<_>>()) {
        output::error(&err);
        std::process::exit(
            err.strip_prefix("agent exited with status ")
                .and_then(|n| n.parse().ok())
                .unwrap_or(1),
        )
    }
}
