use super::*;
use crate::runtime::{history, sessions};
use rusqlite::{Connection, params};
use std::error::Error;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn db() -> Result<Connection> {
    history::open(&history::path()?)
}
pub(super) fn recent(limit: i64) -> Result<Vec<Value>> {
    history::query(&db()?, "", &[], limit, 0)?
        .into_iter()
        .map(|r| serde_json::to_value(r).map_err(Into::into))
        .collect()
}
fn ids(row: &Value) -> (i64, &str) {
    let id = row["id"]
        .as_i64()
        .or_else(|| row["history"]["id"].as_i64())
        .unwrap_or(0);
    let session = row["id"]
        .as_str()
        .or_else(|| row["session_id"].as_str())
        .unwrap_or("");
    (id, session)
}
pub(super) fn rename(row: &Value, name: &str) -> Result<()> {
    let (id, session) = ids(row);
    db()?.execute(
        "UPDATE invocations SET name=?1 WHERE id=?2 OR (session_id<>'' AND session_id=?3)",
        params![name, id, session],
    )?;
    if !session.is_empty() {
        match sessions::load(session) {
            Ok(mut record) => {
                record.name = name.into();
                sessions::save(&record)?
            }
            Err(e)
                if e.downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == io::ErrorKind::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
pub(super) fn delete(row: &Value) -> Result<()> {
    if let Some(id) = row["id"].as_str() {
        let s = sessions::load(id)?;
        if sessions::alive(&s) {
            return Err("Kill the running session before deleting its log.".into());
        }
        sessions::discard(&s)?;
        match std::fs::remove_file(s.log_file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            r => r?,
        }
    } else if let Some(id) = row["id"].as_i64() {
        db()?.execute("DELETE FROM invocations WHERE id=?1", [id])?;
    }
    Ok(())
}
pub(super) fn copy(text: &str) -> Result<String> {
    use base64::Engine;
    use std::{io::Seek, process::Command};
    let bin = if cfg!(target_os = "macos") {
        "pbcopy"
    } else if crate::agents::find("wl-copy").is_some() {
        "wl-copy"
    } else {
        "xclip"
    };
    let remote = ["SSH_CONNECTION", "SSH_TTY", "MOSH_IP"]
        .iter()
        .any(|s| std::env::var_os(s).is_some_and(|v| !v.is_empty()));
    if remote || crate::agents::find(bin).is_none() {
        if text.len() > 65536 {
            return Err("text exceeds the remote clipboard limit (64 KiB); use ash prompt to save it to a file".into());
        }
        let mut out = io::stdout().lock();
        write!(
            out,
            "\x1b]52;c;{}\x07",
            base64::engine::general_purpose::STANDARD.encode(text)
        )?;
        out.flush()?;
        return Ok("Clipboard request sent to your terminal".into());
    }
    let mut cmd = Command::new(bin);
    if bin == "xclip" {
        cmd.args(["-selection", "clipboard"]);
    }
    let mut input = tempfile::tempfile()?;
    input.write_all(text.as_bytes())?;
    input.rewind()?;
    if !crate::runtime::timed_status(cmd.stdin(input), Duration::from_secs(3))?.success() {
        return Err("Clipboard command failed".into());
    }
    Ok("✓ Completed successfully.".into())
}

impl Model {
    pub(super) fn confirmation(&self) -> (String, String) {
        let row = self.rows.get(self.cursor).unwrap_or(&Value::Null);
        let skill = row["skill"].as_str().unwrap_or("");
        let id = row["id"].as_str().unwrap_or("");
        let (title,body)=match self.pending.as_deref(){
            Some("R")=>("Reset all settings?",self.tr("Restore the default value for every item in Settings.").into()),
            Some("X")=>("Stop all running sessions?",self.tr("Stop all running Ashley sessions in every directory, including hidden results. Remove all session records. Keep their logs. This can interrupt work.").into()),
            Some("D")=>("Remove all finished sessions?",self.tr("Remove finished session records in every directory, including hidden results. Keep their logs and all running sessions.").into()),
            Some("K")=>("Stop this session?",self.tr("Stop %s (%s). In-progress work may be interrupted. The log will remain.").replacen("%s",skill,1).replacen("%s",id,1)),
            _ if session_row(row)=>("Delete this session and log?",self.tr("Permanently remove the saved log for %s (%s). This cannot be undone.").replacen("%s",skill,1).replacen("%s",id,1)),
            _=>("Delete this history entry?",self.tr("Remove #%d from Ashley history. The agent's conversation remains available in its own storage.").replace("%d",&row["id"].to_string()))
        };
        (self.tr(title).into(), body)
    }
}

use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver},
};
struct Details {
    alive: HashSet<String>,
    known: HashSet<String>,
    id: String,
    log: String,
}
#[derive(Default)]
pub(super) struct State {
    pub(super) actions: bool,
    pub(super) offset: usize,
    pub(super) total: usize,
    records: Vec<sessions::Session>,
    matches: Vec<Value>,
    alive: HashSet<String>,
    known: HashSet<String>,
    worker: Option<Receiver<Details>>,
    dirty: bool,
    queries: HashMap<String, (String, bool)>,
    last_screen: String,
    log_place: Option<(String, String, bool, usize, usize, usize)>,
}
pub(super) fn task(v: &Value) -> String {
    title(v).split_whitespace().collect::<Vec<_>>().join(" ")
}
pub(super) fn history_row(v: &Value) -> &Value {
    if v["id"].is_string() {
        &v["history"]
    } else {
        v
    }
}
pub(super) fn session_row(v: &Value) -> bool {
    v["id"].is_string()
}
fn matches(row: &Value, q: &str, directory: bool) -> bool {
    let entry = history_row(row);
    let cwd = row["cwd"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| entry["cwd"].as_str())
        .unwrap_or("");
    if directory {
        return cwd.to_lowercase().contains(q);
    }
    let mut fields = vec![cwd, title(row)];
    for key in ["name", "skill", "question", "agent", "id", "cwd"] {
        if let Some(v) = row[key].as_str() {
            fields.push(v)
        }
    }
    for key in [
        "name",
        "skill",
        "question",
        "agent_type",
        "session_id",
        "agent_session_id",
        "cwd",
    ] {
        if let Some(v) = entry[key].as_str() {
            fields.push(v)
        }
    }
    fields.iter().any(|s| s.to_lowercase().contains(q))
}
fn merged(records: &[sessions::Session], entries: Vec<Value>) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    let mut seen = HashMap::new();
    for s in records.iter().filter(|s| !s.superseded) {
        seen.insert(s.id.clone(), rows.len());
        rows.push(serde_json::to_value(s)?);
    }
    for entry in entries {
        let id = entry["session_id"].as_str().unwrap_or("");
        if !id.is_empty() {
            if let Some(&i) = seen.get(id) {
                if session_row(&rows[i]) && rows[i]["history"].is_null() {
                    rows[i]["history"] = entry;
                }
                continue;
            }
            seen.insert(id.to_owned(), rows.len());
        }
        rows.push(entry)
    }
    rows.sort_by_cached_key(|v| {
        let time = |v: &Value| chrono::DateTime::parse_from_rfc3339(stamp(v)).ok();
        std::cmp::Reverse(time(v).or_else(|| time(&v["history"])))
    });
    Ok(rows)
}
impl Model {
    pub(super) fn load_activity(&mut self) -> std::result::Result<(), String> {
        self.read_activity().map_err(|e| e.to_string())
    }
    fn read_activity(&mut self) -> Result<()> {
        let query = self.filter.trim().to_lowercase();
        let changed = self
            .activity_state
            .queries
            .insert(self.screen.clone(), (query.clone(), self.directory))
            .is_some_and(|v| v != (query.clone(), self.directory));
        let switching = self.activity_state.last_screen != self.screen;
        self.activity_state.last_screen.clone_from(&self.screen);
        if changed {
            self.cursor = 0;
            if self.screen == "history" {
                self.activity_state.offset = 0;
            }
        }
        if switching || changed {
            self.rows.clear();
        }
        if self.screen == "history" {
            let mut params = Vec::<String>::new();
            let clause = if self.directory {
                if query.is_empty() {
                    ""
                } else {
                    params.push(query);
                    "WHERE instr(ashley_lower(cwd),?)>0"
                }
            } else if !self.filter.is_empty() {
                params = vec![format!("%{}%", self.filter); 4];
                "WHERE (question LIKE ? OR cwd LIKE ? OR skill LIKE ? OR name LIKE ?)"
            } else {
                ""
            };
            let store = db()?;
            self.activity_state.total = store.query_row(
                &format!("SELECT count(*) FROM invocations {clause}"),
                rusqlite::params_from_iter(&params),
                |r| r.get(0),
            )?;
            self.rows = history::query(
                &store,
                clause,
                &params,
                50,
                self.activity_state.offset as i64,
            )?
            .into_iter()
            .map(serde_json::to_value)
            .collect::<serde_json::Result<_>>()?;
            return Ok(());
        }
        let records = sessions::all()?;
        let mut rows = if self.screen == "activity" {
            merged(&records, recent(-1)?)?
        } else {
            records
                .iter()
                .map(serde_json::to_value)
                .collect::<serde_json::Result<_>>()?
        };
        rows.retain(|v| matches(v, &query, self.directory));
        if self.sort {
            rows.sort_by_cached_key(|v| v["skill"].as_str().unwrap_or("").to_lowercase())
        }
        self.activity_state.matches = rows;
        self.activity_state.records = records;
        self.activity_state.dirty = true;
        self.apply_activity_status();
        Ok(())
    }
    fn apply_activity_status(&mut self) {
        let selected = self.rows.get(self.cursor).map(|r| r["id"].clone());
        self.rows = self
            .activity_state
            .matches
            .iter()
            .filter_map(|r| {
                let mut v = r.clone();
                if let Some(id) = v["id"].as_str().map(str::to_owned)
                    && self.activity_state.known.contains(&id)
                {
                    v["running"] = self.activity_state.alive.contains(&id).into();
                }
                if self.screen == "activity"
                    && (self.activity_filter == 1 && v["running"] != true
                        || self.activity_filter == 2 && session_row(&v) && v["running"] != false)
                {
                    return None;
                }
                Some(v)
            })
            .collect();
        self.cursor = selected
            .and_then(|id| self.rows.iter().position(|r| r["id"] == id))
            .unwrap_or(self.cursor)
            .min(self.rows.len().saturating_sub(1));
    }
    pub(super) fn tick_activity(&mut self) {
        if !matches!(self.screen.as_str(), "sessions" | "activity") {
            return;
        }
        let id = |m: &Self| {
            m.rows
                .get(m.cursor)
                .and_then(|r| r["id"].as_str())
                .unwrap_or("")
                .to_owned()
        };
        if let Some(rx) = &self.activity_state.worker {
            match rx.try_recv() {
                Ok(result) => {
                    self.activity_state.worker = None;
                    self.activity_state.alive = result.alive;
                    self.activity_state.known = result.known;
                    if !matches!(self.focus, Focus::Name | Focus::Confirm) {
                        self.apply_activity_status()
                    }
                    if result.id == id(self) {
                        self.session_log = result.log;
                        self.session_log_id = result.id
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.activity_state.worker = None,
                Err(mpsc::TryRecvError::Empty) => return,
            }
        }
        let selected = id(self);
        let changed = self.session_log_id != selected;
        if changed {
            self.session_log_id = selected.clone();
            self.log_scroll = 0;
            self.session_log = if selected.is_empty() {
                String::new()
            } else {
                self.tr("Loading output…").into()
            };
        }
        if (!changed && !self.activity_state.dirty) || self.activity_state.records.is_empty() {
            return;
        }
        let dirty = std::mem::take(&mut self.activity_state.dirty);
        let records = self.activity_state.records.clone();
        let active = self.activity_state.alive.clone();
        let known = self.activity_state.known.clone();
        let (tx, rx) = mpsc::channel();
        self.activity_state.worker = Some(rx);
        std::thread::spawn(move || {
            let (alive, known) = if dirty {
                (
                    sessions::alive_all(&records),
                    records.iter().map(|r| r.id.clone()).collect(),
                )
            } else {
                (active, known)
            };
            let mut log = records
                .iter()
                .find(|s| s.id == selected)
                .map(|s| {
                    sessions::preview(s, 50, alive.contains(&selected))
                        .unwrap_or_else(|e| e.to_string())
                })
                .unwrap_or_default();
            if !selected.is_empty() && log.trim().is_empty() {
                log = "(empty log)".to_owned()
            }
            let _ = tx.send(Details {
                alive,
                known,
                id: selected,
                log,
            });
        });
    }
    pub(super) fn activate_activity(&mut self) -> std::result::Result<(), String> {
        let Some(v) = self.rows.get(self.cursor).cloned() else {
            return Ok(());
        };
        if let Some(id) = v["id"].as_str() {
            if v["running"].is_null() {
                return Ok(());
            }
            if v["running"] == true {
                return self.handoff(&["attach", id]);
            }
            if !v["history"]["id"].is_number() {
                let store = db().map_err(|e| e.to_string())?;
                let rows = history::query(&store, "WHERE session_id=?", &[id.into()], 1, 0)
                    .map_err(|e| e.to_string())?;
                if let Some(r) = rows.first() {
                    return self.handoff(&["history", "resume", &r.id.to_string()]);
                }
                self.status = self
                    .tr("No history entry is linked to this session. Press L to view its log.")
                    .into();
                return Ok(());
            }
        }
        self.handoff(&["history", "resume", &history_row(&v)["id"].to_string()])
    }
    pub(super) fn activity_key(&mut self, k: KeyEvent) -> std::result::Result<bool, String> {
        match k.code {
            K::Char('n' | 'p') if self.screen == "history" => {
                let n = &mut self.activity_state.offset;
                if k.code == K::Char('p') {
                    *n = n.saturating_sub(50)
                } else if *n + 50 < self.activity_state.total {
                    *n += 50
                }
                self.refresh();
            }
            K::Char('n' | 'p') if self.screen == "activity" => {
                let step = self.activity_layout().visible();
                self.cursor = (if k.code == K::Char('n') {
                    self.cursor.saturating_add(step)
                } else {
                    self.cursor.saturating_sub(step)
                })
                .min(self.count().saturating_sub(1));
                self.scroll = 0;
            }
            K::Char('s') if self.screen == "history" => {}
            K::Char('l') => {
                if let Some(id) = self.rows.get(self.cursor).and_then(|v| v["id"].as_str()) {
                    let s = sessions::load(id).map_err(|e| e.to_string())?;
                    let text = sessions::preview(&s, 0, false).map_err(|e| e.to_string())?;
                    self.activity_state.log_place = Some((
                        self.screen.clone(),
                        self.filter.clone(),
                        self.directory,
                        self.cursor,
                        self.scroll,
                        self.log_scroll,
                    ));
                    self.output = text;
                    self.open("log");
                }
            }
            K::Char('n' | 'p') => {}
            K::Char('X' | 'D') if self.screen == "history" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub(super) fn restore_activity_log(&mut self) -> bool {
        let Some((screen, filter, scope, cursor, scroll, log_scroll)) =
            self.activity_state.log_place.take()
        else {
            return false;
        };
        self.open(&screen);
        self.filter = filter;
        self.directory = scope;
        self.refresh();
        self.cursor = cursor.min(self.count().saturating_sub(1));
        self.scroll = scroll;
        self.log_scroll = log_scroll;
        true
    }
}
