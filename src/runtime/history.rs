use super::{Result, home, private_dir, valid_agent};
use crate::output::{field, heading, line, section, success, table};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rusqlite::{Connection, functions::FunctionFlags, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn path() -> Result<PathBuf> {
    let h = home()?;
    if cfg!(windows) {
        return Ok(h.join(".ashley/history.db"));
    }
    let base = if cfg!(target_os = "macos") {
        h.join("Library/Application Support")
    } else {
        env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(h.join(".local/share"))
    };
    Ok(base.join("ashley/history.db"))
}
pub fn open(p: &Path) -> Result<Connection> {
    if let Some(parent) = p.parent() {
        private_dir(parent)?
    }
    let mut db = Connection::open(p)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.create_scalar_function(
        "ashley_lower",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_UTF8,
        |ctx| Ok(ctx.get::<String>(0)?.to_lowercase()),
    )?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute_batch(include_str!("schema.sql"))?;
    let existing = tx
        .prepare("pragma table_info(invocations)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (name, definition) in [
        ("exit_code", "INTEGER DEFAULT NULL"),
        ("duration_s", "REAL DEFAULT NULL"),
        ("outcome", "TEXT NOT NULL DEFAULT 'unknown'"),
        ("agent_type", "TEXT NOT NULL DEFAULT 'claude'"),
        ("agent_session_id", "TEXT NOT NULL DEFAULT ''"),
        ("name", "TEXT NOT NULL DEFAULT ''"),
    ] {
        if !existing.iter().any(|s| s == name) {
            tx.execute_batch(&format!(
                "ALTER TABLE invocations ADD COLUMN {name} {definition}"
            ))?
        }
    }
    tx.commit()?;
    Ok(db)
}
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Entry {
    pub name: String,
    pub id: i64,
    pub timestamp: String,
    pub skill: String,
    pub question: String,
    pub cwd: String,
    pub permission: String,
    pub detached: bool,
    pub session_id: String,
    pub exit_code: Option<i32>,
    pub duration_s: Option<f64>,
    pub outcome: String,
    pub agent_type: String,
    pub agent_session_id: String,
}
pub fn record(db: &Connection, v: &Entry) -> Result<i64> {
    db.execute("INSERT INTO invocations (timestamp,skill,question,cwd,permission,detached,session_id,agent_type,agent_session_id,name) VALUES (?,?,?,?,?,?,?,?,?,?)",params![Utc::now().to_rfc3339_opts(SecondsFormat::Micros,false),v.skill,v.question,v.cwd,v.permission,v.detached,v.session_id,v.agent_type,v.agent_session_id,v.name])?;
    Ok(db.last_insert_rowid())
}
pub fn outcome(db: &Connection, id: i64, code: i32, seconds: f64) -> Result<()> {
    db.execute(
        "UPDATE invocations SET exit_code=?,duration_s=?,outcome=? WHERE id=?",
        params![
            code,
            seconds,
            if code == 0 { "success" } else { "failure" },
            id
        ],
    )?;
    Ok(())
}
pub fn query(
    db: &Connection,
    conditions: &str,
    values: &[String],
    limit: i64,
    offset: i64,
) -> Result<Vec<Entry>> {
    let mut stmt=db.prepare(&format!("SELECT name,id,timestamp,skill,question,cwd,permission,detached,session_id,exit_code,duration_s,coalesce(nullif(outcome,''),'unknown'),coalesce(nullif(agent_type,''),'claude'),agent_session_id FROM invocations {conditions} ORDER BY timestamp DESC,id DESC LIMIT {limit} OFFSET {offset}"))?;
    let rows = stmt.query_map(params_from_iter(values), |r| {
        Ok(Entry {
            name: r.get(0)?,
            id: r.get(1)?,
            timestamp: r.get(2)?,
            skill: r.get(3)?,
            question: r.get(4)?,
            cwd: r.get(5)?,
            permission: r.get(6)?,
            detached: r.get(7)?,
            session_id: r.get(8)?,
            exit_code: r.get(9)?,
            duration_s: r.get(10)?,
            outcome: r.get(11)?,
            agent_type: r.get(12)?,
            agent_session_id: r.get(13)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub fn get(db: &Connection, id: i64) -> Result<Entry> {
    query(db, "WHERE id=?", &[id.to_string()], 1, 0)?
        .pop()
        .ok_or_else(|| format!("history entry {id} not found").into())
}
#[derive(Serialize)]
struct Usage {
    name: String,
    count: usize,
}
fn usage(
    db: &Connection,
    column: &str,
    cond: &str,
    values: &[String],
    limit: i64,
) -> Result<Vec<Usage>> {
    let mut stmt=db.prepare(&format!("SELECT {column},COUNT(*) AS n FROM invocations {cond} GROUP BY {column} ORDER BY n DESC,{column} ASC LIMIT {limit}"))?;
    let rows = stmt.query_map(params_from_iter(values), |r| {
        let mut name = r.get::<_, Option<String>>(0)?.unwrap_or_default();
        if name.is_empty() && column == "agent_type" {
            name = "claude".into();
        }
        Ok(Usage {
            name,
            count: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub fn command(args: &[String]) -> Result<()> {
    let (name, args) = match args.split_first() {
        Some((n, r)) if !n.starts_with('-') => (n.as_str(), r),
        _ => ("show", args),
    };
    if !["show", "stats", "prune", "clear", "info"].contains(&name) {
        return Err(format!("unknown history command: {name}").into());
    }
    let Some(flags) = crate::flags::parse(&format!("history {name}"), args)? else {
        return Ok(());
    };
    let limit = flags.number("limit", 20);
    let offset = flags.number("offset", 0);
    let yes = flags.boolean("yes");
    let json = flags.boolean("json");
    let mut clauses = Vec::new();
    let mut values = Vec::new();
    let agent = flags.text("agent").trim().to_lowercase();
    if !flags.text("agent").is_empty() && !valid_agent(&agent) {
        return Err(format!("unknown coding agent: {}", flags.text("agent")).into());
    }
    for (sql, val) in [
        ("skill=?", flags.text("skill")),
        ("agent_type=?", &agent),
        (
            "instr(ashley_lower(cwd),?)>0",
            &flags.text("cwd").trim().to_lowercase(),
        ),
    ] {
        if !val.is_empty() {
            clauses.push(sql);
            values.push(val.to_owned());
        }
    }
    if !flags.text("search").is_empty() {
        clauses.push("(question LIKE ? OR cwd LIKE ? OR skill LIKE ? OR name LIKE ?)");
        values.extend(vec![format!("%{}%", flags.text("search")); 4]);
    }
    if offset < 0 || limit < 0 {
        return Err("limit and offset must be nonnegative".into());
    }
    let tail = flags.args;
    let days = if name == "prune" {
        if tail.len() != 1 {
            return Err("prune requires a number of days".into());
        }
        tail[0]
            .parse::<u32>()
            .map_err(|_| "days must be a nonnegative integer")?
    } else {
        if !tail.is_empty() {
            return Err(format!("history {name} does not accept positional arguments").into());
        }
        0
    };
    let cond = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let p = path()?;
    let db = open(&p)?;
    match name {
        "show" => {
            let entries = query(&db, &cond, &values, limit, offset)?;
            if json {
                println!("{}", serde_json::to_string(&entries)?);
                return Ok(());
            }
            heading("History");
            if entries.is_empty() {
                line("No history entries found.");
                return Ok(());
            }
            let rows = entries
                .into_iter()
                .map(|v| {
                    let t = DateTime::parse_from_rfc3339(&v.timestamp)
                        .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
                        .unwrap_or_else(|_| v.timestamp.chars().take(19).collect());
                    let q = if v.question.is_empty() {
                        "(no question)".into()
                    } else if v.question.chars().count() > 80 {
                        format!("{}...", v.question.chars().take(80).collect::<String>())
                    } else {
                        v.question
                    };
                    vec![
                        v.id.to_string(),
                        t,
                        v.name,
                        if v.detached {
                            v.skill + " ⇢"
                        } else {
                            v.skill
                        },
                        v.agent_type,
                        v.cwd,
                        q,
                    ]
                })
                .collect::<Vec<_>>();
            table(
                &[
                    "ID",
                    "Time",
                    "Name",
                    "Skill",
                    "Agent",
                    "Directory",
                    "Question",
                ],
                &rows,
            );
        }
        "stats" => {
            let total: usize = db.query_row(
                &format!("SELECT count(*) FROM invocations {cond}"),
                params_from_iter(&values),
                |r| r.get(0),
            )?;
            let top_skills = usage(&db, "skill", &cond, &values, 10)?;
            let by_agent = usage(&db, "agent_type", &cond, &values, -1)?;
            if json {
                #[derive(Serialize)]
                struct Stats {
                    total: usize,
                    top_skills: Vec<Usage>,
                    by_agent: Vec<Usage>,
                }
                println!(
                    "{}",
                    serde_json::to_string(&Stats {
                        total,
                        top_skills,
                        by_agent
                    })?
                );
            } else {
                heading("Analytics");
                field("Invocations", &total.to_string());
                for (title, items) in [("Top skills", top_skills), ("By agent", by_agent)] {
                    if !items.is_empty() {
                        section(title)
                    }
                    for u in items {
                        field(
                            if title == "By agent" {
                                crate::agents::label(&u.name)
                            } else {
                                &u.name
                            },
                            &format!("{:4}  {}", u.count, "█".repeat(u.count.min(30))),
                        )
                    }
                }
            }
        }
        "info" => {
            heading("History storage");
            field("Database", &p.to_string_lossy());
            field("Size", &format!("{} bytes", fs::metadata(p)?.len()));
            field(
                "Entries",
                &db.query_row("SELECT COUNT(*) FROM invocations", [], |r| {
                    r.get::<_, i64>(0)
                })?
                .to_string(),
            )
        }
        "prune" => {
            let cutoff = Utc::now()
                .checked_sub_signed(Duration::try_days(i64::from(days)).ok_or("days out of range")?)
                .ok_or("days out of range")?
                .to_rfc3339_opts(SecondsFormat::Micros, false);
            let n = db.execute("DELETE FROM invocations WHERE timestamp < ?", [cutoff])?;
            success(&format!("Pruned {n} entries older than {days} days."));
        }
        "clear" => {
            if !yes {
                print!("Delete ALL history entries? [y/N]: ");
                io::stdout().flush()?;
                let mut answer = String::new();
                io::stdin().read_line(&mut answer)?;
                if !answer.ends_with('\n') {
                    return Err("confirmation required; use --yes: EOF".into());
                }
                if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
                    line("Cancelled.");
                    return Ok(());
                }
            }
            let n = db.execute("DELETE FROM invocations", [])?;
            success(&format!("Cleared {n} history entries."));
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_database_keeps_rows_and_gains_completion_columns() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("history.db");
        let db = Connection::open(&p)?;
        db.execute_batch("CREATE TABLE invocations (id INTEGER PRIMARY KEY AUTOINCREMENT,timestamp TEXT NOT NULL,skill TEXT NOT NULL,question TEXT DEFAULT '',cwd TEXT DEFAULT '',permission TEXT DEFAULT 'default',detached INTEGER DEFAULT 0,session_id TEXT DEFAULT ''); INSERT INTO invocations (timestamp,skill,cwd) VALUES ('2025-02-03T04:05:06Z','debug','/work/Ünicode');")?;
        drop(db);
        let db = open(&p)?;
        let rows = query(
            &db,
            "WHERE instr(ashley_lower(cwd),?)>0",
            &["ünicode".into()],
            1,
            0,
        )?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].agent_type, "claude");
        assert_eq!(rows[0].outcome, "unknown");
        outcome(&db, 1, 7, 3.25)?;
        let v = get(&db, 1)?;
        assert_eq!(v.exit_code, Some(7));
        assert_eq!(v.duration_s, Some(3.25));
        assert_eq!(v.outcome, "failure");
        Ok(())
    }
}
