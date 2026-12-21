//! Containers for the Services tool window. Finds the container engines on this Mac (Docker
//! contexts, Lima, Colima, OrbStack, Rancher Desktop) and drives them through the `docker` CLI,
//! or through `nerdctl` inside a Lima VM that runs containerd without Docker (Lima's default).
//!
//! The UI only names an engine by id; every command re-resolves the id against the discovered
//! engines, so it can't point the CLI at anything else.

use hearth_core::{HearthError, HearthResult, env};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use regex::Regex;
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EngineKind {
    /// A Docker API endpoint, driven with `docker --host`.
    Docker,
    /// A Lima VM: `nerdctl` inside it while it runs, `limactl start` while it is stopped.
    Lima,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    /// `docker:<endpoint>` or `lima:<instance>`.
    pub id: String,
    pub name: String,
    pub kind: EngineKind,
    pub running: bool,
    /// Endpoint, or why the engine is unavailable.
    pub detail: String,
    /// A stopped Lima VM HIDE can start.
    pub can_start: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, created, paused, restarting, dead
    pub state: String,
    /// Human status, e.g. "Up 3 minutes" or "Exited (0) 2 hours ago".
    pub status: String,
    pub ports: String,
    /// Published host ports (the first one opens in the browser).
    pub host_ports: Vec<u16>,
    pub created: String,
    pub command: String,
    /// Docker Compose project, if the container belongs to one.
    pub compose: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CreateSpec {
    pub image: String,
    #[serde(default)]
    pub name: String,
    /// `8080:80`, `127.0.0.1:5432:5432`, `53:53/udp`
    #[serde(default)]
    pub ports: Vec<String>,
    /// `KEY=value`
    #[serde(default)]
    pub env: Vec<String>,
    /// `/host/path:/container/path[:ro]` or `volume:/path`
    #[serde(default)]
    pub volumes: Vec<String>,
    /// Command and arguments after the image (already split).
    #[serde(default)]
    pub command: Vec<String>,
    /// Restart with the engine (`--restart unless-stopped`).
    #[serde(default)]
    pub restart: bool,
    /// Start right away (`run -d`) instead of only creating it.
    #[serde(default)]
    pub start: bool,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Start,
    Stop,
    Restart,
    Remove,
}

// ---------- Discovery ----------

type Cached = Option<(Instant, Vec<Engine>)>;
static CACHE: Lazy<Mutex<Cached>> = Lazy::new(|| Mutex::new(None));

/// All engines, running first. Cached for a few seconds (the tool window polls).
pub fn engines(fresh: bool) -> Vec<Engine> {
    let mut c = CACHE.lock();
    if !fresh
        && let Some((at, list)) = c.as_ref()
        && at.elapsed() < Duration::from_secs(10)
    {
        return list.clone();
    }
    let list = discover();
    *c = Some((Instant::now(), list.clone()));
    list
}

fn discover() -> Vec<Engine> {
    let docker = env::which("docker");
    let mut out: Vec<Engine> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add_docker = |out: &mut Vec<Engine>, name: String, endpoint: String, running: bool| {
        if docker.is_some() && seen.insert(endpoint.clone()) {
            out.push(Engine {
                id: format!("docker:{endpoint}"),
                name,
                kind: EngineKind::Docker,
                running,
                detail: if running { endpoint } else { "Not running".into() },
                can_start: false,
            });
        }
    };

    // Lima VMs: their Docker socket when they run Docker, nerdctl otherwise.
    for vm in lima_instances() {
        let sock = vm.dir.join("sock/docker.sock");
        if vm.running && listening(&sock) && docker.is_some() {
            add_docker(
                &mut out,
                format!("Lima: {}", vm.name),
                format!("unix://{}", sock.display()),
                true,
            );
        } else {
            out.push(Engine {
                id: format!("lima:{}", vm.name),
                name: format!("Lima: {}", vm.name),
                kind: EngineKind::Lima,
                running: vm.running,
                detail: if vm.running {
                    "nerdctl".into()
                } else {
                    format!("VM {}", vm.status.to_lowercase())
                },
                can_start: !vm.running,
            });
        }
    }

    // Well-known sockets of other engines, in case they have no Docker context.
    let home = hearth_core::paths::home_str();
    let mut known: Vec<(String, PathBuf)> = vec![
        (
            "OrbStack".into(),
            PathBuf::from(format!("{home}/.orbstack/run/docker.sock")),
        ),
        (
            "Rancher Desktop".into(),
            PathBuf::from(format!("{home}/.rd/docker.sock")),
        ),
    ];
    if let Ok(dir) = std::fs::read_dir(format!("{home}/.colima")) {
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with('_') {
                known.push((format!("Colima: {name}"), e.path().join("docker.sock")));
            }
        }
    }
    for (name, sock) in known {
        if listening(&sock) {
            add_docker(&mut out, name, format!("unix://{}", sock.display()), true);
        }
    }

    // Docker contexts: the running ones, and the current one even when it is down.
    if let Some(docker) = &docker {
        for ctx in docker_contexts(docker) {
            let running = match (ctx.endpoint.strip_prefix("unix://"), ctx.endpoint.strip_prefix("npipe://")) {
                (Some(p), _) => listening(Path::new(p)),
                // Windows: Docker Desktop's named pipe exists while the engine runs.
                (_, Some(p)) => Path::new(&p.replace('/', "\\")).exists(),
                _ => true,
            };
            if running || ctx.current {
                let name = if ctx.description.is_empty() || ctx.description.starts_with("Current DOCKER_HOST")
                {
                    ctx.name
                } else {
                    ctx.description
                };
                add_docker(&mut out, name, ctx.endpoint, running);
            }
        }
    }
    out.sort_by_key(|e| !e.running);
    out
}

#[cfg_attr(not(unix), allow(unused_variables))]
fn listening(sock: &Path) -> bool {
    #[cfg(unix)]
    return sock.exists() && UnixStream::connect(sock).is_ok();
    // Windows: Docker Desktop listens on a named pipe; a unix socket path never answers.
    #[cfg(not(unix))]
    return false;
}

struct LimaVm {
    name: String,
    status: String,
    running: bool,
    dir: PathBuf,
}

fn lima_instances() -> Vec<LimaVm> {
    let Some(limactl) = env::which("limactl") else {
        return Vec::new();
    };
    let Ok(out) = cli(&limactl)
        .args(["list", "--json"])
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let name = v["name"].as_str()?.to_string();
            let status = v["status"].as_str().unwrap_or("Unknown").to_string();
            let dir = v["dir"]
                .as_str()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(format!("{}/.lima/{name}", hearth_core::paths::home_str())));
            Some(LimaVm {
                running: status == "Running",
                name,
                status,
                dir,
            })
        })
        .collect()
}

struct DockerContext {
    name: String,
    description: String,
    endpoint: String,
    current: bool,
}

fn docker_contexts(docker: &Path) -> Vec<DockerContext> {
    let Ok(out) = cli(docker)
        .args(["context", "ls", "--format", "{{json .}}"])
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            Some(DockerContext {
                name: v["Name"].as_str()?.to_string(),
                description: v["Description"].as_str().unwrap_or_default().to_string(),
                endpoint: v["DockerEndpoint"]
                    .as_str()
                    .filter(|e| !e.is_empty())?
                    .to_string(),
                current: v["Current"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

// ---------- Running the CLI ----------

/// A command with the login shell's PATH (credential helpers, `lima` wrappers).
fn cli(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.env("PATH", env::path_value(&[])).stdin(Stdio::null());
    env::no_window(&mut c);
    c
}

/// The container CLI of an engine: `docker --host …` or `limactl shell <vm> nerdctl`.
fn engine_cli(engine_id: &str) -> HearthResult<Command> {
    let engine = engines(false)
        .into_iter()
        .find(|e| e.id == engine_id)
        .or_else(|| engines(true).into_iter().find(|e| e.id == engine_id))
        .ok_or_else(|| HearthError::not_found("This container engine is gone. Refresh the list."))?;
    if !engine.running {
        return Err(HearthError::invalid(format!("{} is not running.", engine.name)));
    }
    match engine.kind {
        EngineKind::Docker => {
            let docker = env::which("docker")
                .ok_or_else(|| HearthError::not_found("The docker CLI is not installed."))?;
            let mut c = cli(&docker);
            c.args(["--host", engine_id.trim_start_matches("docker:")]);
            Ok(c)
        }
        EngineKind::Lima => {
            let limactl =
                env::which("limactl").ok_or_else(|| HearthError::not_found("limactl is not installed."))?;
            let mut c = cli(&limactl);
            c.args(["shell", engine_id.trim_start_matches("lima:"), "nerdctl"]);
            Ok(c)
        }
    }
}

/// Runs and returns stdout, or stderr as a readable error.
fn run(mut c: Command) -> HearthResult<String> {
    let out = c.output().map_err(|e| HearthError::Io(e.to_string()))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let msg = err
        .lines()
        .map(|l| l.trim_start_matches("Error response from daemon: ").trim())
        .rfind(|l| !l.is_empty())
        .unwrap_or("The command failed.");
    Err(HearthError::invalid(msg.to_string()))
}

static NAME: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,127}$").unwrap());
static IMAGE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._/:@-]{0,254}$").unwrap());
static PORT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:(?:\d{1,3}\.){3}\d{1,3}:)?(?:\d{1,5}(?:-\d{1,5})?:)?\d{1,5}(?:-\d{1,5})?(?:/(?:tcp|udp|sctp))?$").unwrap()
});
static ENV: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_.]*(=.*)?$").unwrap());
static HOST_PORT: Lazy<Regex> = Lazy::new(|| Regex::new(r":(\d{1,5})->").unwrap());

fn check_name(id: &str) -> HearthResult<&str> {
    if NAME.is_match(id) {
        Ok(id)
    } else {
        Err(HearthError::invalid("Invalid container name."))
    }
}

// ---------- Operations ----------

pub fn containers(engine_id: &str) -> HearthResult<Vec<Container>> {
    let mut c = engine_cli(engine_id)?;
    c.args(["ps", "-a", "--no-trunc", "--format", "{{json .}}"]);
    Ok(run(c)?
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .map(|v| container(&v))
        .collect())
}

fn container(v: &serde_json::Value) -> Container {
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let status = s("Status");
    let state = match s("State") {
        x if !x.is_empty() => x.to_lowercase(),
        _ => {
            // nerdctl has no State: derive it from the status text.
            let st = status.to_lowercase();
            if st.starts_with("up") {
                "running"
            } else if st.starts_with("created") {
                "created"
            } else if st.starts_with("paused") {
                "paused"
            } else if st.starts_with("restarting") {
                "restarting"
            } else {
                "exited"
            }
            .into()
        }
    };
    let ports = s("Ports");
    let mut host_ports: Vec<u16> = HOST_PORT
        .captures_iter(&ports)
        .filter_map(|c| c[1].parse().ok())
        .collect();
    host_ports.dedup();
    let labels = s("Labels");
    let compose = labels
        .split(',')
        .find_map(|kv| kv.strip_prefix("com.docker.compose.project="))
        .map(str::to_string);
    let id = s("ID");
    Container {
        name: s("Names").split(',').next().unwrap_or(&id).to_string(),
        id: id.chars().take(12).collect(),
        image: s("Image"),
        state,
        status,
        ports,
        host_ports,
        created: s("CreatedAt"),
        command: s("Command").trim_matches('"').to_string(),
        compose,
    }
}

pub fn action(engine_id: &str, id: &str, action: Action) -> HearthResult<()> {
    let id = check_name(id)?;
    let mut c = engine_cli(engine_id)?;
    match action {
        Action::Start => c.args(["start", id]),
        Action::Stop => c.args(["stop", id]),
        Action::Restart => c.args(["restart", id]),
        Action::Remove => c.args(["rm", "-f", id]),
    };
    run(c).map(|_| ())
}

/// The last lines of a container's log, stdout and stderr interleaved.
pub fn logs(engine_id: &str, id: &str, tail: u32) -> HearthResult<String> {
    let id = check_name(id)?;
    let mut c = engine_cli(engine_id)?;
    if cfg!(windows) {
        // No sh: both streams one after the other.
        c.args(["logs", "--tail", &tail.min(10_000).to_string(), id]);
        let out = c.output()?;
        return Ok(format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)));
    }
    // `2>&1` through sh keeps both streams in order; the arguments stay positional.
    let mut sh = Command::new("/bin/sh");
    sh.arg("-c")
        .arg("exec \"$@\" 2>&1")
        .arg("sh")
        .arg(c.get_program())
        .args(c.get_args());
    for (k, v) in c.get_envs() {
        if let Some(v) = v {
            sh.env(k, v);
        }
    }
    sh.args(["logs", "--tail", &tail.min(10_000).to_string(), id])
        .stdin(Stdio::null());
    let out = sh.output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Image names for the New Container dialog (`repo:tag`).
pub fn images(engine_id: &str) -> HearthResult<Vec<String>> {
    let mut c = engine_cli(engine_id)?;
    c.args(["images", "--format", "{{.Repository}}:{{.Tag}}"]);
    let mut list: Vec<String> = run(c)?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains("<none>"))
        .map(str::to_string)
        .collect();
    list.sort();
    list.dedup();
    Ok(list)
}

/// The arguments for `docker run -d` / `docker create`. Every option uses `--flag=value`,
/// so no value can turn into another flag.
pub fn create_args(spec: &CreateSpec) -> HearthResult<Vec<String>> {
    let image = spec.image.trim();
    if !IMAGE.is_match(image) {
        return Err(HearthError::invalid(
            "Enter an image like postgres:17 or ghcr.io/owner/app:latest.",
        ));
    }
    let mut a: Vec<String> = if spec.start {
        vec!["run".into(), "-d".into()]
    } else {
        vec!["create".into()]
    };
    let name = spec.name.trim();
    if !name.is_empty() {
        check_name(name)?;
        a.push(format!("--name={name}"));
    }
    for p in spec.ports.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        if !PORT.is_match(p) {
            return Err(HearthError::invalid(format!(
                "Invalid port mapping: {p} (use host:container, e.g. 8080:80)."
            )));
        }
        a.push(format!("--publish={p}"));
    }
    for e in spec.env.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
        if !ENV.is_match(e) {
            return Err(HearthError::invalid(format!(
                "Invalid environment variable: {e} (use KEY=value)."
            )));
        }
        a.push(format!("--env={e}"));
    }
    for v in spec.volumes.iter().map(|v| v.trim()).filter(|v| !v.is_empty()) {
        if !v.contains(':') || v.contains('\0') {
            return Err(HearthError::invalid(format!(
                "Invalid volume: {v} (use /host/path:/container/path)."
            )));
        }
        let v = match v.strip_prefix("~/") {
            Some(rest) => format!("{}/{rest}", hearth_core::paths::home_str()),
            None => v.to_string(),
        };
        a.push(format!("--volume={v}"));
    }
    if spec.restart {
        a.push("--restart=unless-stopped".into());
    }
    a.push(image.into());
    a.extend(spec.command.iter().cloned());
    Ok(a)
}

/// Creates (and maybe starts) a container; pulls the image first if needed. Returns its id.
pub fn create(engine_id: &str, spec: &CreateSpec) -> HearthResult<String> {
    let args = create_args(spec)?;
    let mut c = engine_cli(engine_id)?;
    c.args(args);
    Ok(run(c)?
        .lines()
        .next_back()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(12)
        .collect())
}

/// Starts a stopped Lima VM (takes up to a few minutes on first boot).
pub fn start_engine(engine_id: &str) -> HearthResult<()> {
    let name = engine_id
        .strip_prefix("lima:")
        .ok_or_else(|| HearthError::invalid("Only Lima VMs can be started from here."))?;
    check_name(name)?;
    let limactl = env::which("limactl").ok_or_else(|| HearthError::not_found("limactl is not installed."))?;
    let mut c = cli(&limactl);
    c.args(["start", "--tty=false", name]);
    run(c)?;
    *CACHE.lock() = None;
    Ok(())
}

/// Whether limactl is installed (offer to create a Docker VM when no engine exists).
pub fn lima_installed() -> bool {
    env::which("limactl").is_some()
}

/// Creates and starts a Lima VM from the `docker` template (downloads an image on first run).
pub fn create_lima_docker(name: &str) -> HearthResult<()> {
    check_name(name)?;
    let limactl = env::which("limactl").ok_or_else(|| HearthError::not_found("limactl is not installed."))?;
    let mut c = cli(&limactl);
    c.args([
        "start",
        "--tty=false",
        &format!("--name={name}"),
        "template:docker",
    ]);
    run(c)?;
    *CACHE.lock() = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_args_use_inline_values() {
        let spec = CreateSpec {
            image: "postgres:17".into(),
            name: "db".into(),
            ports: vec!["5432:5432".into(), "127.0.0.1:8080:80/tcp".into()],
            env: vec!["POSTGRES_PASSWORD=secret".into()],
            volumes: vec!["pgdata:/var/lib/postgresql/data".into()],
            command: vec!["postgres".into(), "-c".into(), "fsync=off".into()],
            restart: true,
            start: true,
        };
        assert_eq!(
            create_args(&spec).unwrap(),
            [
                "run",
                "-d",
                "--name=db",
                "--publish=5432:5432",
                "--publish=127.0.0.1:8080:80/tcp",
                "--env=POSTGRES_PASSWORD=secret",
                "--volume=pgdata:/var/lib/postgresql/data",
                "--restart=unless-stopped",
                "postgres:17",
                "postgres",
                "-c",
                "fsync=off",
            ]
        );
    }

    #[test]
    fn rejects_flags_as_image_or_name() {
        assert!(
            create_args(&CreateSpec {
                image: "--privileged".into(),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            create_args(&CreateSpec {
                image: "nginx".into(),
                name: "-x".into(),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            create_args(&CreateSpec {
                image: "nginx".into(),
                ports: vec!["abc".into()],
                ..Default::default()
            })
            .is_err()
        );
        assert!(check_name("--rm").is_err());
    }

    #[test]
    fn parses_docker_and_nerdctl_rows() {
        let d: serde_json::Value = serde_json::from_str(r#"{"ID":"0123456789abcdef","Names":"web","Image":"nginx","State":"running","Status":"Up 2 minutes","Ports":"0.0.0.0:8080->80/tcp, :::8080->80/tcp","Labels":"a=b,com.docker.compose.project=shop","CreatedAt":"x","Command":"\"nginx\""}"#).unwrap();
        let c = container(&d);
        assert_eq!(
            (
                c.id.as_str(),
                c.state.as_str(),
                c.host_ports.clone(),
                c.compose.as_deref()
            ),
            ("0123456789ab", "running", vec![8080], Some("shop"))
        );
        let n: serde_json::Value = serde_json::from_str(
            r#"{"ID":"abc","Names":"db","Image":"postgres","Status":"Exited (0) 2 hours ago","Ports":""}"#,
        )
        .unwrap();
        assert_eq!(container(&n).state, "exited");
    }
}
