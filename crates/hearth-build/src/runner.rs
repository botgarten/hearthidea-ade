//! Runs build tasks and services in Hearth's sandbox (`.build`), streams their output, stops
//! them and probes services' health on their local port.

use crate::detector::{BuildTask, Kind, Tool, valid_name};
use hearth_core::text::shell_quote;
use hearth_core::{HearthError, HearthResult};
use hearth_sandbox::{CommandRequest, SandboxPurpose};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

const PRELUDE: &str = "export TERM=dumb NO_COLOR=1; export GOCACHE=\"${TMPDIR:-/tmp}/hearth/go/cache\" GOMODCACHE=\"${TMPDIR:-/tmp}/hearth/go/mod\" GOPATH=\"${TMPDIR:-/tmp}/hearth/go/path\"";

const PROXY_SETUP: &str = r#"hearth_proxy() { p="${HTTPS_PROXY:-${https_proxy:-}}"; [ -n "$p" ] || return 1; r="${p#*://}"; c=""; case "$r" in *@*) c="${r%%@*}"; r="${r#*@}";; esac; r="${r%%/*}"; HEARTH_PROXY_HOST="${r%:*}"; HEARTH_PROXY_PORT="${r##*:}"; HEARTH_PROXY_USER="${c%%:*}"; HEARTH_PROXY_PASS=""; case "$c" in *:*) HEARTH_PROXY_PASS="${c#*:}";; esac; }"#;

const MAVEN_PROXY: &str = r#"HEARTH_MAVEN_SETTINGS=""; if hearth_proxy; then d="${TMPDIR:-/tmp}/hearth"; mkdir -p "$d"; find "$d" -name 'maven-proxy.*' -mmin +1440 -delete 2>/dev/null; HEARTH_MAVEN_SETTINGS="$(umask 077; mktemp "$d/maven-proxy.XXXXXX")"; { echo '<settings><proxies>'; for proto in https http; do echo "<proxy><id>hearth-sandbox-$proto</id><active>true</active><protocol>$proto</protocol><host>$HEARTH_PROXY_HOST</host><port>$HEARTH_PROXY_PORT</port><username>$HEARTH_PROXY_USER</username><password>$HEARTH_PROXY_PASS</password><nonProxyHosts>localhost|127.0.0.1</nonProxyHosts></proxy>"; done; echo '</proxies></settings>'; } > "$HEARTH_MAVEN_SETTINGS"; fi"#;

const GRADLE_PROXY: &str = r#"if hearth_proxy; then export GRADLE_OPTS="${GRADLE_OPTS:-} -Dhttps.proxyHost=$HEARTH_PROXY_HOST -Dhttps.proxyPort=$HEARTH_PROXY_PORT -Dhttps.proxyUser=$HEARTH_PROXY_USER -Dhttps.proxyPassword=$HEARTH_PROXY_PASS -Dhttp.proxyHost=$HEARTH_PROXY_HOST -Dhttp.proxyPort=$HEARTH_PROXY_PORT -Dhttp.proxyUser=$HEARTH_PROXY_USER -Dhttp.proxyPassword=$HEARTH_PROXY_PASS -Dhttp.nonProxyHosts=localhost|127.0.0.1"; fi"#;

/// The shell script for a task (Maven and Gradle learn the sandbox's proxy). Windows: a cmd.exe
/// command line (the AppContainer has no proxy to learn).
pub fn render(task: &BuildTask, profile: Option<&str>, port: Option<u16>) -> String {
    if cfg!(windows) {
        return render_cmd(task, profile, port);
    }
    let mut lines = vec![PRELUDE.to_string()];
    if let (Some(p), Kind::Service) = (port.or(task.port), task.kind) {
        lines.push(format!("export PORT={p} SERVER_PORT={p}"));
    }
    if let Some(script) = &task.script {
        lines.push(script.clone());
        return lines.join("; ");
    }
    let mut argv = task.argv.clone();
    if task.accepts_profile {
        if let Some(p) = profile.filter(|p| valid_name(p)) {
            argv.push(format!("-P{p}"));
        }
    }
    let q = |v: &[String]| v.iter().map(|s| shell_quote(s)).collect::<Vec<_>>().join(" ");
    match task.tool {
        Tool::Maven if !argv.is_empty() => {
            lines.push(PROXY_SETUP.into());
            lines.push(MAVEN_PROXY.into());
            let exe = shell_quote(&argv[0]);
            let rest = q(&argv[1..]);
            lines.push(format!(
                r#"if [ -n "$HEARTH_MAVEN_SETTINGS" ]; then {exe} -gs "$HEARTH_MAVEN_SETTINGS" {rest}; else {exe} {rest}; fi; hearth_rc=$?; [ -n "$HEARTH_MAVEN_SETTINGS" ] && rm -f "$HEARTH_MAVEN_SETTINGS"; exit $hearth_rc"#
            ));
        }
        Tool::Gradle => {
            lines.push(PROXY_SETUP.into());
            lines.push(GRADLE_PROXY.into());
            lines.push(format!("exec {}", q(&argv)));
        }
        _ => lines.push(format!("exec {}", q(&argv))),
    }
    lines.join("; ")
}

/// The task as one cmd.exe command line: `set` for the environment, then the program.
/// Wrappers (`./mvnw`, `./gradlew`) become their Windows scripts.
pub fn render_cmd(task: &BuildTask, profile: Option<&str>, port: Option<u16>) -> String {
    let mut parts = vec![r#"set "TERM=dumb""#.to_string(), r#"set "NO_COLOR=1""#.into()];
    if let (Some(p), Kind::Service) = (port.or(task.port), task.kind) {
        parts.push(format!(r#"set "PORT={p}""#));
        parts.push(format!(r#"set "SERVER_PORT={p}""#));
    }
    if let Some(script) = &task.script {
        parts.push(script.clone());
        return parts.join(" & ");
    }
    let mut argv = task.argv.clone();
    if task.accepts_profile {
        if let Some(p) = profile.filter(|p| valid_name(p)) {
            argv.push(format!("-P{p}"));
        }
    }
    if let Some(first) = argv.first_mut() {
        let wrapper = |name: &str, ext: &str| -> Option<String> {
            let up = first.strip_suffix(name)?;
            (up == "./" || (!up.is_empty() && up.split('/').filter(|s| !s.is_empty()).all(|s| s == "..")))
                .then(|| format!("{}{name}{ext}", up.replace('/', "\\")))
        };
        if let Some(w) = wrapper("mvnw", ".cmd").or_else(|| wrapper("gradlew", ".bat")) {
            *first = w;
        }
    }
    parts.push(argv.iter().map(|a| hearth_sandbox::windows::quote_arg(a)).collect::<Vec<_>>().join(" "));
    parts.join(" & ")
}

/// Spring Boot runs expose the Actuator endpoints the Spring view reads (Beans, Mappings …),
/// keeping the project's own list. Environment variables beat application.properties.
fn spring_env(root: &str, task: &BuildTask) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    if crate::detector::is_spring_run(task) {
        let dir = std::path::Path::new(&hearth_core::paths::resolve(root)).join(&task.project);
        env.insert("MANAGEMENT_ENDPOINTS_WEB_EXPOSURE_INCLUDE".into(), crate::detector::actuator_exposure(&dir));
    }
    env
}

fn jdwp(port: u16, suspend: bool) -> String {
    format!("-agentlib:jdwp=transport=dt_socket,server=y,suspend={},address=127.0.0.1:{port}", if suspend { "y" } else { "n" })
}

/// The task with a JDWP debug agent in its JVM, and the agent's port, if HIDE can debug
/// it: Spring Boot (`spring-boot:run`, `bootRun`) and tests. Gradle's `--debug-jvm` always
/// listens on 5005. Tests wait for the debugger (`suspend=y`), services don't.
pub fn debug_task(task: &BuildTask, port: u16) -> Option<(BuildTask, u16)> {
    if task.script.is_some() {
        return None;
    }
    let has = |goal: &str| task.argv.iter().any(|a| a == goal);
    let mut t = task.clone();
    match task.tool {
        Tool::Maven if has("spring-boot:run") => t.argv.push(format!("-Dspring-boot.run.jvmArguments={}", jdwp(port, false))),
        Tool::Maven if (has("test") || has("verify")) && !has("-DskipTests") => t.argv.push(format!("-Dmaven.surefire.debug={}", jdwp(port, true))),
        Tool::Gradle if has("bootRun") || has("test") => {
            t.argv.push("--debug-jvm".into());
            return Some((t, 5005));
        }
        _ => return None,
    }
    Some((t, port))
}

/// Sandbox denials look like generic I/O errors to build tools; name the blocked file or host.
pub fn network_hint(output: &str) -> Option<String> {
    let tail: String = output.chars().rev().take(20_000).collect::<Vec<_>>().into_iter().rev().collect();
    let lines: Vec<&str> = tail.lines().filter(|l| !l.starts_with("[WARNING]")).collect();
    let re = regex::Regex::new(r"(/[^\s()]+) \(Operation not permitted\)").unwrap();
    if let Some(c) = lines.iter().find_map(|l| re.captures(l)) {
        return Some(format!(
            "File access denied in the sandbox: {}. Allow the folder in Settings › Sandbox, then run the task again.",
            &c[1]
        ));
    }
    let joined = lines.join("\n");
    if !["Operation not permitted", "403 Forbidden", "CONNECT tunnel failed", "proxyconnect", "Proxy Authentication Required"]
        .iter()
        .any(|p| joined.contains(p))
    {
        return None;
    }
    let host = regex::Regex::new(r"https?://([A-Za-z0-9.-]+\.[A-Za-z]{2,})").unwrap().captures(&joined).map(|c| c[1].to_string());
    Some(format!(
        "Network access denied in the sandbox{}. Allow the host in Settings › Sandbox, then run the task again.",
        host.map(|h| format!(" (probably {h})")).unwrap_or_default()
    ))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", content = "detail", rename_all = "camelCase")]
pub enum RunState {
    Running,
    Succeeded,
    Failed(String),
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildRunView {
    pub id: String,
    pub root: String,
    pub task: BuildTask,
    pub command: String,
    pub state: RunState,
    pub started: u64,
    pub finished: Option<u64>,
    pub port: Option<u16>,
    /// HTTP status of the last health probe (services), `Some(0)` = down.
    pub health: Option<u16>,
    pub note: Option<String>,
    pub sandboxed: bool,
    /// JDWP port of a debug run (the debugger attaches there).
    pub debug_port: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BuildEvent {
    #[serde(rename_all = "camelCase")]
    Runs { runs: Vec<BuildRunView> },
    #[serde(rename_all = "camelCase")]
    Output { id: String, text: String },
}

struct Entry {
    view: BuildRunView,
    child: Option<Arc<Mutex<Child>>>,
    output: String,
}

pub struct BuildRunner {
    runs: Mutex<Vec<Entry>>,
    sink: Box<dyn Fn(BuildEvent) + Send + Sync>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl BuildRunner {
    pub fn new(sink: impl Fn(BuildEvent) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { runs: Mutex::new(vec![]), sink: Box::new(sink) })
    }

    pub fn runs(&self) -> Vec<BuildRunView> {
        self.runs.lock().iter().map(|e| e.view.clone()).collect()
    }

    pub fn output(&self, id: &str) -> String {
        self.runs.lock().iter().find(|e| e.view.id == id).map(|e| e.output.clone()).unwrap_or_default()
    }

    fn emit_runs(&self) {
        (self.sink)(BuildEvent::Runs { runs: self.runs() });
    }

    pub fn start(self: &Arc<Self>, root: &str, task: BuildTask, profile: Option<String>, port: Option<u16>, debug: Option<u16>) -> HearthResult<String> {
        let (task, debug_port) = match debug {
            Some(p) => {
                let (t, p) = debug_task(&task, p).ok_or_else(|| HearthError::invalid(format!("“{}” can't be debugged.", task.title)))?;
                (t, Some(p))
            }
            None => (task, None),
        };
        if let Some(active) = self.runs.lock().iter().find(|e| e.view.root == root && e.view.task.id == task.id && e.view.state == RunState::Running) {
            return Err(HearthError::invalid(format!("“{}” is already running.", active.view.task.title)));
        }
        let cwd = if task.project.is_empty() {
            None
        } else {
            if !valid_name(&task.project) {
                return Err(HearthError::invalid("Invalid project folder."));
            }
            Some(format!("{}/{}", hearth_core::paths::resolve(root), task.project))
        };
        let port = port.or(task.port);
        let script = render(&task, profile.as_deref(), port);
        let launch = hearth_sandbox::manager::prepare_command(CommandRequest {
            purpose: SandboxPurpose::Build,
            root,
            cwd: cwd.as_deref(),
            script: script.clone(),
            open_ports: port.into_iter().chain(debug_port).map(i64::from).collect(),
            git_hosts: vec![],
            extra_env: spring_env(root, &task),
        })?;
        let mut cmd = Command::new(&launch.executable);
        cmd.args(&launch.arguments)
            .env_clear()
            .envs(&launch.environment)
            .current_dir(&launch.directory)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        cmd.process_group(0);
        hearth_core::env::no_window(&mut cmd);
        let mut child = cmd.spawn()?;
        // Windows: the project's sandbox grants stay until the task has ended.
        let lease = launch.lease.clone();
        let id = format!("b{}", uuid::Uuid::new_v4().simple());
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let child = Arc::new(Mutex::new(child));
        self.runs.lock().push(Entry {
            view: BuildRunView {
                id: id.clone(),
                root: root.into(),
                command: task.display(),
                task,
                state: RunState::Running,
                started: now(),
                finished: None,
                port,
                health: None,
                note: None,
                sandboxed: launch.sandboxed,
                debug_port,
            },
            child: Some(child.clone()),
            output: String::new(),
        });
        self.trim_history();
        for stream in [stdout.map(|s| Box::new(s) as Box<dyn Read + Send>), stderr.map(|s| Box::new(s) as Box<dyn Read + Send>)]
            .into_iter()
            .flatten()
        {
            let me = Arc::downgrade(self);
            let id = id.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0u8; 16 * 1024];
                loop {
                    let n = match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    let Some(me) = me.upgrade() else { break };
                    me.append(&id, &String::from_utf8_lossy(&buf[..n]));
                }
            });
        }
        let me = Arc::downgrade(self);
        let id2 = id.clone();
        std::thread::spawn(move || {
            let _lease = lease;
            let mut last_probe = std::time::Instant::now() - Duration::from_secs(10);
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let Some(me) = me.upgrade() else { break };
                let status = child.lock().try_wait();
                match status {
                    Ok(Some(st)) => {
                        std::thread::sleep(Duration::from_millis(150));
                        me.finished(&id2, st.code());
                        break;
                    }
                    Ok(None) => {
                        if let Some(p) = port {
                            if last_probe.elapsed() >= Duration::from_secs(3) {
                                last_probe = std::time::Instant::now();
                                let path = me.runs.lock().iter().find(|e| e.view.id == id2).and_then(|e| e.view.task.health_path.clone());
                                let h = probe(p, path.as_deref().unwrap_or("/"));
                                me.set_health(&id2, h);
                            }
                        }
                    }
                    Err(_) => {
                        me.finished(&id2, None);
                        break;
                    }
                }
            }
        });
        self.emit_runs();
        Ok(id)
    }

    fn append(&self, id: &str, text: &str) {
        let clean = clean(text);
        {
            let mut runs = self.runs.lock();
            if let Some(e) = runs.iter_mut().find(|e| e.view.id == id) {
                e.output.push_str(&clean);
                if e.output.len() > 2_000_000 {
                    let mut cut = e.output.len() - 1_600_000;
                    while !e.output.is_char_boundary(cut) {
                        cut += 1;
                    }
                    e.output = format!("…\n{}", &e.output[cut..]);
                }
            }
        }
        (self.sink)(BuildEvent::Output { id: id.into(), text: clean });
    }

    fn set_health(&self, id: &str, h: Option<u16>) {
        let changed = {
            let mut runs = self.runs.lock();
            match runs.iter_mut().find(|e| e.view.id == id) {
                Some(e) if e.view.state == RunState::Running => {
                    let new = Some(h.unwrap_or(0));
                    let c = e.view.health != new;
                    e.view.health = new;
                    c
                }
                _ => false,
            }
        };
        if changed {
            self.emit_runs();
        }
    }

    fn finished(&self, id: &str, code: Option<i32>) {
        {
            let mut runs = self.runs.lock();
            if let Some(e) = runs.iter_mut().find(|e| e.view.id == id) {
                e.child = None;
                e.view.finished = Some(now());
                if e.view.state == RunState::Running {
                    e.view.state = match code {
                        Some(0) => RunState::Succeeded,
                        Some(c) => RunState::Failed(format!("exit {c}")),
                        None => RunState::Failed("terminated".into()),
                    };
                    if code != Some(0) {
                        e.view.note = network_hint(&e.output);
                    }
                }
                e.view.health = None;
            }
        }
        self.emit_runs();
    }

    pub fn stop(&self, id: &str) {
        let child = {
            let mut runs = self.runs.lock();
            let Some(e) = runs.iter_mut().find(|e| e.view.id == id) else { return };
            if e.view.state == RunState::Running {
                e.view.state = RunState::Stopped;
            }
            e.child.clone()
        };
        if let Some(c) = child {
            let pid = c.lock().id() as i32;
            // The whole process group: Maven/Gradle/npm start children.
            unsafe_kill_group(pid);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                if let Ok(None) = c.lock().try_wait() {
                    let _ = c.lock().kill();
                }
            });
        }
        self.emit_runs();
    }

    pub fn stop_all(&self) {
        let ids: Vec<String> =
            self.runs.lock().iter().filter(|e| e.view.state == RunState::Running).map(|e| e.view.id.clone()).collect();
        for id in ids {
            self.stop(&id);
        }
    }

    pub fn clear_finished(&self, root: &str) {
        self.runs.lock().retain(|e| e.view.root != root || e.view.state == RunState::Running);
        self.emit_runs();
    }

    fn trim_history(&self) {
        let mut runs = self.runs.lock();
        let finished = runs.iter().filter(|e| e.view.state != RunState::Running).count();
        if finished > 30 {
            let mut drop = finished - 30;
            runs.retain(|e| {
                if drop > 0 && e.view.state != RunState::Running {
                    drop -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }
}

fn unsafe_kill_group(pid: i32) {
    if cfg!(windows) {
        // The process tree (the sandbox helper's job object ends with it as well).
        let mut c = Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null());
        hearth_core::env::no_window(&mut c);
        let _ = c.status();
        return;
    }
    let _ = Command::new("/bin/kill").args(["-TERM", &format!("-{pid}")]).stderr(Stdio::null()).status();
}

/// Build output in the UI: no ANSI sequences, `\r` progress lines collapsed.
pub fn clean(text: &str) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07").unwrap());
    RE.replace_all(text, "").replace("\r\n", "\n").replace('\r', "\n")
}

/// HTTP status of `http://127.0.0.1:port/path`, or None when nothing answers.
pub fn probe(port: u16, path: &str) -> Option<u16> {
    use std::io::Write;
    use std::net::TcpStream;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    write!(s, "GET {path} HTTP/1.0\r\nHost: localhost:{port}\r\nUser-Agent: Hearth-IDE\r\n\r\n").ok()?;
    let mut buf = [0u8; 64];
    let n = s.read(&mut buf).ok()?;
    let head = String::from_utf8_lossy(&buf[..n]);
    head.split_whitespace().nth(1).and_then(|c| c.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::BuildTask;

    fn task(tool: Tool, argv: &[&str]) -> BuildTask {
        BuildTask {
            id: "x".into(),
            tool,
            project: "".into(),
            title: "t".into(),
            kind: Kind::Service,
            argv: argv.iter().map(|s| s.to_string()).collect(),
            script: None,
            port: Some(8080),
            health_path: None,
            accepts_profile: true,
            debuggable: false,
        }
    }

    #[test]
    #[cfg(unix)]
    fn debug_runs_get_a_jdwp_agent() {
        let (t, p) = debug_task(&task(Tool::Maven, &["mvn", "-B", "spring-boot:run"]), 41234).unwrap();
        assert_eq!(p, 41234);
        assert_eq!(t.argv.last().unwrap(), "-Dspring-boot.run.jvmArguments=-agentlib:jdwp=transport=dt_socket,server=y,suspend=n,address=127.0.0.1:41234");
        let (t, _) = debug_task(&task(Tool::Maven, &["mvn", "test"]), 5).unwrap();
        assert!(t.argv.last().unwrap().starts_with("-Dmaven.surefire.debug=") && t.argv.last().unwrap().contains("suspend=y"));
        assert_eq!(debug_task(&task(Tool::Gradle, &["./gradlew", "bootRun"]), 9).map(|(t, p)| (t.argv.last().cloned(), p)), Some((Some("--debug-jvm".into()), 5005)));
        assert!(debug_task(&task(Tool::Maven, &["mvn", "package", "-DskipTests"]), 9).is_none());
        assert!(debug_task(&task(Tool::Node, &["npm", "run", "dev"]), 9).is_none());
        // The agent's option survives shell quoting as one argument.
        let (t, _) = debug_task(&task(Tool::Maven, &["mvn", "spring-boot:run"]), 7).unwrap();
        assert!(render(&t, None, None).contains("'-Dspring-boot.run.jvmArguments=-agentlib:jdwp=transport=dt_socket,server=y,suspend=n,address=127.0.0.1:7'"));
    }

    #[test]
    #[cfg(unix)]
    fn renders_commands() {
        let r = render(&task(Tool::Node, &["npm", "run", "dev"]), Some("x;rm"), None);
        assert!(r.contains("exec 'npm' 'run' 'dev'"));
        assert!(r.contains("export PORT=8080"));
        assert!(!r.contains("rm"));
        let m = render(&task(Tool::Maven, &["mvn", "-B", "test"]), Some("dev"), None);
        assert!(m.contains("-gs \"$HEARTH_MAVEN_SETTINGS\" '-B' 'test' '-Pdev'"));
    }

    #[test]
    fn hints() {
        assert!(network_hint("java.io.FileNotFoundException: /Users/u/.m2/x (Operation not permitted)").unwrap().contains("/Users/u/.m2/x"));
        assert!(network_hint("Could not GET https://repo.example.com/x: 403 Forbidden").unwrap().contains("repo.example.com"));
        assert!(network_hint("BUILD SUCCESS").is_none());
    }

    #[test]
    fn renders_cmd_lines_for_windows() {
        let mut t = task(Tool::Maven, &["./mvnw", "-B", "spring-boot:run"]);
        t.accepts_profile = true;
        let line = render_cmd(&t, Some("dev"), Some(8080));
        assert_eq!(line, r#"set "TERM=dumb" & set "NO_COLOR=1" & set "PORT=8080" & set "SERVER_PORT=8080" & .\mvnw.cmd -B spring-boot:run -Pdev"#);
        let up = render_cmd(&task(Tool::Gradle, &["../../gradlew", "build"]), None, None);
        assert!(up.ends_with(r"..\..\gradlew.bat build"), "{up}");
        assert!(render_cmd(&task(Tool::Node, &["npm", "run", "dev"]), Some("x;rm"), None).ends_with("npm run dev"));
        let spaced = render_cmd(&task(Tool::Node, &["node", "my app.js"]), None, None);
        assert!(spaced.ends_with(r#"node "my app.js""#));
    }
}
