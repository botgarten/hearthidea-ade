//! Starts, tracks and persists agent sessions and plain terminals. Each session runs in a PTY
//! (inside nono); its output is scanned for OSC 7501 and the bell, its status comes from the
//! agent's hooks (Claude Code), its notify command (Codex) or terminal heuristics (others).
//! Agent hooks (Kiro format) fire when a turn ends.

use crate::hooks::{self, AgentHook, FileChange, HookAction, HookTrigger};
use crate::journal::{Journal, JournalTree, LineReader};
use crate::osc::OscScanner;
use crate::status::{AgentStatus, ProgramStatus, ProgramStatusSummary, TurnClock, now_ms};
use base64::Engine;
use hearth_core::{HearthError, HearthResult, paths};
use hearth_sandbox::{AgentKind, AgentLaunchRequest, CommandRequest, LaunchOptions, SandboxPurpose, StatusSource};
use parking_lot::Mutex;
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// Where the host reports to (the Tauri app forwards these to the UI).
pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: HostEvent);
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HostEvent {
    /// The session list or a session's state changed.
    #[serde(rename_all = "camelCase")]
    Runs { runs: Vec<RunView> },
    /// Terminal output (base64) of a session or terminal.
    #[serde(rename_all = "camelCase")]
    Output { id: String, data: String },
    /// A session needs the user (question, approval, finished, failed).
    #[serde(rename_all = "camelCase")]
    Attention { id: String, title: String, status: AgentStatus, detail: Option<String> },
    /// The agent may have changed files in `directory`.
    #[serde(rename_all = "camelCase")]
    FilesChanged { id: String, directory: String },
    #[serde(rename_all = "camelCase")]
    Journal { id: String },
    #[serde(rename_all = "camelCase")]
    TerminalExit { id: String, code: Option<i32> },
    #[serde(rename_all = "camelCase")]
    HookActivity { activity: Vec<HookActivity> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Purpose {
    Session,
    Login,
}

/// What the UI shows of a session.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    pub id: String,
    pub kind: AgentKind,
    pub kind_name: String,
    pub directory: String,
    pub folder_name: String,
    pub purpose: Purpose,
    pub title: String,
    pub status: AgentStatus,
    pub clock: TurnClock,
    pub progress: Option<u8>,
    pub detail: Option<String>,
    pub session_id: Option<String>,
    pub options: LaunchOptions,
    pub created: u64,
    pub updated: u64,
    pub is_running: bool,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub restart_pending: bool,
    pub sandboxed: bool,
    pub can_resume: bool,
    pub launch_count: u32,
    pub has_journal: bool,
}

struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn portable_pty::ChildKiller + Send + Sync>,
}

const SCROLLBACK: usize = 4 * 1024 * 1024;

struct Run {
    id: String,
    kind: AgentKind,
    directory: String,
    purpose: Purpose,
    title: String,
    status: AgentStatus,
    clock: TurnClock,
    progress: Option<u8>,
    reports_program_status: bool,
    detail: Option<String>,
    session_id: Option<String>,
    options: LaunchOptions,
    created: u64,
    updated: u64,
    is_running: bool,
    exit_code: Option<i32>,
    error: Option<String>,
    restart_pending: bool,
    restart_after_exit: bool,
    sandboxed: bool,
    launch_count: u32,
    journal: Journal,
    journal_reader: LineReader,
    event_reader: LineReader,
    pty: Option<Pty>,
    scrollback: VecDeque<u8>,
    /// Files the agent touched during the current turn (for hooks).
    turn_files: BTreeMap<String, FileChange>,
    /// The current turn was started by a hook prompt: it never triggers hooks itself.
    hook_turn: bool,
    hook_prompt_sent: bool,
    last_files_signal: u64,
}

impl Run {
    fn new(kind: AgentKind, directory: String, purpose: Purpose, options: LaunchOptions) -> Self {
        let now = now_ms();
        Run {
            id: uuid::Uuid::new_v4().to_string().to_lowercase(),
            kind,
            directory,
            purpose,
            title: if purpose == Purpose::Login {
                format!("{} – Sign-in", kind.display_name())
            } else {
                kind.display_name().into()
            },
            status: AgentStatus::Inactive,
            clock: TurnClock::new(now),
            progress: None,
            reports_program_status: false,
            detail: None,
            session_id: None,
            options,
            created: now,
            updated: now,
            is_running: false,
            exit_code: None,
            error: None,
            restart_pending: false,
            restart_after_exit: false,
            sandboxed: true,
            launch_count: 0,
            journal: Journal::default(),
            journal_reader: LineReader::default(),
            event_reader: LineReader::default(),
            pty: None,
            scrollback: VecDeque::new(),
            turn_files: BTreeMap::new(),
            hook_turn: false,
            hook_prompt_sent: false,
            last_files_signal: 0,
        }
    }

    fn folder_name(&self) -> String {
        Path::new(&self.directory).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn has_custom_title(&self) -> bool {
        self.title != self.kind.display_name()
    }

    /// Whether the agent can continue this conversation. Claude Code only writes its transcript
    /// with the first message, so a session that never got a prompt has none.
    fn can_resume(&self) -> bool {
        let Some(sid) = &self.session_id else { return false };
        if self.kind != AgentKind::Claude {
            return true;
        }
        let projects = PathBuf::from(hearth_sandbox::agent_home::claude_projects(&paths::support_str()));
        std::fs::read_dir(&projects)
            .map(|rd| rd.filter_map(Result::ok).any(|d| d.path().join(format!("{sid}.jsonl")).exists()))
            .unwrap_or(false)
    }

    fn view(&self) -> RunView {
        RunView {
            id: self.id.clone(),
            kind: self.kind,
            kind_name: self.kind.display_name().into(),
            directory: self.directory.clone(),
            folder_name: self.folder_name(),
            purpose: self.purpose,
            title: self.title.clone(),
            status: self.status,
            clock: self.clock.clone(),
            progress: self.progress,
            detail: self.detail.clone(),
            session_id: self.session_id.clone(),
            options: self.options.clone(),
            created: self.created,
            updated: self.updated,
            is_running: self.is_running,
            exit_code: self.exit_code,
            error: self.error.clone(),
            restart_pending: self.restart_pending,
            sandboxed: self.sandboxed,
            can_resume: self.can_resume(),
            launch_count: self.launch_count,
            has_journal: !self.journal.is_empty(),
        }
    }

    fn run_dir(&self) -> PathBuf {
        paths::run_dir(&self.id)
    }
}

/// A plain terminal (Terminal tool window).
struct Terminal {
    pty: Option<Pty>,
    scrollback: VecDeque<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookActivity {
    pub id: String,
    pub root: String,
    pub hook: String,
    pub detail: String,
    pub outcome: String,
    pub at: u64,
}

struct QueuedPrompt {
    run_id: String,
    text: String,
}

struct Inner {
    runs: Vec<Run>,
    terminals: HashMap<String, Terminal>,
    hook_queue: Vec<QueuedPrompt>,
    activity: VecDeque<HookActivity>,
    watchers: HashMap<String, notify::RecommendedWatcher>,
    journal_enabled: bool,
    dark: bool,
}

pub struct AgentHost {
    inner: Arc<Mutex<Inner>>,
    sink: Arc<dyn EventSink>,
}

fn b64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// The event file lies in the run folder, which the sandbox may write. A session ID goes into
/// the agent's arguments on resume, so it must not look like an option.
pub fn valid_session_id(id: &str) -> bool {
    static RE: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}$").unwrap());
    RE.is_match(id)
}

/// Whether a session in this state can be restarted without interrupting its work.
pub fn restarts_now(status: AgentStatus) -> bool {
    status != AgentStatus::Running && status != AgentStatus::NeedsInput
}

impl AgentHost {
    pub fn new(sink: Arc<dyn EventSink>) -> Arc<Self> {
        let host = Arc::new(AgentHost {
            inner: Arc::new(Mutex::new(Inner {
                runs: vec![],
                terminals: HashMap::new(),
                hook_queue: vec![],
                activity: VecDeque::new(),
                watchers: HashMap::new(),
                journal_enabled: true,
                dark: false,
            })),
            sink,
        });
        host.load();
        let weak = Arc::downgrade(&host);
        std::thread::Builder::new()
            .name("hearth-poller".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    let Some(h) = weak.upgrade() else { break };
                    h.poll();
                }
            })
            .ok();
        host
    }

    pub fn set_journal_enabled(&self, on: bool) {
        self.inner.lock().journal_enabled = on;
    }

    pub fn set_dark(&self, dark: bool) {
        self.inner.lock().dark = dark;
    }

    // MARK: Views

    pub fn runs(&self) -> Vec<RunView> {
        let inner = self.inner.lock();
        let mut v: Vec<RunView> = inner.runs.iter().map(Run::view).collect();
        v.sort_by(|a, b| a.status.priority().cmp(&b.status.priority()).then(b.updated.cmp(&a.updated)));
        v
    }

    fn emit_runs(&self) {
        self.sink.emit(HostEvent::Runs { runs: self.runs() });
    }

    pub fn journal(&self, id: &str) -> Vec<JournalTree> {
        let inner = self.inner.lock();
        inner.runs.iter().find(|r| r.id == id).map(|r| r.journal.tree()).unwrap_or_default()
    }

    pub fn journal_current(&self, id: &str) -> Option<String> {
        let inner = self.inner.lock();
        inner.runs.iter().find(|r| r.id == id).and_then(|r| r.journal.current_id())
    }

    pub fn scrollback(&self, id: &str) -> String {
        let inner = self.inner.lock();
        if let Some(r) = inner.runs.iter().find(|r| r.id == id) {
            let (a, b) = r.scrollback.as_slices();
            return b64(&[a, b].concat());
        }
        if let Some(t) = inner.terminals.get(id) {
            let (a, b) = t.scrollback.as_slices();
            return b64(&[a, b].concat());
        }
        String::new()
    }

    pub fn hook_activity(&self) -> Vec<HookActivity> {
        self.inner.lock().activity.iter().cloned().collect()
    }

    // MARK: Lifecycle

    pub fn start(
        self: &Arc<Self>,
        kind: AgentKind,
        directory: String,
        purpose: Purpose,
        options: LaunchOptions,
        resume_session: Option<String>,
    ) -> HearthResult<String> {
        let mut run = Run::new(kind, directory, purpose, options);
        if let Some(sid) = resume_session.filter(|s| valid_session_id(s)) {
            run.session_id = Some(sid);
        }
        let id = run.id.clone();
        self.inner.lock().runs.push(run);
        self.launch(&id);
        self.save();
        self.emit_runs();
        Ok(id)
    }

    /// Restarts a finished session, continuing the agent's conversation when it supports that.
    pub fn resume(self: &Arc<Self>, id: &str) {
        let running = self.inner.lock().runs.iter().find(|r| r.id == id).map(|r| r.is_running);
        if running == Some(false) {
            self.launch(id);
            self.emit_runs();
        }
    }

    pub fn stop(&self, id: &str) {
        let mut inner = self.inner.lock();
        if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
            if let Some(p) = r.pty.as_mut() {
                let _ = p.killer.kill();
            }
        }
    }

    pub fn stop_all(&self) {
        let mut inner = self.inner.lock();
        for r in inner.runs.iter_mut() {
            if let Some(p) = r.pty.as_mut() {
                let _ = p.killer.kill();
            }
        }
        for t in inner.terminals.values_mut() {
            if let Some(p) = t.pty.as_mut() {
                let _ = p.killer.kill();
            }
        }
    }

    pub fn remove(&self, id: &str) {
        self.stop(id);
        {
            let mut inner = self.inner.lock();
            inner.runs.retain(|r| r.id != id);
        }
        let _ = std::fs::remove_dir_all(paths::run_dir(id));
        self.save();
        self.reconcile_watchers();
        self.emit_runs();
    }

    pub fn rename(&self, id: &str, title: &str) {
        let t = title.trim();
        if t.is_empty() {
            return;
        }
        {
            let mut inner = self.inner.lock();
            if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
                r.title = t.chars().take(120).collect();
            }
        }
        self.save();
        self.emit_runs();
    }

    /// Selecting a finished session counts as having seen its result.
    pub fn acknowledge(&self, id: &str) {
        let mut changed = false;
        {
            let mut inner = self.inner.lock();
            if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
                if r.status == AgentStatus::Done {
                    let new = if r.is_running { AgentStatus::Idle } else { AgentStatus::Inactive };
                    r.clock.transition(r.status, new, now_ms());
                    r.status = new;
                    changed = true;
                }
            }
        }
        if changed {
            self.emit_runs();
        }
    }

    /// Restarts running sessions so new sandbox settings apply. A session in the middle of a
    /// turn restarts when the turn ends.
    pub fn restart_running(self: &Arc<Self>) {
        let mut now = vec![];
        {
            let mut inner = self.inner.lock();
            for r in inner.runs.iter_mut().filter(|r| r.is_running && r.purpose == Purpose::Session) {
                if restarts_now(r.status) {
                    now.push(r.id.clone());
                } else {
                    r.restart_pending = true;
                }
            }
        }
        for id in now {
            self.restart_now(&id);
        }
        self.emit_runs();
    }

    fn restart_now(&self, id: &str) {
        let mut inner = self.inner.lock();
        if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
            r.restart_pending = false;
            r.restart_after_exit = true;
            if let Some(p) = r.pty.as_mut() {
                let _ = p.killer.kill();
            }
        }
    }

    pub fn running_count(&self) -> usize {
        self.inner.lock().runs.iter().filter(|r| r.is_running).count()
    }

    fn launch(self: &Arc<Self>, id: &str) {
        let (kind, directory, purpose, args, journal, dark, restarted) = {
            let mut inner = self.inner.lock();
            let journal = inner.journal_enabled;
            let dark = inner.dark;
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            r.error = None;
            r.exit_code = None;
            let args = if r.purpose == Purpose::Login {
                r.kind.login_arguments().unwrap_or_default()
            } else {
                if !r.can_resume() || !r.session_id.as_deref().map(valid_session_id).unwrap_or(true) {
                    r.session_id = None;
                }
                // Copilot reports no session ID, but `--session-id` lets us choose one: the same
                // ID later continues exactly this window's conversation.
                if r.kind == AgentKind::Copilot && r.session_id.is_none() {
                    r.session_id = Some(uuid::Uuid::new_v4().to_string());
                }
                r.kind.arguments(r.session_id.as_deref(), &r.options)
            };
            (r.kind, r.directory.clone(), r.purpose, args, journal, dark, r.launch_count > 0)
        };
        // Enabled agent plugins: loaded through the command line, read-only in the sandbox.
        let plugins = if purpose == Purpose::Session { hearth_plugins::mounts(kind) } else { vec![] };
        let mut args = args;
        let mut front = hearth_plugins::arguments(kind, &plugins);
        front.append(&mut args);
        let launch = hearth_sandbox::manager::prepare_agent(AgentLaunchRequest {
            kind,
            run_id: id,
            directory: &directory,
            arguments: front,
            status_hooks: purpose == Purpose::Session,
            journal,
            dark_background: Some(dark),
            plugin_dirs: plugins.iter().map(|m| m.dir.clone()).collect(),
            plugin_domains: plugins.iter().flat_map(|m| m.domains.iter().cloned()).collect(),
        });
        let launch = match launch {
            Ok(l) => l,
            Err(e) => {
                let mut inner = self.inner.lock();
                if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
                    r.error = Some(e.to_string());
                    r.clock.transition(r.status, AgentStatus::Blocked, now_ms());
                    r.status = AgentStatus::Blocked;
                }
                return;
            }
        };
        let events = paths::run_dir(id).join("events.jsonl");
        let spawned = spawn_pty(&launch.executable, &launch.arguments, &launch.environment, &launch.directory);
        let mut inner = self.inner.lock();
        let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
        r.sandboxed = launch.sandboxed;
        // Read only events written from now on.
        r.event_reader = LineReader::at_end(&events);
        match spawned {
            Err(e) => {
                r.error = Some(e.to_string());
                r.status = AgentStatus::Blocked;
            }
            Ok((pty, reader, child)) => {
                if restarted {
                    push_scrollback(&mut r.scrollback, b"\r\n\x1b[2m-- restarted --\x1b[0m\r\n");
                    self.sink.emit(HostEvent::Output {
                        id: id.into(),
                        data: b64(b"\r\n\x1b[2m-- restarted --\x1b[0m\r\n"),
                    });
                }
                r.pty = Some(pty);
                r.is_running = true;
                r.launch_count += 1;
                r.reports_program_status = false;
                r.progress = None;
                r.clock.transition(r.status, AgentStatus::Idle, now_ms());
                r.status = AgentStatus::Idle;
                r.updated = now_ms();
                drop(inner);
                self.spawn_reader(id.to_string(), reader, child, true);
                self.reconcile_watchers();
            }
        }
    }

    fn spawn_reader(
        self: &Arc<Self>,
        id: String,
        mut reader: Box<dyn Read + Send>,
        mut child: Box<dyn portable_pty::Child + Send + Sync>,
        is_run: bool,
    ) {
        let weak: Weak<AgentHost> = Arc::downgrade(self);
        std::thread::Builder::new()
            .name(format!("pty-{id}"))
            .spawn(move || {
                let mut scanner = OscScanner::default();
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let n = match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    let Some(host) = weak.upgrade() else { return };
                    let res = scanner.scan(&buf[..n]);
                    host.output(&id, &res.output, is_run);
                    if is_run {
                        if !res.status.is_empty() {
                            host.program_status(&id, &res.status);
                        }
                        if res.bell {
                            host.bell(&id);
                        }
                    }
                }
                let code = child.wait().ok().map(|s| s.exit_code() as i32);
                if let Some(host) = weak.upgrade() {
                    if is_run {
                        host.process_exited(&id, code);
                    } else {
                        host.terminal_exited(&id, code);
                    }
                }
            })
            .ok();
    }

    fn output(&self, id: &str, data: &[u8], is_run: bool) {
        if data.is_empty() {
            return;
        }
        {
            let mut inner = self.inner.lock();
            if is_run {
                if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
                    push_scrollback(&mut r.scrollback, data);
                }
            } else if let Some(t) = inner.terminals.get_mut(id) {
                push_scrollback(&mut t.scrollback, data);
            }
        }
        self.sink.emit(HostEvent::Output { id: id.into(), data: b64(data) });
    }

    fn process_exited(self: &Arc<Self>, id: &str, code: Option<i32>) {
        let restart;
        {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            r.is_running = false;
            r.pty = None;
            r.progress = None;
            r.restart_pending = false;
            r.exit_code = code;
            restart = std::mem::take(&mut r.restart_after_exit);
        }
        self.poll_run(id);
        let mut failed = None;
        {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            if r.status != AgentStatus::Done {
                r.clock.transition(r.status, AgentStatus::Inactive, now_ms());
                r.status = AgentStatus::Inactive;
            }
            if !restart {
                if let Some(c) = code.filter(|c| *c != 0) {
                    if now_ms().saturating_sub(r.updated) < 3000 {
                        // Failed right at startup: show nono's/the agent's reason from the log.
                        r.error = Some(last_log_lines(&r.run_dir()).unwrap_or_else(|| format!("Exited with code {c}.")));
                        r.status = AgentStatus::Blocked;
                        failed = Some((r.title.clone(), r.error.clone()));
                    }
                }
            }
            r.updated = now_ms();
        }
        self.files_changed(id);
        if restart {
            self.launch(id);
        }
        if let Some((title, detail)) = failed {
            self.sink.emit(HostEvent::Attention { id: id.into(), title, status: AgentStatus::Blocked, detail });
        }
        self.save();
        self.reconcile_watchers();
        self.emit_runs();
    }

    // MARK: Input

    pub fn write(&self, id: &str, data: &[u8]) {
        let mut user_enter = false;
        {
            let mut inner = self.inner.lock();
            if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
                if let Some(p) = r.pty.as_mut() {
                    let _ = p.writer.write_all(data);
                    let _ = p.writer.flush();
                }
                user_enter = r.is_running
                    && !r.reports_program_status
                    && r.kind.status_source() != StatusSource::Hooks
                    && data.contains(&13);
            } else if let Some(t) = inner.terminals.get_mut(id) {
                if let Some(p) = t.pty.as_mut() {
                    let _ = p.writer.write_all(data);
                    let _ = p.writer.flush();
                }
            }
        }
        if user_enter {
            self.set(id, AgentStatus::Running, None);
        }
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) {
        let size = PtySize { rows: rows.max(2), cols: cols.max(10), pixel_width: 0, pixel_height: 0 };
        let inner = self.inner.lock();
        if let Some(p) = inner.runs.iter().find(|r| r.id == id).and_then(|r| r.pty.as_ref()) {
            let _ = p.master.resize(size);
        } else if let Some(p) = inner.terminals.get(id).and_then(|t| t.pty.as_ref()) {
            let _ = p.master.resize(size);
        }
    }

    /// Types a prompt into the agent's terminal and submits it (bracketed paste, then Enter).
    pub fn send_prompt(&self, id: &str, text: &str) -> HearthResult<()> {
        let line = hooks::one_line(text);
        {
            let mut inner = self.inner.lock();
            let r = inner.runs.iter_mut().find(|r| r.id == id).ok_or_else(|| HearthError::not_found("Session not found"))?;
            let p = r.pty.as_mut().ok_or_else(|| HearthError::invalid("The session is not running."))?;
            p.writer.write_all(b"\x1b[200~")?;
            p.writer.write_all(line.as_bytes())?;
            p.writer.write_all(b"\x1b[201~")?;
            p.writer.flush()?;
        }
        let inner = self.inner.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            let mut inner = inner.lock();
            if let Some(p) = inner.runs.iter_mut().find(|r| r.id == id).and_then(|r| r.pty.as_mut()) {
                let _ = p.writer.write_all(b"\r");
                let _ = p.writer.flush();
            }
        });
        Ok(())
    }

    // MARK: Status

    fn bell(&self, id: &str) {
        let applies = {
            let inner = self.inner.lock();
            inner.runs.iter().find(|r| r.id == id).is_some_and(|r| {
                r.is_running && !r.reports_program_status && r.kind.status_source() == StatusSource::Terminal
            })
        };
        if applies {
            self.set(id, AgentStatus::NeedsInput, Some("The agent needs your attention.".into()));
        }
    }

    /// OSC 7501 records from any program in the session's terminal.
    fn program_status(&self, id: &str, records: &[Option<ProgramStatus>]) {
        // A clear (`None`) drops everything before it.
        let start = records.iter().rposition(Option::is_none).map(|i| i + 1).unwrap_or(0);
        let list: Vec<ProgramStatus> = records[start..].iter().flatten().cloned().collect();
        let cleared = start > 0;
        let action = {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            if !r.is_running {
                return;
            }
            r.reports_program_status = true;
            match ProgramStatusSummary::summarize(&list) {
                None if cleared => {
                    r.progress = None;
                    if matches!(r.status, AgentStatus::Running | AgentStatus::NeedsInput | AgentStatus::Blocked) {
                        Some((AgentStatus::Idle, None))
                    } else {
                        None
                    }
                }
                None => None,
                Some(s) => {
                    r.progress = s.progress;
                    if (s.status == AgentStatus::Idle && r.status == AgentStatus::Done)
                        || (s.status == r.status && s.detail == r.detail)
                    {
                        None
                    } else {
                        Some((s.status, s.detail))
                    }
                }
            }
        };
        if let Some((status, detail)) = action {
            self.set(id, status, detail);
            if status == AgentStatus::Done {
                self.files_changed(id);
            }
        } else {
            self.emit_runs();
        }
    }

    fn set(&self, id: &str, status: AgentStatus, detail: Option<String>) {
        let mut attention = None;
        let mut restart = false;
        let mut turn_end = None;
        {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            let old = r.status;
            let changed = old != status;
            r.clock.transition(old, status, now_ms());
            r.status = status;
            r.detail = if status.needs_attention() { detail } else { None };
            r.updated = now_ms();
            if changed && status == AgentStatus::Running {
                // A turn starts: a prompt Hearth's hooks just sent marks it as a hook turn.
                r.hook_turn = std::mem::take(&mut r.hook_prompt_sent);
                r.turn_files.clear();
            }
            if changed && status == AgentStatus::Done {
                let files = std::mem::take(&mut r.turn_files);
                if !std::mem::take(&mut r.hook_turn) {
                    turn_end = Some((r.directory.clone(), files));
                }
            }
            if changed && status.needs_attention() {
                attention = Some((r.title.clone(), r.detail.clone()));
            }
            if r.restart_pending && r.is_running && restarts_now(status) {
                restart = true;
            }
        }
        if let Some((title, detail)) = attention {
            self.sink.emit(HostEvent::Attention { id: id.into(), title, status, detail });
        }
        if restart {
            self.restart_now(id);
        }
        if let Some((root, files)) = turn_end {
            self.turn_finished(id, &root, files);
        }
        self.emit_runs();
    }

    fn files_changed(&self, id: &str) {
        let dir = {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            let now = now_ms();
            if now.saturating_sub(r.last_files_signal) < 1000 {
                return;
            }
            r.last_files_signal = now;
            r.directory.clone()
        };
        self.sink.emit(HostEvent::FilesChanged { id: id.into(), directory: dir });
    }

    fn poll(self: &Arc<Self>) {
        let ids: Vec<String> = self.inner.lock().runs.iter().filter(|r| r.is_running).map(|r| r.id.clone()).collect();
        for id in ids {
            self.poll_run(&id);
        }
        self.flush_hook_queue();
    }

    fn poll_run(&self, id: &str) {
        let (events, journal_changed) = {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            let dir = r.run_dir();
            let lines = r.journal_reader.poll(&hearth_sandbox::journal_support::path(&dir));
            let mut changed = false;
            for l in &lines {
                changed |= r.journal.apply(l);
            }
            (r.event_reader.poll(&dir.join("events.jsonl")), changed)
        };
        if journal_changed {
            self.sink.emit(HostEvent::Journal { id: id.into() });
        }
        for e in events {
            self.apply_event(id, &e);
        }
    }

    fn apply_event(&self, id: &str, event: &serde_json::Value) {
        let s = |k: &str| event.get(k).and_then(|v| v.as_str()).map(String::from);
        let sid = s("session_id").or_else(|| s("thread-id"));
        let mut save = false;
        let current;
        {
            let mut inner = self.inner.lock();
            let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) else { return };
            if let Some(sid) = sid.filter(|s| valid_session_id(s)) {
                if r.session_id.as_ref() != Some(&sid) {
                    r.session_id = Some(sid);
                    save = true;
                }
            }
            current = r.status;
        }
        let name = s("hook_event_name").or_else(|| s("type")).unwrap_or_default();
        match name.as_str() {
            "SessionStart" => {
                if current != AgentStatus::Running {
                    self.set(id, AgentStatus::Idle, None);
                }
            }
            "UserPromptSubmit" => {
                if let Some(prompt) = s("prompt") {
                    let mut inner = self.inner.lock();
                    if let Some(r) = inner.runs.iter_mut().find(|r| r.id == id) {
                        if !r.has_custom_title() && !prompt.starts_with("[Hook ") {
                            let line = prompt.lines().next().unwrap_or(&prompt);
                            r.title = line.chars().take(60).collect();
                            save = true;
                        }
                    }
                }
                self.set(id, AgentStatus::Running, None);
            }
            "PreToolUse" => self.set(id, AgentStatus::Running, None),
            "PostToolUse" => self.files_changed(id),
            "PermissionRequest" => {
                let detail = s("tool_name").map(|t| format!("Wants to use {t}.")).unwrap_or("Waiting for approval.".into());
                self.set(id, AgentStatus::NeedsInput, Some(detail));
            }
            "Notification" => {
                if s("notification_type").as_deref() == Some("idle_prompt") {
                    if current != AgentStatus::Done {
                        self.set(id, AgentStatus::Idle, None);
                    }
                } else {
                    self.set(id, AgentStatus::NeedsInput, s("message"));
                }
            }
            "Stop" | "agent-turn-complete" => {
                self.files_changed(id);
                let summary = s("last_assistant_message")
                    .or_else(|| s("last-assistant-message"))
                    .and_then(|m| hearth_core::text::clean_spaced(Some(&m), 140));
                self.set(id, AgentStatus::Done, summary);
            }
            _ => {}
        }
        if save {
            self.save();
        }
    }

    /// Marks a journal entry as revoked and tells the agent.
    pub fn revoke(&self, id: &str, node: &str, reason: &str) -> HearthResult<()> {
        let (prompt, path, running) = {
            let inner = self.inner.lock();
            let r = inner.runs.iter().find(|r| r.id == id).ok_or_else(|| HearthError::not_found("Session not found"))?;
            if r.journal.node(node).is_none() {
                return Err(HearthError::not_found("Entry not found"));
            }
            (r.journal.revoke_prompt(node, reason), hearth_sandbox::journal_support::path(&r.run_dir()), r.is_running)
        };
        let mut line = serde_json::json!({"t": "revoke", "target": node, "by": "user"});
        if let Some(r) = hearth_core::text::clean_spaced(Some(reason), crate::journal::MAX_TEXT) {
            line["reason"] = r.into();
        }
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(path)?;
        writeln!(f, "{line}")?;
        self.poll_run(id);
        if running {
            self.send_prompt(id, &prompt)?;
        }
        Ok(())
    }

    // MARK: Hooks

    fn reconcile_watchers(&self) {
        use notify::{RecursiveMode, Watcher};
        let roots: std::collections::HashSet<String> = {
            let inner = self.inner.lock();
            inner.runs.iter().filter(|r| r.is_running && r.purpose == Purpose::Session).map(|r| r.directory.clone()).collect()
        };
        let mut inner = self.inner.lock();
        inner.watchers.retain(|root, _| roots.contains(root));
        for root in roots {
            if inner.watchers.contains_key(&root) {
                continue;
            }
            let weak = Arc::downgrade(&self.inner);
            let r2 = root.clone();
            let resolved = paths::resolve(&root);
            let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                let Ok(ev) = res else { return };
                let Some(inner) = weak.upgrade() else { return };
                let kind = match ev.kind {
                    notify::EventKind::Create(_) => FileChange::Created,
                    notify::EventKind::Modify(notify::event::ModifyKind::Metadata(_)) => return,
                    notify::EventKind::Modify(_) => FileChange::Saved,
                    notify::EventKind::Remove(_) => FileChange::Deleted,
                    _ => return,
                };
                let mut inner = inner.lock();
                for path in &ev.paths {
                    let p = path.to_string_lossy();
                    let rel = p
                        .strip_prefix(&format!("{resolved}/"))
                        .or_else(|| p.strip_prefix(&format!("{r2}/")))
                        .map(String::from);
                    let Some(rel) = rel else { continue };
                    if hooks::ignored(&rel) || path.is_dir() {
                        continue;
                    }
                    let kind = if kind != FileChange::Deleted && !path.exists() { FileChange::Deleted } else { kind };
                    for r in inner.runs.iter_mut().filter(|r| r.directory == r2 && r.status == AgentStatus::Running) {
                        let entry = r.turn_files.entry(rel.clone()).or_insert(kind);
                        // Created then saved stays "created"; anything then deleted is "deleted".
                        if kind == FileChange::Deleted || *entry != FileChange::Created {
                            *entry = kind;
                        }
                    }
                }
            });
            if let Ok(mut w) = watcher {
                if w.watch(Path::new(&root), RecursiveMode::Recursive).is_ok() {
                    inner.watchers.insert(root, w);
                }
            }
        }
    }

    fn turn_finished(&self, run_id: &str, root: &str, files: BTreeMap<String, FileChange>) {
        let set = hooks::load(root);
        for hook in set.hooks.iter().filter(|h| h.enabled && h.supported && h.trusted) {
            let Some(trigger) = hook.trigger else { continue };
            if trigger.is_file_trigger() {
                let matched: Vec<String> = files
                    .iter()
                    .filter(|(p, k)| k.trigger() == trigger && hook.matches(p))
                    .map(|(p, _)| p.clone())
                    .collect();
                if !matched.is_empty() {
                    self.fire(hook, root, Some(run_id), matched);
                }
            } else if trigger == HookTrigger::Stop {
                self.fire(hook, root, Some(run_id), vec![]);
            }
        }
    }

    /// Runs a hook by hand (Manual trigger or ▶ in the Hooks tool window).
    pub fn run_hook(&self, root: &str, hook_id: &str, run_id: Option<&str>) -> HearthResult<()> {
        let set = hooks::load(root);
        let hook = set.hooks.iter().find(|h| h.id == hook_id).ok_or_else(|| HearthError::not_found("Hook not found"))?;
        if !hook.trusted {
            return Err(HearthError::invalid("Allow this hook file first."));
        }
        let run = run_id.map(String::from).or_else(|| {
            let inner = self.inner.lock();
            inner.runs.iter().filter(|r| r.is_running && r.directory == root).max_by_key(|r| r.updated).map(|r| r.id.clone())
        });
        self.fire(hook, root, run.as_deref(), vec![]);
        Ok(())
    }

    pub fn trust_hook_file(&self, root: &str, file: &str) -> HearthResult<()> {
        let path = paths::safe_relative(root, file).ok_or_else(|| HearthError::invalid("Invalid hook file"))?;
        let data = std::fs::read(path)?;
        hooks::HookTrust::load().trust(file, root, &hooks::hash(&data));
        Ok(())
    }

    fn log_activity(&self, root: &str, hook: &AgentHook, detail: &str, outcome: &str) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let list = {
            let mut inner = self.inner.lock();
            inner.activity.push_front(HookActivity {
                id: id.clone(),
                root: root.into(),
                hook: hook.name.clone(),
                detail: detail.chars().take(300).collect(),
                outcome: outcome.into(),
                at: now_ms(),
            });
            inner.activity.truncate(100);
            inner.activity.iter().cloned().collect()
        };
        self.sink.emit(HostEvent::HookActivity { activity: list });
        id
    }


    fn fire(&self, hook: &AgentHook, root: &str, run_id: Option<&str>, files: Vec<String>) {
        match &hook.action {
            HookAction::Agent { prompt } => {
                let Some(run_id) = run_id else {
                    self.log_activity(root, hook, "No running agent in this project", "noAgent");
                    return;
                };
                let text = hooks::prompt(hook, &files, prompt);
                self.inner.lock().hook_queue.push(QueuedPrompt { run_id: run_id.into(), text });
                self.log_activity(root, hook, &files.join(", "), "queued");
            }
            HookAction::Command { command, timeout } => {
                let act = self.log_activity(root, hook, command, "running");
                let req = CommandRequest {
                    purpose: SandboxPurpose::Build,
                    root,
                    cwd: None,
                    script: command.clone(),
                    open_ports: vec![],
                    git_hosts: vec![],
                    extra_env: BTreeMap::new(),
                };
                let launch = hearth_sandbox::manager::prepare_command(req);
                let hook = hook.clone();
                let run_id = run_id.map(String::from);
                let timeout = Duration::from_secs(timeout.unwrap_or(120).clamp(5, 3600));
                let inner = self.inner.clone();
                let sink = self.sink.clone();
                std::thread::spawn(move || {
                    let (code, output) = match launch {
                        Ok(l) => run_to_end(&l, timeout),
                        Err(e) => (Some(-1), e.to_string()),
                    };
                    let ok = code == Some(0);
                    let outcome = if ok { "commandOK".to_string() } else { format!("commandFailed:{}", code.unwrap_or(-1)) };
                    let mut g = inner.lock();
                    if let Some(a) = g.activity.iter_mut().find(|a| a.id == act) {
                        a.outcome = outcome;
                    }
                    if !ok {
                        if let Some(run_id) = run_id {
                            let text = hooks::failure_prompt(&hook, &hook_command(&hook), code, &output, &files);
                            g.hook_queue.push(QueuedPrompt { run_id, text });
                        }
                    }
                    let list = g.activity.iter().cloned().collect();
                    drop(g);
                    sink.emit(HostEvent::HookActivity { activity: list });
                });
            }
            HookAction::Unsupported { .. } => {}
        }
    }

    /// Sends queued hook prompts to agents that are free again, one per agent per poll.
    fn flush_hook_queue(&self) {
        let ready: Vec<(String, String)> = {
            let mut inner = self.inner.lock();
            let mut sent_to = std::collections::HashSet::new();
            let mut ready = vec![];
            let queue = std::mem::take(&mut inner.hook_queue);
            let mut keep = vec![];
            for q in queue {
                match inner.runs.iter().find(|r| r.id == q.run_id) {
                    // Session gone or ended: drop the prompt.
                    None => {}
                    Some(r) if !r.is_running => {}
                    Some(r) if matches!(r.status, AgentStatus::Running | AgentStatus::NeedsInput) => keep.push(q),
                    Some(_) => {
                        if sent_to.insert(q.run_id.clone()) {
                            ready.push((q.run_id, q.text))
                        } else {
                            keep.push(q)
                        }
                    }
                }
            }
            inner.hook_queue = keep;
            for (id, _) in &ready {
                if let Some(r) = inner.runs.iter_mut().find(|r| &r.id == id) {
                    r.hook_prompt_sent = true;
                }
            }
            ready
        };
        for (id, text) in ready {
            let _ = self.send_prompt(&id, &text);
        }
    }

    // MARK: Plain terminals

    /// Starts a terminal in `directory`; sandboxed unless `host` is set.
    pub fn open_terminal(self: &Arc<Self>, directory: &str, host: bool) -> HearthResult<String> {
        let id = format!("term-{}", uuid::Uuid::new_v4().simple());
        let launch = if host {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            let mut env: BTreeMap<String, String> = std::env::vars().collect();
            env.insert("TERM".into(), "xterm-256color".into());
            env.insert("COLORTERM".into(), "truecolor".into());
            env.insert("TERM_PROGRAM".into(), "hearth".into());
            env.insert("PATH".into(), hearth_core::env::path_value(&[]));
            hearth_sandbox::Launch {
                executable: shell,
                arguments: vec!["-l".into()],
                environment: env,
                directory: paths::resolve(directory),
                sandboxed: false,
            }
        } else {
            hearth_sandbox::manager::prepare_agent(AgentLaunchRequest {
                kind: AgentKind::Shell,
                run_id: &id,
                directory,
                arguments: AgentKind::Shell.resume_arguments(None),
                status_hooks: false,
                journal: false,
                dark_background: Some(self.inner.lock().dark),
                plugin_dirs: vec![],
                plugin_domains: vec![],
            })?
        };
        let (pty, reader, child) = spawn_pty(&launch.executable, &launch.arguments, &launch.environment, &launch.directory)?;
        self.inner.lock().terminals.insert(id.clone(), Terminal { pty: Some(pty), scrollback: VecDeque::new() });
        self.spawn_reader(id.clone(), reader, child, false);
        Ok(id)
    }

    pub fn close_terminal(&self, id: &str) {
        let mut inner = self.inner.lock();
        if let Some(mut t) = inner.terminals.remove(id) {
            if let Some(p) = t.pty.as_mut() {
                let _ = p.killer.kill();
            }
        }
        let _ = std::fs::remove_dir_all(paths::run_dir(id));
    }

    fn terminal_exited(&self, id: &str, code: Option<i32>) {
        if let Some(t) = self.inner.lock().terminals.get_mut(id) {
            t.pty = None;
        }
        self.sink.emit(HostEvent::TerminalExit { id: id.into(), code });
    }

    // MARK: Persistence (same file and format as Hearth 1.x: dates are seconds since 2001)

    fn store_path() -> PathBuf {
        paths::support_dir().join("runs.json")
    }

    fn load(&self) {
        let Ok(data) = std::fs::read(Self::store_path()) else { return };
        let Ok(records) = serde_json::from_slice::<Vec<Record>>(&data) else { return };
        let mut inner = self.inner.lock();
        for rec in records {
            let mut r = Run::new(rec.kind, rec.directory, Purpose::Session, rec.options.unwrap_or_default());
            r.id = rec.id;
            r.title = rec.title;
            r.session_id = rec.session_id.filter(|s| valid_session_id(s));
            r.created = from_ref_date(rec.created);
            r.updated = from_ref_date(rec.updated);
            r.clock = TurnClock::new(r.updated);
            let dir = r.run_dir();
            for l in r.journal_reader.poll(&hearth_sandbox::journal_support::path(&dir)) {
                r.journal.apply(&l);
            }
            inner.runs.push(r);
        }
    }

    pub fn save(&self) {
        let records: Vec<Record> = {
            let inner = self.inner.lock();
            inner
                .runs
                .iter()
                .filter(|r| r.purpose == Purpose::Session)
                .map(|r| Record {
                    id: r.id.clone(),
                    kind: r.kind,
                    directory: r.directory.clone(),
                    title: r.title.clone(),
                    session_id: r.session_id.clone(),
                    options: (!r.options.is_none()).then(|| r.options.clone()),
                    created: to_ref_date(r.created),
                    updated: to_ref_date(r.updated),
                })
                .collect()
        };
        let _ = std::fs::create_dir_all(paths::support_dir());
        if let Ok(d) = serde_json::to_vec(&records) {
            let tmp = Self::store_path().with_extension("json.tmp");
            if std::fs::write(&tmp, d).is_ok() {
                let _ = std::fs::rename(tmp, Self::store_path());
            }
        }
    }
}

fn hook_command(hook: &AgentHook) -> String {
    match &hook.action {
        HookAction::Command { command, .. } => command.clone(),
        _ => String::new(),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    id: String,
    kind: AgentKind,
    directory: String,
    title: String,
    #[serde(rename = "sessionID", default, skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    options: Option<LaunchOptions>,
    created: f64,
    updated: f64,
}

const REF_2001: f64 = 978_307_200.0;

fn from_ref_date(s: f64) -> u64 {
    ((s + REF_2001) * 1000.0).max(0.0) as u64
}

fn to_ref_date(ms: u64) -> f64 {
    ms as f64 / 1000.0 - REF_2001
}

fn push_scrollback(buf: &mut VecDeque<u8>, data: &[u8]) {
    buf.extend(data);
    if buf.len() > SCROLLBACK {
        let excess = buf.len() - SCROLLBACK;
        buf.drain(..excess);
    }
}

fn last_log_lines(run_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(run_dir.join("nono.log")).ok()?;
    let lines: Vec<&str> = text.lines().filter(|l| l.contains("ERROR") || l.contains("error")).collect();
    let tail = &lines[lines.len().saturating_sub(3)..];
    if tail.is_empty() { None } else { Some(tail.join("\n")) }
}

type Spawned = (Pty, Box<dyn Read + Send>, Box<dyn portable_pty::Child + Send + Sync>);

fn spawn_pty(program: &str, args: &[String], env: &BTreeMap<String, String>, cwd: &str) -> HearthResult<Spawned> {
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| HearthError::Io(e.to_string()))?;
    let mut cmd = CommandBuilder::new(program);
    cmd.args(args);
    cmd.env_clear();
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.cwd(cwd);
    let child = pair.slave.spawn_command(cmd).map_err(|e| HearthError::Io(e.to_string()))?;
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().map_err(|e| HearthError::Io(e.to_string()))?;
    let writer = pair.master.take_writer().map_err(|e| HearthError::Io(e.to_string()))?;
    let killer = child.clone_killer();
    Ok((Pty { master: pair.master, writer, killer }, reader, child))
}

/// Runs a prepared command to its end with a timeout; returns exit code (None: timed out) and
/// merged output (last 64 KiB).
pub fn run_to_end(launch: &hearth_sandbox::Launch, timeout: Duration) -> (Option<i32>, String) {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(&launch.executable);
    cmd.args(&launch.arguments)
        .env_clear()
        .envs(&launch.environment)
        .current_dir(&launch.directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (Some(-1), e.to_string()),
    };
    let out = Arc::new(Mutex::new(Vec::<u8>::new()));
    let mut handles = vec![];
    if let Some(mut s) = child.stdout.take() {
        let o = out.clone();
        handles.push(std::thread::spawn(move || {
            let mut b = [0u8; 8192];
            while let Ok(n) = s.read(&mut b) {
                if n == 0 {
                    break;
                }
                o.lock().extend_from_slice(&b[..n]);
            }
        }));
    }
    if let Some(mut s) = child.stderr.take() {
        let o = out.clone();
        handles.push(std::thread::spawn(move || {
            let mut b = [0u8; 8192];
            while let Ok(n) = s.read(&mut b) {
                if n == 0 {
                    break;
                }
                o.lock().extend_from_slice(&b[..n]);
            }
        }));
    }
    let start = std::time::Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break Some(-1),
        }
    };
    for h in handles {
        let _ = h.join();
    }
    let data = out.lock();
    let tail = &data[data.len().saturating_sub(64 * 1024)..];
    (code, String::from_utf8_lossy(tail).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids() {
        assert!(valid_session_id("0b1c-22_aa:x"));
        assert!(!valid_session_id("--evil"));
        assert!(!valid_session_id("a b"));
    }

    #[test]
    fn hearth1_records() {
        let json = r#"[{"id":"x","kind":"claude","directory":"/Users/u/p","title":"T","sessionID":"abc","created":786000000.5,"updated":786000001}]"#;
        let recs: Vec<Record> = serde_json::from_str(json).unwrap();
        assert_eq!(recs[0].session_id.as_deref(), Some("abc"));
        let ms = from_ref_date(recs[0].updated);
        assert!((to_ref_date(ms) - 786000001.0).abs() < 0.01);
    }

    #[test]
    fn restart_rules() {
        assert!(restarts_now(AgentStatus::Idle));
        assert!(!restarts_now(AgentStatus::Running));
        assert!(!restarts_now(AgentStatus::NeedsInput));
    }
}
