use super::frame::Rect;
use super::{
    Model,
    data::{AGENTS, ash, home},
    frame::Frame,
};
use std::{
    fs::File,
    io::{Read, Seek},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

pub(super) struct Operation {
    child: Option<Child>,
    log: File,
    start: Instant,
    elapsed: Duration,
    pub output: String,
    pub failure: Option<String>,
    target: String,
}
impl Operation {
    fn start(cmd: &mut Command, target: String) -> Result<Self, String> {
        let log = tempfile::tempfile().map_err(|e| e.to_string())?;
        let stdout = log.try_clone().map_err(|e| e.to_string())?;
        let stderr = log.try_clone().map_err(|e| e.to_string())?;
        let child = cmd
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            child: Some(child),
            log,
            start: Instant::now(),
            elapsed: Duration::ZERO,
            output: String::new(),
            failure: None,
            target,
        })
    }
    pub fn busy(&self) -> bool {
        self.child.is_some()
    }
    fn poll(&mut self) -> bool {
        let Some(child) = &mut self.child else {
            return false;
        };
        let result = match child.try_wait() {
            Ok(None) => return false,
            Ok(Some(status)) => {
                if status.success() {
                    None
                } else {
                    Some(status.to_string())
                }
            }
            Err(e) => Some(e.to_string()),
        };
        self.child = None;
        self.elapsed = self.start.elapsed();
        self.failure = result;
        let mut data = Vec::new();
        match self
            .log
            .rewind()
            .and_then(|_| self.log.read_to_end(&mut data))
        {
            Ok(_) => {
                self.output =
                    crate::runtime::transcript::display_log(&String::from_utf8_lossy(&data))
            }
            Err(e) => self.failure = Some(e.to_string()),
        }
        true
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        if let Some(c) = &mut self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

pub(super) struct Toast {
    title: String,
    detail: Option<String>,
    expires: Instant,
}
impl Model {
    pub(super) fn notify(&mut self, success: &str, failure: &str, error: Option<String>) {
        let title = self
            .tr(if error.is_some() { failure } else { success })
            .to_string();
        let duration = Duration::from_secs(if error.is_some() { 7 } else { 4 });
        self.toast = Some(Toast {
            title,
            detail: error,
            expires: Instant::now() + duration,
        });
    }
    pub(super) fn poll_operations(&mut self) {
        if self
            .toast
            .as_ref()
            .is_some_and(|t| Instant::now() >= t.expires)
        {
            self.toast = None
        }
        if let Some(op) = &mut self.job
            && op.poll()
        {
            let failure = op.failure.clone();
            self.notify("Skills synced", "Skill sync failed", failure)
        }
        if let Some(op) = &mut self.bundle_job
            && op.poll()
        {
            let failure = op.failure.clone();
            self.output = op.output.clone();
            self.update_bundles(failure.is_none());
            self.notify(
                "Community bundles updated",
                "Community bundle update failed",
                failure,
            );
        }
    }
    pub(super) fn sync(&mut self) -> Result<(), String> {
        if self.job.as_ref().is_some_and(Operation::busy) {
            self.status = "A task is already running. Its result will stay available.".into();
            return Ok(());
        }
        let agents = detected();
        if agents.is_empty() {
            self.status =
                "No supported agents detected. Set up an agent CLI, then sync again.".into();
            return Ok(());
        }
        let mut cmd = ash(self.root.as_deref())?;
        cmd.env("ASHLEY_BACKGROUND_SYNC", "1")
            .args(["install", "--skills-only"]);
        for (key, _) in &agents {
            cmd.args(["--agent", key]);
        }
        let labels = agents.iter().map(|v| v.1).collect::<Vec<_>>().join(", ");
        self.job = Some(Operation::start(&mut cmd, labels)?);
        self.scroll = 0;
        self.status.clear();
        Ok(())
    }
    pub(super) fn sync_text(&self) -> String {
        let labels = detected()
            .iter()
            .map(|a| a.1)
            .collect::<Vec<_>>()
            .join(", ");
        let mut text = format!(
            "{}\n\n{}\n{}\n\n{}:  {}\n\n{}",
            self.tr("Sync skills"),
            self.tr("Generate and install skills for detected coding agents."),
            self.tr("Existing custom skills are preserved."),
            self.tr("Detected"),
            if labels.is_empty() {
                self.tr("None — set up an agent CLI to get started.")
            } else {
                &labels
            },
            self.tr("I sets up %s (chosen in Settings).")
                .replace("%s", AGENTS[self.agent].1)
        );
        let dest = home().join("generated");
        if let Some(job) = &self.job {
            if job.busy() {
                return format!(
                    "{text}\n\nGenerating and installing… You can return to the hub while this finishes.\n\nDestination\n{}",
                    dest.display()
                );
            }
            let result = job.failure.as_ref().map_or_else(
                || {
                    format!(
                        "✓ {}",
                        self.tr("Skills synced for %s").replace("%s", &job.target)
                    )
                },
                |e| format!("{}: {e}", self.tr("Could not finish")),
            );
            let ms = (job.elapsed.as_secs_f64() * 1000.0).round() as u64;
            let duration = if ms >= 1000 {
                format!("{}s", ms as f64 / 1000.)
            } else {
                format!("{ms}ms")
            };
            text.push_str(&format!(
                "\n\n{result} · {duration}\n\nDestination\n{}",
                dest.display()
            ));
            if !job.output.trim().is_empty() {
                text.push_str("\n\nFull log · PgUp/PgDn scroll · Home/End\n");
                text.push_str(&job.output)
            }
            text.push_str("\n\nR Run again   ·   Esc Back")
        } else {
            text.push_str("\n\nEnter Sync   ·   I Set up agent CLI   ·   Esc Back")
        }
        text
    }
    pub(super) fn update_bundles(&mut self, reset: bool) {
        self.bundle_state_error = None;
        match crate::community::installed() {
            Ok(checked) => {
                self.installed_bundles = checked;
                if reset {
                    self.bundles = checked
                }
            }
            Err(e) => self.bundle_state_error = Some(e.to_string()),
        }
    }
    pub(super) fn toggle_bundle(&mut self) -> Result<(), String> {
        if self.bundle_state_error.is_some()
            || self.bundle_job.as_ref().is_some_and(Operation::busy)
        {
            return Ok(());
        }
        if self.cursor < 3 {
            self.bundles[self.cursor] = !self.bundles[self.cursor];
            return Ok(());
        }
        let mut cmd = ash(None)?;
        cmd.arg("__community-bundles");
        for (i, b) in crate::community::BUNDLES.iter().enumerate() {
            if self.bundles[i] {
                cmd.arg(b.0);
            }
        }
        self.bundle_job = Some(Operation::start(&mut cmd, String::new())?);
        Ok(())
    }
    fn toast_layout(&self, bottom: usize) -> Option<ToastLayout> {
        let t = self.toast.as_ref()?;
        let compact = bottom < 12 || self.screen == "settings";
        let padding = if compact { 2 } else { 4 };
        let title = format!("{} {}", if t.detail.is_some() { "!" } else { "✓" }, t.title);
        let detail = t
            .detail
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let width = (title.width().max(detail.width()) + padding)
            .min(48)
            .min(self.w.saturating_sub(4));
        let inner = width.saturating_sub(padding).max(1);
        let wrapped = textwrap::wrap(&title, inner);
        let mut lines = if !compact && wrapped.len() == 2 {
            wrapped.into_iter().map(|v| v.into_owned()).collect()
        } else {
            vec![title]
        };
        if !detail.is_empty() {
            lines.push(detail)
        }
        let height = lines.len() + if compact { 0 } else { 2 };
        let pos = self.prefs["toast_position"]
            .as_str()
            .unwrap_or("bottom-center");
        let x = if pos.ends_with("-left") {
            2
        } else if pos.ends_with("-right") {
            self.w - width - 2
        } else {
            (self.w - width) / 2
        };
        let y = if pos.starts_with("top-") {
            2
        } else {
            bottom.saturating_sub(height)
        };
        Some(ToastLayout {
            x,
            y,
            width,
            height,
            compact,
            padding,
            lines,
        })
    }
    pub(super) fn dismiss_toast(&mut self, x: usize, y: usize) -> bool {
        if self.toast_layout(self.footer_top()).is_some_and(|t| {
            (t.x..t.x + t.width).contains(&x) && (t.y..t.y + t.height).contains(&y)
        }) {
            self.toast = None;
            true
        } else {
            false
        }
    }
    pub(super) fn draw_toast(&self, f: &mut Frame, bottom: usize) {
        let Some(t) = self.toast_layout(bottom) else {
            return;
        };
        let body = f.dialog_style(false);
        let bold = f.dialog_style(true);
        f.fill(t.x, t.y, t.width, t.height, body);
        if !t.compact {
            f.box_at(t.x, t.y, t.width, t.height, body)
        }
        for (i, l) in t.lines.iter().enumerate() {
            f.line(
                t.x + t.padding / 2,
                t.y + i + usize::from(!t.compact),
                t.width - t.padding,
                l,
                if i == 0 { bold } else { body },
            )
        }
    }
}
struct ToastLayout {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    compact: bool,
    padding: usize,
    lines: Vec<String>,
}
fn detected() -> Vec<(&'static str, &'static str)> {
    AGENTS
        .iter()
        .copied()
        .filter(|a| crate::agents::find(a.0).is_some())
        .collect()
}

impl Model {
    fn bundle_geometry(&self) -> (usize, usize, usize, usize, usize) {
        let w = (self.w - 4).min(76);
        let h = self.h.saturating_sub(self.footer().len() + 4).max(1);
        let pitch = if h >= 10 { 2 } else { 1 };
        let count = (h.saturating_sub(2) / pitch).max(1);
        let first = (self.cursor + 1).saturating_sub(count);
        ((self.w - w) / 2, w, h, pitch, first)
    }
    pub(super) fn community_view(&self, f: &mut Frame) {
        use super::frame::Style::*;
        let (x, w, h, pitch, first) = self.bundle_geometry();
        if self.bundle_log {
            f.section(x, 3, w, self.tr("Installation log"));
            if let Some(op) = &self.bundle_job {
                f.text(
                    Rect::new(x, 4, w, h.saturating_sub(1)),
                    &op.output,
                    self.scroll,
                    Base,
                )
            }
            return;
        }
        f.section(x, 3, w, self.tr("Manage bundles"));
        let state = |i| {
            self.tr(match (self.installed_bundles[i], self.bundles[i]) {
                (true, true) => "Installed",
                (true, false) => "Will remove",
                (false, true) => "Will install",
                (false, false) => "Available",
            })
        };
        for i in first..(first + (h.saturating_sub(2) / pitch).max(1)).min(4) {
            let y = 4 + (i - first) * pitch;
            let selected = i == self.cursor;
            let style = if selected { Selected } else { Base };
            let marker = if selected { "›" } else { " " };
            f.fill(x, y, w, 1, style);
            if i == 3 {
                f.fill(x, y, w, 1, if selected { Selected } else { Bold });
                f.line(
                    x,
                    y,
                    w,
                    &format!("{marker} {}", self.tr("Confirm")),
                    if selected { Selected } else { Bold },
                );
                break;
            }
            let (_, label, source, _) = crate::community::BUNDLES[i];
            let check = if self.bundles[i] { "[x]" } else { "[ ]" };
            let state = if self.bundle_state_error.is_some() {
                ""
            } else {
                state(i)
            };
            let sw = state.width();
            let gap = if !state.is_empty() && w >= sw + 19 {
                sw + 2
            } else {
                0
            };
            f.line(
                x,
                y,
                w - gap,
                &format!("{marker} {check} {}", self.tr(label)),
                style,
            );
            if gap > 0 {
                f.put(x + w - sw - 1, y, state, style)
            }
            if pitch == 2 {
                f.line(x + 6, y + 1, w - 6, source, Muted)
            }
        }
        let mut status = self
            .tr("Check bundles to install. Clear bundles to remove.")
            .to_owned();
        let job = self.bundle_job.as_ref();
        let busy = job.is_some_and(Operation::busy);
        if let Some(e) = &self.bundle_state_error {
            status = format!("{}: {e}", self.tr("Could not read bundle status"))
        } else if busy {
            status = self.tr("Applying bundle changes…").into()
        } else if let Some(e) = job.and_then(|j| j.failure.as_ref()) {
            status = format!("{}: {e}", self.tr("Could not apply all changes"))
        } else if job.is_some_and(|j| !j.output.is_empty()) {
            status = self.tr("Bundle changes applied").into()
        } else if self.bundles != self.installed_bundles {
            status = self.tr("Review your selection, then confirm.").into()
        }
        if job.is_some_and(|j| !j.output.is_empty()) && !busy {
            status = format!("l {} · {status}", self.tr("Log"))
        } else if (5..10).contains(&h)
            && self.cursor < 3
            && !busy
            && self.bundle_state_error.is_none()
            && job.is_none()
        {
            status = format!(
                "{} {}",
                state(self.cursor),
                crate::community::BUNDLES[self.cursor].2
            )
        }
        f.line(x, 3 + h - 1, w, &status, Muted)
    }
    pub(super) fn community_key(&mut self, k: super::KeyEvent) -> Result<bool, String> {
        use super::K;
        if self.bundle_log {
            let h = self.bundle_geometry().2;
            let max = self.bundle_job.as_ref().map_or(0, |op| {
                textwrap::wrap(&op.output, self.bundle_geometry().1)
                    .len()
                    .saturating_sub(h.saturating_sub(1))
            });
            match k.code {
                K::Esc => self.bundle_log = false,
                K::Up => self.scroll = self.scroll.saturating_sub(1),
                K::Down => self.scroll = (self.scroll + 1).min(max),
                K::PageUp => self.scroll = self.scroll.saturating_sub(h - 1),
                K::PageDown => self.scroll = (self.scroll + h - 1).min(max),
                K::End => self.scroll = max,
                K::Home => self.scroll = 0,
                _ => return Ok(false),
            }
        } else {
            match k.code {
                K::Up | K::BackTab => self.cursor = self.cursor.saturating_sub(1),
                K::Down | K::Tab => self.cursor = (self.cursor + 1).min(3),
                K::Home => self.cursor = 0,
                K::End => self.cursor = 3,
                K::Enter | K::Char(' ') => self.toggle_bundle()?,
                K::Char('l') => {
                    self.bundle_log = self
                        .bundle_job
                        .as_ref()
                        .is_some_and(|op| !op.output.is_empty())
                }
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
    pub(super) fn community_mouse(
        &mut self,
        kind: super::MouseEventKind,
        x: usize,
        y: usize,
    ) -> Result<bool, String> {
        use super::{MouseButton, MouseEventKind::*};
        let (left, w, h, pitch, first) = self.bundle_geometry();
        if x < left || x >= left + w || y < 3 || y >= 3 + h {
            return Ok(false);
        }
        match kind {
            ScrollUp if self.bundle_log => self.scroll = self.scroll.saturating_sub(3),
            ScrollDown if self.bundle_log => self.scroll += 3,
            ScrollUp => self.cursor = self.cursor.saturating_sub(1),
            ScrollDown => self.cursor = (self.cursor + 1).min(3),
            Down(MouseButton::Left) if y > 3 && !self.bundle_log => {
                let i = first + (y - 4) / pitch;
                if i < 4 {
                    self.cursor = i;
                    self.toggle_bundle()?
                }
            }
            _ => (),
        }
        Ok(true)
    }
}
