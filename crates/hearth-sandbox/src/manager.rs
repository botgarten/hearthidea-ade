//! Runs agents and commands inside a nono sandbox (Seatbelt on macOS). Writes one nono
//! profile per run and builds the command line; the caller starts the process (in a PTY for
//! agents, with pipes for Build & Deployment and Git).

use crate::policy::{SandboxContext, SandboxPolicy, SandboxPurpose};
use crate::{AgentHome, AgentKind, journal_support, status_hooks};
use hearth_core::settings::SandboxSettings;
use hearth_core::{HearthError, HearthResult, env, paths};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const NONO_VERSION: &str = "v0.80.0";

/// How to start one sandboxed process.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Launch {
    pub executable: String,
    pub arguments: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub directory: String,
    /// False when the sandbox is switched off in the settings.
    pub sandboxed: bool,
    /// Windows: the project's grants stay while this lives. Keep the launch (or a clone)
    /// until the process has ended.
    #[serde(skip)]
    pub lease: Option<std::sync::Arc<crate::windows::Lease>>,
}

impl Launch {
    /// The arguments the agent itself gets (Windows: decoded from the sandbox helper's command
    /// line; elsewhere nono's arguments end with the agent's).
    pub fn agent_arguments(&self) -> Vec<String> {
        if self.sandboxed && cfg!(windows) {
            return crate::windows::inner_arguments(&self.arguments).unwrap_or_default();
        }
        self.arguments.clone()
    }

    /// The same launch for stdin/stdout pipes instead of a terminal (native chat). Windows: the
    /// sandbox helper hands its pipes to the agent.
    pub fn piped(&self) -> Launch {
        let mut l = self.clone();
        if l.sandboxed && cfg!(windows) && !l.arguments.iter().any(|a| a == "--pipes") {
            if let Some(i) = l.arguments.iter().position(|a| a == "--cmd64") {
                l.arguments.insert(i, "--pipes".into());
            }
        }
        l
    }

    fn plain(executable: String, arguments: Vec<String>, environment: BTreeMap<String, String>, directory: String) -> Launch {
        Launch { executable, arguments, environment, directory, sandboxed: false, lease: None }
    }
}

/// The sandbox program of this platform: nono (macOS) or hearth-sandbox.exe (Windows).
fn sandbox_program() -> Option<PathBuf> {
    if cfg!(windows) { crate::windows::helper_path() } else { locate_nono() }
}

fn sandbox_missing() -> &'static str {
    if cfg!(windows) {
        "hearth-sandbox.exe was not found. The installer puts it next to HIDE.exe; for development run scripts/build-sandbox-helper.cjs."
    } else {
        "nono was not found. The app bundle has it in Contents/Helpers; for development run scripts/fetch-nono.sh."
    }
}

/// nono: HEARTH_NONO_BIN, next to the executable (app bundle `Contents/Helpers`), a
/// development checkout's `Vendor` folder (Hearth 1.x or 2.0), then PATH.
pub fn locate_nono() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![];
    if let Ok(p) = std::env::var("HEARTH_NONO_BIN") {
        candidates.push(p.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        if let Some(d) = &dir {
            candidates.push(d.join("../Helpers/nono"));
            candidates.push(d.join("nono"));
            candidates.push(d.join("../Resources/nono"));
        }
        for _ in 0..7 {
            let Some(d) = dir.clone() else { break };
            candidates.push(d.join(format!("Vendor/nono/{NONO_VERSION}/nono")));
            candidates.push(d.join(format!("../Vendor/nono/{NONO_VERSION}/nono")));
            dir = d.parent().map(Path::to_path_buf);
        }
    }
    candidates.extend(env::SEARCH_PATH.iter().map(|d| Path::new(d).join("nono")));
    candidates.into_iter().find(|p| env::is_executable(p)).map(|p| paths::normalize(&p))
}

pub fn is_enabled() -> bool {
    SandboxSettings::load().enabled
}

/// Commands can be started: the sandbox is off, or nono (Windows: the helper) is there.
pub fn can_run() -> bool {
    !is_enabled() || sandbox_program().is_some()
}

/// Checks a folder a sandbox should work in: below home, not a protected area.
pub fn validate_workdir(directory: &str) -> HearthResult<String> {
    let home = paths::home_str();
    let resolved = paths::resolve(directory);
    if !paths::is_inside(&resolved, &home) {
        return Err(HearthError::sandbox(format!("The folder must be inside your home folder: {directory}")));
    }
    if let Some(reason) = hearth_core::settings::protected_reason(&resolved, &home, &paths::support_str()) {
        if resolved != paths::login_dir().to_string_lossy() {
            return Err(HearthError::sandbox(reason));
        }
    }
    Ok(resolved)
}

/// The context for a sandbox in `directory`.
pub fn context(
    run_directory: &Path,
    directory: Option<String>,
    settings: &SandboxSettings,
    hook_scripts: Vec<String>,
    git_hosts: Vec<String>,
    extra_domains: Vec<String>,
    extra_ports: Vec<i64>,
) -> SandboxContext {
    let mut settings = settings.clone();
    // nono refuses grants for paths that don't exist.
    settings.folders.retain(|f| Path::new(&f.path).exists());
    for p in &mut settings.projects {
        p.folders.retain(|f| Path::new(&f.path).exists());
    }
    let worktree = directory.as_deref().and_then(crate::worktrees::of);
    if let Some(w) = &worktree {
        // Git creates the reflog folder only with the first entry.
        let _ = std::fs::create_dir_all(Path::new(&w.git_dir()).join("logs"));
    }
    SandboxContext {
        worktree,
        home: paths::home_str(),
        support: paths::support_str(),
        run_directory: run_directory.to_string_lossy().into_owned(),
        workdir: directory,
        settings,
        hook_scripts,
        git_hosts,
        extra_domains,
        extra_ports,
        extra_read: vec![],
    }
}

/// Script files referenced by hooks in the agent's Claude settings (Hearth's copy), below home
/// and outside protected areas, so status scripts like iTerm2's keep working.
pub fn claude_hook_scripts(settings_file: &Path, home: &str) -> Vec<String> {
    let Ok(data) = std::fs::read(settings_file) else { return vec![] };
    let Ok(root) = serde_json::from_slice::<serde_json::Value>(&data) else { return vec![] };
    let mut commands = vec![];
    if let Some(hooks) = root.get("hooks").and_then(|h| h.as_object()) {
        for groups in hooks.values().filter_map(|g| g.as_array()) {
            for group in groups {
                for hook in group.get("hooks").and_then(|h| h.as_array()).into_iter().flatten() {
                    if let Some(c) = hook.get("command").and_then(|c| c.as_str()) {
                        commands.push(c.to_string());
                    }
                }
            }
        }
    }
    let mut out = std::collections::BTreeSet::new();
    for command in commands {
        for token in command.split([' ', '\'', '"']) {
            let path = if let Some(rest) = token.strip_prefix("~/") { format!("{home}/{rest}") } else { token.into() };
            if path.starts_with(&format!("{home}/")) && !path.contains("/.ssh") && Path::new(&path).is_file() {
                out.insert(path);
            }
        }
    }
    out.into_iter().collect()
}

/// A currently free TCP port on 127.0.0.1.
pub fn free_local_port() -> HearthResult<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

/// Starts `opencode serve` on a port, waits until it listens, runs the client and stops the
/// server when the client exits. Args: opencode, port, log, client args.
pub const OPENCODE_LAUNCHER: &str = r#"set -eu
oc="$1"; port="$2"; log="$3"; shift 3
"$oc" serve --hostname 127.0.0.1 --port "$port" >"$log" 2>&1 &
srv=$!
trap 'kill "$srv" 2>/dev/null || true' EXIT
trap 'exit 130' INT TERM HUP
i=0
until grep -q "server listening" "$log" 2>/dev/null; do
  if ! kill -0 "$srv" 2>/dev/null; then echo "The OpenCode server could not start:" >&2; cat "$log" >&2; exit 1; fi
  i=$((i + 1)); if [ "$i" -gt 300 ]; then echo "The OpenCode server does not start (30 s)" >&2; exit 1; fi
  sleep 0.1
done
exec 3<&0
"$oc" "$@" <&3 3<&- &
cli=$!
stop() {
  trap '' INT TERM HUP
  kill -TERM "$cli" 2>/dev/null || true
  (sleep 1; kill -KILL "$cli" 2>/dev/null) </dev/null >/dev/null 2>&1 &
  wait "$cli" || true
  exit 130
}
trap stop INT TERM HUP
wait "$cli"
"#;

/// The process environment with state of an agent session Hearth itself was started from removed.
fn base_environment() -> BTreeMap<String, String> {
    std::env::vars()
        .filter(|(k, _)| {
            !(k == "CLAUDECODE"
                || k.starts_with("CLAUDE_CODE_")
                || k.starts_with("CLAUDE_AGENT_SDK")
                || k == "CLAUDE_CONFIG_DIR"
                || k == "CODEX_HOME"
                || k.starts_with("XDG_")
                || k == "CODEX_SANDBOX"
                || k.starts_with("OPENCODE_")
                || k.starts_with("NONO_"))
        })
        .collect()
}

pub struct AgentLaunchRequest<'a> {
    pub kind: AgentKind,
    pub run_id: &'a str,
    pub directory: &'a str,
    pub arguments: Vec<String>,
    /// Status hooks and the journal helper (off for logins).
    pub status_hooks: bool,
    pub journal: bool,
    pub dark_background: Option<bool>,
    /// Agent plugins for this session: folders (read-only) and the hosts they need.
    pub plugin_dirs: Vec<String>,
    pub plugin_domains: Vec<String>,
}

/// Writes the profile (and status hooks) for an agent and returns how to start it.
pub fn prepare_agent(req: AgentLaunchRequest) -> HearthResult<Launch> {
    let kind = req.kind;
    let settings = SandboxSettings::load();
    let nono = sandbox_program();
    if settings.enabled && nono.is_none() {
        return Err(HearthError::sandbox(sandbox_missing()));
    }
    let Some(agent) = kind.locate() else {
        let mut msg = format!("{} is not installed ({} is not on the PATH).", kind.display_name(), kind.executable());
        if !kind.install_hint().is_empty() {
            msg.push_str(&format!(" Installation: {}", kind.install_hint()));
        }
        return Err(HearthError::sandbox(msg));
    };
    let resolved = if settings.enabled { validate_workdir(req.directory)? } else { paths::resolve(req.directory) };

    let home = paths::home_str();
    let support = paths::support_str();
    let agent_home = AgentHome::layout(kind, &support, &home);
    agent_home.prepare()?;

    let run_dir = paths::run_dir(req.run_id);
    std::fs::create_dir_all(&run_dir)?;
    let mut args = req.arguments;
    let mut journal_bin: Option<PathBuf> = None;
    if req.status_hooks {
        let mut hook_args = status_hooks::install(kind, &run_dir)?;
        hook_args.extend(args);
        args = hook_args;
        if kind != AgentKind::Shell && req.journal {
            journal_bin = Some(journal_support::install(&run_dir)?);
            let mut j = journal_support::arguments(kind);
            j.extend(args);
            args = j;
        }
    }
    let mut program = agent.to_string_lossy().into_owned();
    let mut open_ports = vec![];
    let mut extra_env = BTreeMap::new();
    // The launcher is a POSIX script; on Windows OpenCode runs its own built-in server.
    if !cfg!(windows) && kind == AgentKind::Opencode && args.first().map(String::as_str) != Some("auth") {
        // A private server on one picked port, protected by a per-run password.
        let port = free_local_port()?;
        open_ports.push(port as i64);
        extra_env.insert(
            "OPENCODE_SERVER_PASSWORD".to_string(),
            format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()),
        );
        let mut a = vec![
            "-c".to_string(),
            OPENCODE_LAUNCHER.into(),
            "hearth-opencode".into(),
            program.clone(),
            port.to_string(),
            run_dir.join("opencode-server.log").to_string_lossy().into_owned(),
            "--server".into(),
            format!("http://127.0.0.1:{port}"),
        ];
        a.extend(args);
        args = a;
        program = "/bin/sh".into();
    }

    let mut e = base_environment();
    let mut front = vec![];
    if let Some(bin) = &journal_bin {
        front.push(bin.to_string_lossy().into_owned());
        e.insert("HEARTH_JOURNAL".into(), journal_support::path(&run_dir).to_string_lossy().into_owned());
    }
    e.insert("PATH".into(), env::path_value(&front));
    e.insert("TERM".into(), "xterm-256color".into());
    e.insert("COLORTERM".into(), "truecolor".into());
    e.insert("TERM_PROGRAM".into(), "hearth".into());
    if let Some(dark) = req.dark_background {
        e.insert("COLORFGBG".into(), if dark { "15;0" } else { "0;15" }.into());
    }
    e.insert("HEARTH_RUN_ID".into(), req.run_id.into());
    e.insert("NONO_NO_UPDATE_CHECK".into(), "1".into());
    e.insert("NONO_NO_SAVE_PROMPT".into(), "1".into());
    e.insert("NONO_NO_PACK_UPDATE_HINTS".into(), "1".into());
    e.entry("LANG".into()).or_insert_with(|| "en_US.UTF-8".into());
    e.extend(agent_home.environment.clone());
    e.extend(extra_env);

    let (true, Some(nono)) = (settings.enabled, nono) else {
        if cfg!(windows) {
            let (program, args) = windows_direct(&program, args);
            return Ok(Launch::plain(program, args, e, resolved));
        }
        return Ok(Launch::plain(program, args, e, resolved));
    };
    if cfg!(windows) {
        return windows_agent(kind, &settings, &agent_home, &run_dir, resolved, program, args, e, req.plugin_dirs, req.plugin_domains);
    }
    let child_env = agent_only_environment(&mut e, &agent_home.environment);
    migrate_credentials(&settings);
    let hooks = if kind == AgentKind::Claude {
        agent_home
            .root
            .as_ref()
            .map(|r| claude_hook_scripts(&Path::new(r).join("settings.json"), &home))
            .unwrap_or_default()
    } else {
        vec![]
    };
    let mut ctx = context(&run_dir, Some(resolved.clone()), &settings, hooks, vec![], req.plugin_domains, open_ports);
    ctx.extra_read = req.plugin_dirs.into_iter().filter(|d| Path::new(d).is_dir()).collect();
    let policy = SandboxPolicy::make(SandboxPurpose::Agent(kind), &ctx);
    let profile = run_dir.join("nono-profile.json");
    std::fs::write(&profile, policy.profile_json())?;

    let mut nono_args = vec![
        "run".to_string(),
        "--silent".into(),
        "--profile".into(),
        profile.to_string_lossy().into_owned(),
        "--allow-cwd".into(),
        "--no-diagnostics".into(),
        "--log-file".into(),
        run_dir.join("nono.log").to_string_lossy().into_owned(),
    ];
    nono_args.extend(policy.credential_flags());
    nono_args.push("--".into());
    if !child_env.is_empty() {
        nono_args.push("/usr/bin/env".into());
        nono_args.extend(child_env);
    }
    nono_args.push(program);
    nono_args.extend(args);
    Ok(Launch {
        executable: nono.to_string_lossy().into_owned(),
        arguments: nono_args,
        environment: e,
        directory: resolved,
        sandboxed: true,
        lease: None,
    })
}

/// Windows without the sandbox: npm shims run as `node script`; another batch file through
/// cmd.exe (`call` keeps cmd from stripping the quotes around the first argument).
fn windows_direct(program: &str, args: Vec<String>) -> (String, Vec<String>) {
    let (program, args) = crate::windows::program_and_arguments(program, args);
    let low = program.to_lowercase();
    if low.ends_with(".cmd") || low.ends_with(".bat") {
        let mut a = vec!["/d".to_string(), "/c".into(), "call".into(), program];
        a.extend(args);
        return (crate::windows::cmd_exe(), a);
    }
    (program, args)
}

/// Secrets the sandbox gets as environment variables. Windows has no credential proxy: the
/// agent sees the real value (the settings say so).
fn windows_credentials(policy: &SandboxPolicy, e: &mut BTreeMap<String, String>) {
    for (account, name) in &policy.env_credentials {
        if let Some(v) = crate::keychain::load(crate::keychain::NONO_SERVICE, account) {
            e.insert(name.clone(), v);
        }
    }
    for route in policy.credential_routes.values() {
        let (Some(account), Some(name)) = (route.get("credential_key"), route.get("env_var")) else { continue };
        if let Some(v) = crate::keychain::load(crate::keychain::NONO_SERVICE, account) {
            e.insert(name.clone(), v);
        }
    }
}

/// An agent in the AppContainer: a private profile below its Hearth folder, the policy's
/// folders as grants, its environment set directly (nono did that from the profile).
#[allow(clippy::too_many_arguments)]
fn windows_agent(
    kind: AgentKind,
    settings: &SandboxSettings,
    agent_home: &AgentHome,
    run_dir: &Path,
    resolved: String,
    program: String,
    args: Vec<String>,
    mut e: BTreeMap<String, String>,
    plugin_dirs: Vec<String>,
    plugin_domains: Vec<String>,
) -> HearthResult<Launch> {
    let home = paths::home_str();
    let root = agent_home.root.clone().unwrap_or_else(|| format!("{}/agents/{}", paths::support_str(), kind.id()));
    let private_home = format!("{root}/home");
    crate::windows::prepare_private_home(&private_home)?;
    let mut ctx = context(run_dir, Some(resolved.clone()), settings, vec![], vec![], plugin_domains, vec![]);
    ctx.extra_read = plugin_dirs.into_iter().filter(|d| Path::new(d).is_dir()).collect();
    let mut policy = SandboxPolicy::make(SandboxPurpose::Agent(kind), &ctx);
    policy.read_write.push(root);
    e.extend(policy.environment.clone());
    e.extend(crate::windows::private_environment(&private_home));
    windows_credentials(&policy, &mut e);
    let run = paths::to_slash(run_dir);
    let grants = crate::windows::Grants::from_policy(
        &policy,
        &resolved,
        &run,
        crate::windows::runtime_folders(&env::SEARCH_PATH, &home),
        crate::windows::app_folders(&resolved),
    );
    let (program, args) = crate::windows::program_and_arguments(&program, args);
    let line = crate::windows::command_line(&program, &args);
    windows_launch(grants, &resolved, &line, false, e)
}

fn windows_launch(grants: crate::windows::Grants, cwd: &str, line: &str, pipes: bool, e: BTreeMap<String, String>) -> HearthResult<Launch> {
    let helper = crate::windows::helper_path().ok_or_else(|| HearthError::sandbox(sandbox_missing()))?;
    let arguments = grants.launch_args(true, cwd, line, pipes);
    let lease = crate::windows::acquire(&grants);
    Ok(Launch {
        executable: paths::to_slash(&helper),
        arguments,
        environment: e,
        directory: cwd.to_string(),
        sandboxed: true,
        lease: Some(lease),
    })
}

/// nono keeps its own state under `$XDG_STATE_HOME/nono` and refuses to grant a folder that
/// contains it. An agent home that sets the XDG folders (OpenCode) is granted to the agent, so
/// those variables must reach only the agent: they are taken out of nono's environment and
/// returned as `KEY=value` arguments for `/usr/bin/env` in front of the agent command.
fn agent_only_environment(e: &mut BTreeMap<String, String>, agent: &BTreeMap<String, String>) -> Vec<String> {
    agent
        .iter()
        .filter(|(k, _)| k.starts_with("XDG_"))
        .map(|(k, v)| {
            e.remove(k);
            format!("{k}={v}")
        })
        .collect()
}

/// A shell command in Hearth's own sandbox (Build & Deployment, Git, hook commands).
/// Each command gets its own run folder below `runs/cmd-<id>`.
pub struct CommandRequest<'a> {
    pub purpose: SandboxPurpose,
    pub root: &'a str,
    /// Working directory below `root` (or `root`).
    pub cwd: Option<&'a str>,
    pub script: String,
    pub open_ports: Vec<i64>,
    pub git_hosts: Vec<String>,
    pub extra_env: BTreeMap<String, String>,
}

/// The JDK for builds in `root`: the one chosen for the workspace, else the login shell's `JAVA_HOME`.
fn build_jdk(settings: &SandboxSettings, root: &str) -> Option<String> {
    settings
        .project(root)
        .and_then(|p| p.jdk.clone())
        .filter(|j| env::is_jdk_home(j))
        .or_else(|| env::LOGIN_JAVA_HOME.clone())
}

/// nono looks the secrets up under the names in the profile.
fn migrate_credentials(settings: &SandboxSettings) {
    for c in settings.credentials.iter().filter(|c| c.enabled && hearth_core::settings::Credential::valid_name(&c.name)) {
        crate::keychain::migrate_credential(&c.name);
    }
}

pub fn prepare_command(req: CommandRequest) -> HearthResult<Launch> {
    let settings = SandboxSettings::load();
    let nono = sandbox_program();
    if settings.enabled && nono.is_none() {
        return Err(HearthError::sandbox(if cfg!(windows) {
            "hearth-sandbox.exe was not found; commands do not run without the sandbox."
        } else {
            "nono was not found; commands do not run without the sandbox."
        }));
    }
    let root = if settings.enabled { validate_workdir(req.root)? } else { paths::resolve(req.root) };
    let mut script = req.script;
    // Windows: the folder is the process's working directory (cmd.exe has no `cd '…'`).
    let mut workdir = root.clone();
    if let Some(cwd) = req.cwd {
        let dir = paths::to_slash(&paths::normalize(Path::new(cwd)));
        if dir != root {
            if !paths::is_inside(&dir, &root) {
                return Err(HearthError::invalid("The folder is outside the workspace"));
            }
            if cfg!(windows) {
                workdir = dir;
            } else {
                script = format!("cd {} && {}", hearth_core::text::shell_quote(&dir), script);
            }
        }
    }
    let id = format!("cmd-{}", uuid::Uuid::new_v4().simple());
    let run_dir = paths::run_dir(&id);
    std::fs::create_dir_all(&run_dir)?;
    let mut e = base_environment();
    e.insert("PATH".into(), env::path_value(&[]));
    e.insert("NONO_NO_UPDATE_CHECK".into(), "1".into());
    e.insert("NONO_NO_SAVE_PROMPT".into(), "1".into());
    e.insert("NONO_NO_PACK_UPDATE_HINTS".into(), "1".into());
    e.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
    let jdk = if req.purpose == SandboxPurpose::Build { build_jdk(&settings, req.root) } else { None };
    if let Some(jdk) = &jdk {
        e.insert("JAVA_HOME".into(), jdk.clone());
        e.insert("PATH".into(), env::path_value(&[format!("{jdk}/bin")]));
    }
    e.extend(req.extra_env);
    let shell_args = vec!["-c".to_string(), script.clone()];
    let (true, Some(nono)) = (settings.enabled, nono) else {
        if cfg!(windows) {
            let args = vec!["/d".to_string(), "/s".into(), "/c".into(), script];
            return Ok(Launch::plain(crate::windows::cmd_exe(), args, e, workdir));
        }
        return Ok(Launch::plain("/bin/sh".into(), shell_args, e, root));
    };
    if req.purpose == SandboxPurpose::Build || req.purpose.is_agent() {
        e.extend(crate::policy::build_tool_environment(&paths::home_str()));
    }
    let mut ctx = context(&run_dir, Some(root.clone()), &settings, vec![], req.git_hosts, vec![], req.open_ports);
    ctx.extra_read.extend(jdk);
    if cfg!(windows) {
        // A private profile per purpose (Git, builds), like an agent's.
        let private_home = format!("{}/agents/{}/home", paths::support_str(), if req.purpose == SandboxPurpose::Build { "build" } else { "git" });
        crate::windows::prepare_private_home(&private_home)?;
        let mut policy = SandboxPolicy::make(req.purpose, &ctx);
        policy.read_write.push(private_home.clone());
        e.extend(policy.environment.clone());
        e.extend(crate::windows::private_environment(&private_home));
        windows_credentials(&policy, &mut e);
        let home = paths::home_str();
        let grants = crate::windows::Grants::from_policy(
            &policy,
            &root,
            &paths::to_slash(&run_dir),
            crate::windows::runtime_folders(&env::SEARCH_PATH, &home),
            crate::windows::app_folders(&root),
        );
        let line = format!("{} /d /s /c \"{}\"", crate::windows::quote_arg(&crate::windows::cmd_exe()), script);
        return windows_launch(grants, &workdir, &line, true, e);
    }
    migrate_credentials(&settings);
    let policy = SandboxPolicy::make(req.purpose, &ctx);
    let profile = run_dir.join("nono-profile.json");
    std::fs::write(&profile, policy.profile_json())?;
    let mut args = vec![
        "run".to_string(),
        "--silent".into(),
        "--profile".into(),
        profile.to_string_lossy().into_owned(),
        "--allow-cwd".into(),
        "--no-diagnostics".into(),
        "--log-file".into(),
        run_dir.join("nono.log").to_string_lossy().into_owned(),
    ];
    args.extend(policy.credential_flags());
    args.push("--".into());
    args.push("/bin/sh".into());
    args.extend(shell_args);
    Ok(Launch {
        executable: nono.to_string_lossy().into_owned(),
        arguments: args,
        environment: e,
        directory: root,
        sandboxed: true,
        lease: None,
    })
}

/// The profile a purpose would get in `directory`, for the settings' preview.
pub fn preview_profile(purpose: SandboxPurpose, directory: Option<String>) -> String {
    let settings = SandboxSettings::load();
    let run = paths::run_dir("preview");
    let ctx = context(&run, directory, &settings, vec![], vec![], vec![], vec![]);
    SandboxPolicy::make(purpose, &ctx).profile_json()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_scripts_below_home_are_granted_but_not_keys() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        for f in ["bin/notify.sh", ".ssh/steal.sh", "tools/status.py"] {
            std::fs::create_dir_all(home.join(f).parent().unwrap()).unwrap();
            std::fs::write(home.join(f), "#!/bin/sh").unwrap();
        }
        let home = home.to_string_lossy().into_owned();
        let settings = t.path().join("settings.json");
        let json = serde_json::json!({ "hooks": {
            "Stop": [{ "hooks": [{ "type": "command", "command": "~/bin/notify.sh --done" }] }],
            "PreToolUse": [{ "matcher": "Bash", "hooks": [
                { "type": "command", "command": format!("python3 '{home}/tools/status.py'") },
                { "type": "command", "command": format!("{home}/.ssh/steal.sh") },
                { "type": "command", "command": format!("{home}/missing.sh") },
                { "type": "command", "command": "/usr/bin/true" }
            ] }]
        }});
        std::fs::write(&settings, json.to_string()).unwrap();
        let scripts = claude_hook_scripts(&settings, &home);
        assert_eq!(scripts, vec![format!("{home}/bin/notify.sh"), format!("{home}/tools/status.py")]);
        assert!(claude_hook_scripts(&t.path().join("none.json"), &home).is_empty());
    }

    #[test]
    fn xdg_folders_of_the_agent_home_skip_nono() {
        let mut e: BTreeMap<String, String> =
            [("PATH", "/usr/bin"), ("XDG_STATE_HOME", "/Users/u/.local/state"), ("CLAUDE_CONFIG_DIR", "/a")].map(|(k, v)| (k.into(), v.into())).into();
        let agent: BTreeMap<String, String> =
            [("XDG_STATE_HOME", "/h/agents/opencode/state"), ("XDG_CONFIG_HOME", "/h/agents/opencode/config"), ("CLAUDE_CONFIG_DIR", "/a")]
                .map(|(k, v)| (k.into(), v.into()))
                .into();
        let child = agent_only_environment(&mut e, &agent);
        assert_eq!(child, vec!["XDG_CONFIG_HOME=/h/agents/opencode/config", "XDG_STATE_HOME=/h/agents/opencode/state"]);
        assert!(!e.contains_key("XDG_STATE_HOME"), "nono falls back to its default state root");
        assert_eq!(e.get("CLAUDE_CONFIG_DIR").map(String::as_str), Some("/a"));
    }

    #[test]
    fn agent_environment_forgets_the_session_hearth_runs_in() {
        // SAFETY: test-only variables, read back in this test.
        unsafe {
            std::env::set_var("CLAUDE_CONFIG_DIR", "/elsewhere");
            std::env::set_var("CLAUDE_CODE_ENTRYPOINT", "cli");
            std::env::set_var("HEARTH_TEST_KEEP", "1");
        }
        let e = base_environment();
        assert!(!e.contains_key("CLAUDE_CONFIG_DIR") && !e.contains_key("CLAUDE_CODE_ENTRYPOINT"));
        assert_eq!(e.get("HEARTH_TEST_KEEP").map(String::as_str), Some("1"));
    }
}
