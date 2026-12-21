//! The language servers HIDE knows: which files they serve, where they are (HIDE's
//! own install folder first, then the login shell's PATH), how to start and how to install them.
//! Servers run on the host, like the editor itself.

use hearth_core::{HearthError, HearthResult, env, paths};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerId {
    Java,
    Typescript,
    Go,
    Rust,
    Yaml,
    /// Spring Tools' Spring Boot language server (with jdtls for Java data).
    Spring,
}

impl ServerId {
    pub const ALL: [ServerId; 6] = [Self::Java, Self::Typescript, Self::Go, Self::Rust, Self::Yaml, Self::Spring];

    pub fn key(self) -> &'static str {
        match self {
            Self::Java => "java",
            Self::Typescript => "typescript",
            Self::Go => "go",
            Self::Rust => "rust",
            Self::Yaml => "yaml",
            Self::Spring => "spring",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Java => "Eclipse JDT Language Server",
            Self::Typescript => "TypeScript Language Server",
            Self::Go => "gopls",
            Self::Rust => "rust-analyzer",
            Self::Yaml => "YAML Language Server",
            Self::Spring => "Spring Boot Language Server (Spring Tools)",
        }
    }

    pub fn languages(self) -> &'static str {
        match self {
            Self::Java => "Java",
            Self::Typescript => "JavaScript, TypeScript",
            Self::Go => "Go",
            Self::Rust => "Rust",
            Self::Yaml => "YAML",
            Self::Spring => "Spring Boot: application.properties/.yml, beans and endpoints from the code",
        }
    }

    /// The server and LSP language id for a file, by extension.
    pub fn for_path(path: &str) -> Option<(ServerId, &'static str)> {
        let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
        let ext = name.rsplit_once('.').map(|(_, e)| e)?;
        // Spring Boot config files: Spring Tools when installed (YAML stays with the YAML server otherwise).
        if is_spring_config(&name) {
            match ext {
                "properties" => return Some((Self::Spring, "spring-boot-properties")),
                "yml" | "yaml" if managed_entry(Self::Spring).is_some() => return Some((Self::Spring, "spring-boot-properties-yaml")),
                _ => {}
            }
        }
        Some(match ext {
            "java" => (Self::Java, "java"),
            "js" | "mjs" | "cjs" => (Self::Typescript, "javascript"),
            "jsx" => (Self::Typescript, "javascriptreact"),
            "ts" | "mts" | "cts" => (Self::Typescript, "typescript"),
            "tsx" => (Self::Typescript, "typescriptreact"),
            "go" => (Self::Go, "go"),
            "rs" => (Self::Rust, "rust"),
            "yml" | "yaml" => (Self::Yaml, "yaml"),
            _ => return None,
        })
    }

    /// Executable names looked up on PATH.
    fn path_names(self) -> &'static [&'static str] {
        match self {
            Self::Java => &["jdtls"],
            Self::Typescript => &["typescript-language-server"],
            Self::Go => &["gopls"],
            Self::Rust => &["rust-analyzer"],
            Self::Yaml => &["yaml-language-server"],
            Self::Spring => &[],
        }
    }

    fn install_hint(self) -> &'static str {
        match self {
            Self::Java => "Needs Java 25 or newer (brew install openjdk). Or: brew install jdtls",
            Self::Typescript => {
                "Needs Node.js (npm). Or: npm install -g typescript-language-server typescript@6"
            }
            Self::Go => "Needs Go. Or: go install golang.org/x/tools/gopls@latest",
            Self::Rust => "Downloads the latest release from GitHub. Or: rustup component add rust-analyzer",
            Self::Yaml => "Needs Node.js (npm). Or: npm install -g yaml-language-server",
            Self::Spring => "Downloads Spring Tools 2.5.0 (VMware, EPL-1.0, about 81 MB) from Open VSX. Needs Java 25 and the Java language server.",
        }
    }
}

/// HIDE's own install folder of a server.
pub fn install_dir(id: ServerId) -> PathBuf {
    paths::support_dir().join("language-servers").join(id.key())
}

const NPM_SHIM: &str = if cfg!(windows) { ".cmd" } else { "" };

/// The executable of an installed server (for jdtls: its launcher jar).
fn managed_entry(id: ServerId) -> Option<PathBuf> {
    let dir = install_dir(id);
    let p = match id {
        ServerId::Java => return launcher_jar(&dir),
        // Windows: npm's .cmd shims (std runs them through cmd.exe) and .exe binaries.
        ServerId::Typescript => dir.join(format!("node_modules/.bin/typescript-language-server{}", NPM_SHIM)),
        ServerId::Yaml => dir.join(format!("node_modules/.bin/yaml-language-server{}", NPM_SHIM)),
        ServerId::Go => dir.join(format!("bin/gopls{}", std::env::consts::EXE_SUFFIX)),
        ServerId::Rust => dir.join(format!("rust-analyzer{}", std::env::consts::EXE_SUFFIX)),
        ServerId::Spring => return spring_server_jar(&dir),
    };
    p.exists().then_some(p)
}

/// `application.properties`, `application-dev.yml`, `bootstrap.yaml` … (lower-case file name).
pub fn is_spring_config(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    matches!(ext, "properties" | "yml" | "yaml")
        && ["application", "bootstrap"].iter().any(|b| stem == *b || stem.strip_prefix(b).is_some_and(|r| r.starts_with('-') && r.len() > 1))
}

/// Spring Tools' server: the one `*language-server*.jar` in `language-server/` (as VS Code looks it up).
fn spring_server_jar(dir: &Path) -> Option<PathBuf> {
    let mut jars = jars_in(&dir.join("language-server")).into_iter().filter(|p| p.to_string_lossy().contains("language-server"));
    let first = jars.next();
    if jars.next().is_some() { None } else { first }
}

fn jars_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jar")).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The jdtls bundles of Spring Tools (its `contributes.javaExtensions`; `jars/` also holds
/// bundles for other servers, such as the XML one).
const SPRING_JDTLS_BUNDLES: [&str; 5] = [
    "io.projectreactor.reactor-core.jar",
    "org.reactivestreams.reactive-streams.jar",
    "jdt-ls-commons.jar",
    "jdt-ls-extension.jar",
    "sts-gradle-tooling.jar",
];

/// The jdtls bundles that come with Spring Tools (classpath, type search …), if installed.
pub fn spring_jdtls_bundles() -> Vec<PathBuf> {
    if managed_entry(ServerId::Spring).is_none() {
        return vec![];
    }
    let dir = install_dir(ServerId::Spring).join("jars");
    SPRING_JDTLS_BUNDLES.iter().map(|n| dir.join(n)).filter(|p| p.is_file()).collect()
}

fn launcher_jar(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir.join("plugins"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("org.eclipse.equinox.launcher_") && n.ends_with(".jar"))
        })
}

/// rustup puts a `rust-analyzer` proxy on PATH that fails while the component is missing.
fn works(id: ServerId, exe: &Path) -> bool {
    if id != ServerId::Rust {
        return true;
    }
    Command::new(exe)
        .arg("--version")
        .env("PATH", env::path_value(&[]))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn on_path(id: ServerId) -> Option<PathBuf> {
    id.path_names()
        .iter()
        .filter_map(|n| env::which(n))
        .find(|p| works(id, p))
}

/// Major version of a `java` executable (`java -version` prints to stderr).
fn java_major(java: &Path) -> Option<u32> {
    let out = Command::new(java)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let v = text.split('"').nth(1)?;
    let mut parts = v.split(['.', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

/// jdtls snapshots are built for this Java version (its OSGi bundles require it).
pub const JDTLS_MIN_JAVA: u32 = 25;

/// The newest Java runtime that can run jdtls: JDKs in the usual folders, JAVA_HOME and PATH.
pub fn java_runtime() -> Option<PathBuf> {
    let home = paths::home_str();
    let mut candidates: Vec<PathBuf> = vec![];
    for dir in [
        format!("{home}/Library/Java/JavaVirtualMachines"),
        "/Library/Java/JavaVirtualMachines".into(),
    ] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            candidates.extend(rd.flatten().map(|e| e.path().join("Contents/Home/bin/java")));
        }
    }
    for dir in ["/opt/homebrew/opt", "/usr/local/opt"] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            candidates.extend(
                rd.flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with("openjdk"))
                    .map(|e| e.path().join("bin/java")),
            );
        }
    }
    if let Ok(rd) = std::fs::read_dir(format!("{home}/.sdkman/candidates/java")) {
        candidates.extend(
            rd.flatten()
                .filter(|e| e.file_name() != "current")
                .map(|e| e.path().join("bin/java")),
        );
    }
    if let Ok(h) = std::env::var("JAVA_HOME") {
        candidates.push(env::java_binary(Path::new(&h)));
    }
    // Windows installers (Temurin, Microsoft, Oracle, ...) and IntelliJ's ~/.jdks.
    candidates.extend(env::installed_jdks().iter().map(|j| env::java_binary(Path::new(&j.home))));
    candidates.extend(env::which("java"));
    candidates
        .into_iter()
        .filter(|j| env::is_executable(j))
        .filter_map(|j| java_major(&j).map(|m| (m, j)))
        .filter(|(m, _)| *m >= JDTLS_MIN_JAVA)
        .max_by_key(|(m, _)| *m)
        .map(|(_, j)| j)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub id: ServerId,
    pub name: &'static str,
    pub languages: &'static str,
    /// Where it was found; `None` when it isn't installed.
    pub path: Option<String>,
    /// Installed by HIDE (can be removed again).
    pub managed: bool,
    /// What is missing to run or install it.
    pub problem: Option<String>,
    pub hint: &'static str,
}

pub fn status(id: ServerId) -> ServerStatus {
    let managed = managed_entry(id);
    let path = managed.clone().or_else(|| on_path(id));
    let problem = match id {
        ServerId::Java | ServerId::Spring if java_runtime().is_none() => {
            Some(format!("Java {JDTLS_MIN_JAVA} or newer was not found."))
        }
        ServerId::Typescript | ServerId::Yaml if path.is_none() && env::which("npm").is_none() => {
            Some("npm (Node.js) was not found.".into())
        }
        ServerId::Go if path.is_none() && env::which("go").is_none() => Some("Go was not found.".into()),
        _ => None,
    };
    ServerStatus {
        id,
        name: id.name(),
        languages: id.languages(),
        path: path.map(|p| {
            if id == ServerId::Java && managed.is_some() {
                install_dir(id)
            } else {
                p
            }
            .to_string_lossy()
            .into_owned()
        }),
        managed: managed.is_some(),
        problem,
        hint: id.install_hint(),
    }
}

/// How to start a server for a project.
#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

fn short_hash(s: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(&Sha256::digest(s.as_bytes())[..8])
}

pub fn launch(id: ServerId, root: &str) -> HearthResult<LaunchSpec> {
    let not_installed = || {
        HearthError::not_found(format!(
            "{} is not installed. Install it in Settings › Languages & Frameworks › Language Servers.",
            id.name()
        ))
    };
    let java_data = || {
        paths::cache_dir()
            .join("jdtls")
            .join(short_hash(root))
            .to_string_lossy()
            .into_owned()
    };
    if let Some(entry) = managed_entry(id) {
        return Ok(match id {
            ServerId::Java => {
                let java = java_runtime().ok_or_else(|| {
                    HearthError::not_found(format!(
                        "The Java language server needs Java {JDTLS_MIN_JAVA} or newer."
                    ))
                })?;
                let dir = install_dir(id);
                let config = if cfg!(windows) {
                    "config_win"
                } else if cfg!(target_arch = "aarch64") && dir.join("config_mac_arm").is_dir() {
                    "config_mac_arm"
                } else {
                    "config_mac"
                };
                LaunchSpec {
                    program: java,
                    args: vec![
                        "-Declipse.application=org.eclipse.jdt.ls.core.id1".into(),
                        "-Dosgi.bundles.defaultStartLevel=4".into(),
                        "-Declipse.product=org.eclipse.jdt.ls.core.product".into(),
                        "-Dosgi.checkConfiguration=true".into(),
                        "-Dlog.level=WARNING".into(),
                        // Eclipse metadata into jdtls' workspace, not the user's project.
                        "-Djava.import.generatesMetadataFilesAtProjectRoot=false".into(),
                        "-Xms256m".into(),
                        "-Xmx2G".into(),
                        "--add-modules=ALL-SYSTEM".into(),
                        "--add-opens".into(),
                        "java.base/java.util=ALL-UNNAMED".into(),
                        "--add-opens".into(),
                        "java.base/java.lang=ALL-UNNAMED".into(),
                        "-jar".into(),
                        entry.to_string_lossy().into_owned(),
                        "-configuration".into(),
                        dir.join(config).to_string_lossy().into_owned(),
                        "-data".into(),
                        java_data(),
                    ],
                }
            }
            ServerId::Spring => {
                let java = java_runtime().ok_or_else(|| {
                    HearthError::not_found(format!("The Spring Boot language server needs Java {JDTLS_MIN_JAVA} or newer."))
                })?;
                // As the VS Code extension launches it (stdio, no web server of its own).
                LaunchSpec {
                    program: java,
                    args: vec![
                        "-Dspring.config.location=classpath:/application.properties".into(),
                        "-Djdk.util.zip.disableZip64ExtraFieldValidation=true".into(),
                        "-Dspring.main.web-application-type=NONE".into(),
                        "-Xmx1024m".into(),
                        "-Dsts.lsp.client=vscode".into(),
                        "-Dlogging.level.root=WARN".into(),
                        "-Xlog:jni+resolve=off".into(),
                        "-jar".into(),
                        entry.to_string_lossy().into_owned(),
                    ],
                }
            }
            ServerId::Typescript | ServerId::Yaml => LaunchSpec {
                program: entry,
                args: vec!["--stdio".into()],
            },
            ServerId::Go | ServerId::Rust => LaunchSpec {
                program: entry,
                args: vec![],
            },
        });
    }
    let exe = on_path(id).ok_or_else(not_installed)?;
    Ok(match id {
        ServerId::Java => LaunchSpec {
            program: exe,
            args: vec!["-data".into(), java_data()],
        },
        ServerId::Typescript | ServerId::Yaml => LaunchSpec {
            program: exe,
            args: vec!["--stdio".into()],
        },
        ServerId::Go | ServerId::Rust | ServerId::Spring => LaunchSpec {
            program: exe,
            args: vec![],
        },
    })
}

// ---------- Installing ----------

const JDTLS_URL: &str = "https://download.eclipse.org/jdtls/snapshots/jdt-language-server-latest.tar.gz";

fn rust_analyzer_url() -> String {
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    };
    if cfg!(windows) {
        return format!("https://github.com/rust-lang/rust-analyzer/releases/latest/download/rust-analyzer-{arch}-pc-windows-msvc.zip");
    }
    format!(
        "https://github.com/rust-lang/rust-analyzer/releases/latest/download/rust-analyzer-{arch}-apple-darwin.gz"
    )
}

/// A tool that ships with the system: `/usr/bin/<name>` on macOS, `System32\<name>.exe` on
/// Windows 10 and later (curl and bsdtar, which also unpacks zip files).
fn system_tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        return Path::new(&root).join("System32").join(format!("{name}.exe"));
    }
    Path::new("/usr/bin").join(name)
}

/// Hex digest of a file: SHA-256 in-process, SHA-1 with `shasum` (Windows: `certutil`).
fn file_digest(path: &Path, sha1: bool) -> HearthResult<String> {
    use sha2::Digest;
    if !sha1 {
        return Ok(hex::encode(sha2::Sha256::digest(std::fs::read(path)?)));
    }
    if cfg!(windows) {
        let out = Command::new(system_tool("certutil")).arg("-hashfile").arg(path).arg("SHA1").output()?;
        let text = String::from_utf8_lossy(&out.stdout);
        return Ok(text.lines().nth(1).unwrap_or("").replace(' ', "").trim().to_lowercase());
    }
    let out = Command::new("/usr/bin/shasum").args(["-a", "1"]).arg(path).output()?;
    Ok(String::from_utf8_lossy(&out.stdout).split_whitespace().next().unwrap_or("").to_string())
}

fn run(cmd: &mut Command, what: &str) -> HearthResult<()> {
    env::no_window(cmd);
    let out = cmd
        .env("PATH", env::path_value(&[]))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| HearthError::Io(format!("{what}: {e}")))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let tail: Vec<&str> = err.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = tail[tail.len().saturating_sub(4)..].join("\n");
    Err(HearthError::Io(format!("{what} failed: {tail}")))
}

fn download(url: &str, to: &Path) -> HearthResult<()> {
    run(
        Command::new(system_tool("curl"))
            .args([
                "-fsSL",
                "--proto",
                "=https",
                "--max-filesize",
                "400000000",
                "--retry",
                "2",
                "-o",
            ])
            .arg(to)
            .arg(url),
        "Download",
    )
}

fn tool(name: &str, missing: &str) -> HearthResult<PathBuf> {
    env::which(name).ok_or_else(|| HearthError::not_found(missing))
}

/// Installs a server into HIDE's own folder (replacing an earlier install). Blocking.
pub fn install(id: ServerId) -> HearthResult<()> {
    let dir = install_dir(id);
    let parent = dir.parent().expect("install dir has a parent");
    std::fs::create_dir_all(parent)?;
    let staging = parent.join(format!(".{}-{}", id.key(), std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    let result = (|| -> HearthResult<()> {
        match id {
            ServerId::Typescript | ServerId::Yaml => {
                let npm = tool("npm", "npm (Node.js) was not found. Install Node.js first.")?;
                let packages: &[&str] = if id == ServerId::Typescript {
                    &["typescript-language-server", "typescript@6"]
                } else {
                    &["yaml-language-server"]
                };
                std::fs::write(staging.join("package.json"), "{\"private\":true}\n")?;
                run(
                    Command::new(npm)
                        .args([
                            "install",
                            "--no-audit",
                            "--no-fund",
                            "--omit=dev",
                            "--ignore-scripts",
                            "--prefix",
                        ])
                        .arg(&staging)
                        .args(packages)
                        .env("npm_config_update_notifier", "false"),
                    "npm install",
                )
            }
            ServerId::Go => {
                let go = tool("go", "Go was not found. Install Go first.")?;
                run(
                    Command::new(go)
                        .args(["install", "golang.org/x/tools/gopls@latest"])
                        .env("GOBIN", staging.join("bin"))
                        .env("GOFLAGS", "-mod=mod"),
                    "go install",
                )
            }
            ServerId::Rust => {
                if cfg!(windows) {
                    let zip = staging.join("rust-analyzer.zip");
                    download(&rust_analyzer_url(), &zip)?;
                    run(Command::new(system_tool("tar")).arg("-xf").arg(&zip).arg("-C").arg(&staging), "Unpacking")?;
                    std::fs::remove_file(&zip)?;
                    return Ok(());
                }
                let gz = staging.join("rust-analyzer.gz");
                download(&rust_analyzer_url(), &gz)?;
                run(Command::new("/usr/bin/gunzip").arg("-f").arg(&gz), "Unpacking")?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(staging.join("rust-analyzer"), std::fs::Permissions::from_mode(0o755))?;
                }
                Ok(())
            }
            ServerId::Spring => {
                let vsix = staging.join("spring-tools.vsix");
                download(SPRING_TOOLS_URL, &vsix)?;
                if file_digest(&vsix, false)? != SPRING_TOOLS_SHA256 {
                    return Err(HearthError::Io("The Spring Tools download doesn't match its checksum.".into()));
                }
                // Only the server and its jdtls bundles (the rest is VS Code UI).
                if cfg!(windows) {
                    run(
                        Command::new(system_tool("tar"))
                            .arg("-xf")
                            .arg(&vsix)
                            .arg("-C")
                            .arg(&staging)
                            .args(["extension/language-server", "extension/jars"]),
                        "Unpacking",
                    )?;
                } else {
                    run(
                        Command::new("/usr/bin/unzip")
                            .args(["-q", "-o"])
                            .arg(&vsix)
                            .args(["extension/language-server/*", "extension/jars/*", "-d"])
                            .arg(&staging),
                        "Unpacking",
                    )?;
                }
                std::fs::remove_file(&vsix)?;
                for d in ["language-server", "jars"] {
                    std::fs::rename(staging.join("extension").join(d), staging.join(d))?;
                }
                let _ = std::fs::remove_dir_all(staging.join("extension"));
                if spring_server_jar(&staging).is_none() || jars_in(&staging.join("jars")).is_empty() {
                    return Err(HearthError::Io("The download doesn't contain the Spring Boot language server.".into()));
                }
                Ok(())
            }
            ServerId::Java => {
                let tgz = staging.join("jdtls.tar.gz");
                download(JDTLS_URL, &tgz)?;
                run(
                    Command::new(system_tool("tar"))
                        .arg("-xzf")
                        .arg(&tgz)
                        .arg("-C")
                        .arg(&staging),
                    "Unpacking",
                )?;
                std::fs::remove_file(&tgz)?;
                if launcher_jar(&staging).is_none() {
                    return Err(HearthError::Io(
                        "The download doesn't contain the jdtls launcher.".into(),
                    ));
                }
                Ok(())
            }
        }
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::rename(&staging, &dir)?;
    Ok(())
}

// ---------- Spring Tools (VMware, EPL-1.0) ----------

/// The VS Code extension from Open VSX, pinned to a release and its SHA-256.
const SPRING_TOOLS_URL: &str = "https://open-vsx.org/api/VMware/vscode-spring-boot/2.5.0/file/VMware.vscode-spring-boot-2.5.0.vsix";
const SPRING_TOOLS_SHA256: &str = "afb237375fe2ed73734c49af2378c3b47c718f7694b6e381c5e523c70f38fa5d";

// ---------- java-debug (debug adapter bundle for jdtls) ----------

/// Microsoft's java-debug plugin (EPL-1.0), loaded by jdtls as an OSGi bundle.
const JAVA_DEBUG_VERSION: &str = "0.53.1";
const JAVA_DEBUG_SHA1: &str = "dfc433d62cbb5bb71cfe87f1ee5363c549dccc92";

/// The java-debug bundle, if installed (works with our jdtls and one from PATH).
pub fn java_debug_jar() -> Option<PathBuf> {
    let p = paths::support_dir()
        .join("language-servers/java-debug")
        .join(format!("com.microsoft.java.debug.plugin-{JAVA_DEBUG_VERSION}.jar"));
    p.is_file().then_some(p)
}

/// Downloads java-debug from Maven Central and checks its pinned SHA-1. Blocking.
pub fn install_java_debug() -> HearthResult<PathBuf> {
    if let Some(p) = java_debug_jar() {
        return Ok(p);
    }
    let dir = paths::support_dir().join("language-servers/java-debug");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let name = format!("com.microsoft.java.debug.plugin-{JAVA_DEBUG_VERSION}.jar");
    let tmp = dir.join(format!(".{name}.part"));
    download(
        &format!("https://repo1.maven.org/maven2/com/microsoft/java/com.microsoft.java.debug.plugin/{JAVA_DEBUG_VERSION}/{name}"),
        &tmp,
    )?;
    if file_digest(&tmp, true)? != JAVA_DEBUG_SHA1 {
        let _ = std::fs::remove_file(&tmp);
        return Err(HearthError::Io("The java-debug download doesn't match its checksum.".into()));
    }
    let jar = dir.join(name);
    std::fs::rename(&tmp, &jar)?;
    Ok(jar)
}

/// Removes HIDE's own install of a server.
pub fn uninstall(id: ServerId) -> HearthResult<()> {
    let dir = install_dir(id);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_map_to_servers() {
        assert_eq!(
            ServerId::for_path("src/Main.java"),
            Some((ServerId::Java, "java"))
        );
        assert_eq!(
            ServerId::for_path("a/b.tsx"),
            Some((ServerId::Typescript, "typescriptreact"))
        );
        assert_eq!(
            ServerId::for_path("x.MJS"),
            Some((ServerId::Typescript, "javascript"))
        );
        assert_eq!(ServerId::for_path("main.go"), Some((ServerId::Go, "go")));
        assert_eq!(ServerId::for_path("lib.rs"), Some((ServerId::Rust, "rust")));
        assert_eq!(
            ServerId::for_path(".github/ci.yml"),
            Some((ServerId::Yaml, "yaml"))
        );
        assert_eq!(ServerId::for_path("README.md"), None);
        assert_eq!(ServerId::for_path("Makefile"), None);
    }

    #[test]
    fn spring_config_files() {
        assert!(is_spring_config("application.properties"));
        assert!(is_spring_config("application-dev.yml"));
        assert!(is_spring_config("bootstrap.yaml"));
        assert!(!is_spring_config("application-.yml"));
        assert!(!is_spring_config("applications.yml"));
        assert!(!is_spring_config("log4j.properties"));
        assert_eq!(
            ServerId::for_path("src/main/resources/application.properties"),
            Some((ServerId::Spring, "spring-boot-properties"))
        );
    }

    #[test]
    fn spring_server_jar_is_found() {
        let d = tempfile::tempdir().unwrap();
        assert!(spring_server_jar(d.path()).is_none());
        std::fs::create_dir_all(d.path().join("language-server")).unwrap();
        std::fs::write(d.path().join("language-server/spring-boot-language-server-2.5.0.jar"), "").unwrap();
        std::fs::write(d.path().join("language-server/README.md"), "").unwrap();
        assert!(spring_server_jar(d.path()).unwrap().ends_with("spring-boot-language-server-2.5.0.jar"));
    }

    #[test]
    fn launcher_jar_is_found() {
        let t = tempfile::tempdir().unwrap();
        assert!(launcher_jar(t.path()).is_none());
        std::fs::create_dir_all(t.path().join("plugins")).unwrap();
        std::fs::write(
            t.path()
                .join("plugins/org.eclipse.equinox.launcher_1.6.900.v2024.jar"),
            "",
        )
        .unwrap();
        std::fs::write(
            t.path().join("plugins/org.eclipse.equinox.launcher.cocoa_1.jar"),
            "",
        )
        .unwrap();
        assert!(
            launcher_jar(t.path())
                .unwrap()
                .ends_with("org.eclipse.equinox.launcher_1.6.900.v2024.jar")
        );
    }
}
