//! Finds build tasks in a project: Maven (incl. Spring Boot), Gradle, npm/pnpm/yarn scripts,
//! Go, Make and custom tasks from `.hearth/tasks.json`. Reads files only, never runs them.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Task,
    Service,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum Tool {
    Maven,
    Gradle,
    Node,
    Go,
    Make,
    Custom,
}

impl Tool {
    fn name(self) -> &'static str {
        match self {
            Tool::Maven => "Maven",
            Tool::Gradle => "Gradle",
            Tool::Node => "Node",
            Tool::Go => "Go",
            Tool::Make => "Make",
            Tool::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "camelCase")]
pub struct BuildTask {
    pub id: String,
    pub tool: Tool,
    /// Folder relative to the root ("" = root).
    pub project: String,
    pub title: String,
    pub kind: Kind,
    pub argv: Vec<String>,
    pub script: Option<String>,
    pub port: Option<u16>,
    pub health_path: Option<String>,
    pub accepts_profile: bool,
    /// Can run with a JVM debugger attached (Spring Boot, Maven/Gradle tests).
    #[serde(default)]
    pub debuggable: bool,
}

impl BuildTask {
    fn new(tool: Tool, project: &str, name: &str, title: &str, kind: Kind, argv: Vec<String>) -> Self {
        BuildTask {
            id: format!("{}:{project}:{name}", tool.name()),
            tool,
            project: project.into(),
            title: title.into(),
            kind,
            argv,
            script: None,
            port: None,
            health_path: None,
            accepts_profile: false,
            debuggable: false,
        }
    }
    pub fn display(&self) -> String {
        self.script.clone().unwrap_or_else(|| self.argv.join(" "))
    }
    /// Executable to probe on PATH before the task can run (None: script or wrapper).
    pub fn required_tool(&self) -> Option<String> {
        if self.script.is_some() {
            return None;
        }
        self.argv.first().filter(|f| !f.contains('/')).cloned()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildProject {
    pub path: String,
    pub name: String,
    pub tools: Vec<Tool>,
    pub tasks: Vec<BuildTask>,
    pub profiles: Vec<String>,
}

const SKIPPED: [&str; 9] = ["node_modules", "target", "build", "dist", "vendor", "out", "coverage", "bin", "obj"];
const MAX_DIRS: usize = 40;
const MAX_FILE: u64 = 512_000;

static NAME: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.:@/+-]*$").unwrap());

pub fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 120 && NAME.is_match(s) && !s.contains("..")
}

fn read(p: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(p).ok()?;
    if meta.file_type().is_symlink() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read_to_string(p).ok()
}

fn caps(re: &str, text: &str) -> Vec<String> {
    Regex::new(re).map(|r| r.captures_iter(text).filter_map(|c| c.get(1).map(|m| m.as_str().to_string())).collect()).unwrap_or_default()
}

fn port(v: &str) -> Option<u16> {
    v.parse::<u16>().ok().filter(|p| *p > 0)
}

pub fn scan(root: &str) -> Vec<BuildProject> {
    let base = Path::new(root);
    let mut projects: Vec<BuildProject> = vec![];
    let mut maven_modules = BTreeSet::new();
    if let Some((p, modules)) = maven(base, "") {
        projects.push(p);
        maven_modules = modules;
    }
    let mut dirs = vec![String::new()];
    if let Ok(rd) = std::fs::read_dir(base) {
        let mut names: Vec<String> = rd
            .filter_map(Result::ok)
            .filter(|e| e.file_type().map(|t| t.is_dir() && !t.is_symlink()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.') && !SKIPPED.contains(&n.as_str()))
            .collect();
        names.sort();
        for n in names {
            dirs.push(n);
            if dirs.len() >= MAX_DIRS {
                break;
            }
        }
    }
    let root_is_maven = projects.iter().any(|p| p.path.is_empty() && p.tools.contains(&Tool::Maven));
    for dir in dirs {
        let url = if dir.is_empty() { base.to_path_buf() } else { base.join(&dir) };
        if !dir.is_empty() && !maven_modules.contains(&dir) && !root_is_maven {
            if let Some((p, _)) = maven(&url, &dir) {
                projects.push(p);
            }
        }
        let mut tools = vec![];
        let mut tasks = vec![];
        for (tool, found) in [
            (Tool::Gradle, gradle(&url, &dir)),
            (Tool::Node, node(&url, &dir)),
            (Tool::Go, go(&url, &dir)),
            (Tool::Make, make(&url, &dir)),
        ] {
            if !found.is_empty() {
                tools.push(tool);
                tasks.extend(found);
            }
        }
        if dir.is_empty() {
            let custom = custom_tasks(base);
            if !custom.is_empty() {
                tools.push(Tool::Custom);
                tasks.extend(custom);
            }
        }
        if tasks.is_empty() {
            continue;
        }
        if let Some(p) = projects.iter_mut().find(|p| p.path == dir) {
            p.tools.extend(tools);
            p.tasks.extend(tasks);
        } else {
            let name = if dir.is_empty() {
                base.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
            } else {
                dir.clone()
            };
            projects.push(BuildProject { path: dir, name, tools, tasks, profiles: vec![] });
        }
    }
    for t in projects.iter_mut().flat_map(|p| p.tasks.iter_mut()) {
        t.debuggable = crate::runner::debug_task(t, 1).is_some();
    }
    projects.sort_by(|a, b| (!a.path.is_empty(), &a.path).cmp(&(!b.path.is_empty(), &b.path)));
    projects
}

pub fn is_spring_boot(build: &str) -> bool {
    build.contains("spring-boot-maven-plugin") || build.contains("spring-boot-starter") || build.contains("org.springframework.boot")
}

pub fn spring_port(dir: &Path) -> Option<u16> {
    let res = dir.join("src/main/resources");
    if let Some(props) = read(&res.join("application.properties")) {
        if let Some(v) = caps(r"(?m)^\s*server\.port\s*[=:]\s*(\d{2,5})\s*$", &props).first() {
            return port(v);
        }
    }
    for f in ["application.yml", "application.yaml"] {
        if let Some(yml) = read(&res.join(f)) {
            if let Some(v) = caps(r"(?m)^server:\s*\n(?:[ \t]+.*\n)*?[ \t]+port:\s*(\d{2,5})\s*$", &yml).first() {
                return port(v);
            }
        }
    }
    None
}

/// Actuator endpoints the Spring view in Services reads.
pub const ACTUATOR_ENDPOINTS: [&str; 5] = ["health", "info", "beans", "mappings", "env"];

/// A Spring property from `application.properties` / `.yml` (flat or nested keys, first hit).
fn spring_property(dir: &Path, key: &str) -> Option<String> {
    let res = dir.join("src/main/resources");
    let flat = format!(r"(?m)^\s*{}\s*[=:]\s*['\x22]?([^'\x22#\n]+?)['\x22]?\s*$", regex::escape(key));
    if let Some(v) = read(&res.join("application.properties")).and_then(|p| caps(&flat, &p).into_iter().next()) {
        return Some(v);
    }
    let parts: Vec<&str> = key.split('.').collect();
    for f in ["application.yml", "application.yaml"] {
        let Some(yml) = read(&res.join(f)) else { continue };
        if let Some(v) = caps(&flat, &yml).into_iter().next() {
            return Some(v);
        }
        // Nested: each segment on its own, deeper-indented line.
        let mut re = String::from("(?m)");
        for (i, seg) in parts.iter().enumerate() {
            if i + 1 < parts.len() {
                re.push_str(&format!(r"^[ \t]*{}:\s*\n(?:[ \t]+.*\n)*?", regex::escape(seg)));
            } else {
                re.push_str(&format!(r"[ \t]+{}:\s*['\x22]?([^'\x22#\n]+?)['\x22]?\s*$", regex::escape(seg)));
            }
        }
        if let Some(v) = caps(&re, &yml).into_iter().next() {
            return Some(v);
        }
    }
    None
}

/// `management.endpoints.web.exposure.include` for a Spring Boot run started from HIDE:
/// the project's own list plus the endpoints the Spring view reads (`*` stays `*`).
pub fn actuator_exposure(dir: &Path) -> String {
    let own = spring_property(dir, "management.endpoints.web.exposure.include").unwrap_or_else(|| "health".into());
    let mut set: BTreeSet<String> = own.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if set.contains("*") {
        return "*".into();
    }
    set.extend(ACTUATOR_ENDPOINTS.iter().map(|s| s.to_string()));
    set.into_iter().collect::<Vec<_>>().join(",")
}

/// Where a Spring Boot app serves Actuator: its management port (if separate) and base path.
pub fn actuator_location(dir: &Path) -> (Option<u16>, String) {
    let port = spring_property(dir, "management.server.port").and_then(|v| v.trim().parse().ok());
    let base = spring_property(dir, "management.endpoints.web.base-path").unwrap_or_else(|| "/actuator".into());
    let base = format!("/{}", base.trim().trim_matches('/'));
    (port, if base == "/" { String::new() } else { base })
}

/// Whether the build (pom.xml / build.gradle[.kts]) pulls in Spring Boot Actuator.
pub fn has_actuator(dir: &Path) -> bool {
    ["pom.xml", "build.gradle.kts", "build.gradle"].iter().any(|f| read(&dir.join(f)).is_some_and(|b| b.contains("spring-boot-starter-actuator")))
}

/// Spring Boot's own run goals (`spring-boot:run`, `bootRun`).
pub fn is_spring_run(task: &BuildTask) -> bool {
    task.kind == Kind::Service && task.argv.iter().any(|a| a == "spring-boot:run" || a == "bootRun")
}

fn maven(dir: &Path, rel: &str) -> Option<(BuildProject, BTreeSet<String>)> {
    let pom = read(&dir.join("pom.xml"))?;
    let stripped = Regex::new(r"(?s)<!--.*?-->").unwrap().replace_all(&pom, "").into_owned();
    let exe = if dir.join("mvnw").exists() { "./mvnw" } else { "mvn" };
    let base = [exe, "-B", "--no-transfer-progress"];
    let task = |name: &str, title: &str, goals: &[&str]| {
        let mut t = BuildTask::new(
            Tool::Maven,
            rel,
            name,
            title,
            Kind::Task,
            base.iter().chain(goals.iter()).map(|s| s.to_string()).collect(),
        );
        t.accepts_profile = true;
        t
    };
    let mut tasks = vec![
        task("clean-install", "Clean install", &["clean", "install"]),
        task("verify", "Verify", &["verify"]),
        task("test", "Test", &["test"]),
        task("package", "Package", &["package"]),
        task("package-skip", "Package without tests", &["package", "-DskipTests"]),
        task("compile", "Compile", &["compile"]),
        task("clean", "Clean", &["clean"]),
        task("deps", "Dependency tree", &["dependency:tree"]),
    ];
    let profiles: BTreeSet<String> =
        caps(r"<profile>\s*<id>\s*([^<\s]+)\s*</id>", &stripped).into_iter().filter(|p| valid_name(p)).collect();
    let modules: BTreeSet<String> = caps(r"<module>\s*([^<]+?)\s*</module>", &stripped)
        .into_iter()
        .filter(|m| valid_name(m) && !m.contains('/'))
        .collect();
    let mut service_dirs: Vec<(String, std::path::PathBuf)> = vec![];
    if is_spring_boot(&pom) && !stripped.contains("<packaging>pom</packaging>") {
        service_dirs.push((String::new(), dir.to_path_buf()));
    }
    for m in &modules {
        let u = dir.join(m);
        if read(&u.join("pom.xml")).is_some_and(|c| is_spring_boot(&c)) {
            service_dirs.push((m.clone(), u));
        }
    }
    for (module, url) in service_dirs {
        let path = [rel, &module].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("/");
        let wrapper = if exe == "./mvnw" { if module.is_empty() { "./mvnw" } else { "../mvnw" } } else { "mvn" };
        let child = read(&url.join("pom.xml")).unwrap_or_default();
        let title = if module.is_empty() { "Start Spring Boot".to_string() } else { format!("Start Spring Boot ({module})") };
        let mut t = BuildTask::new(
            Tool::Maven,
            &path,
            "spring-boot-run",
            &title,
            Kind::Service,
            [wrapper, "-B", "--no-transfer-progress", "spring-boot:run"].map(String::from).to_vec(),
        );
        t.port = Some(spring_port(&url).unwrap_or(8080));
        t.health_path = Some(if child.contains("spring-boot-starter-actuator") { "/actuator/health" } else { "/" }.into());
        t.accepts_profile = true;
        tasks.push(t);
    }
    let without_parent = Regex::new(r"(?s)<parent>.*?</parent>").unwrap().replace_all(&stripped, "").into_owned();
    let name = caps(r"<artifactId>\s*([^<\s]+)\s*</artifactId>", &without_parent).into_iter().next().unwrap_or_else(|| {
        if rel.is_empty() { dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { rel.into() }
    });
    Some((
        BuildProject { path: rel.into(), name, tools: vec![Tool::Maven], tasks, profiles: profiles.into_iter().collect() },
        modules,
    ))
}

fn gradle(dir: &Path, rel: &str) -> Vec<BuildTask> {
    let Some(file) = read(&dir.join("build.gradle.kts")).or_else(|| read(&dir.join("build.gradle"))) else { return vec![] };
    let exe = if dir.join("gradlew").exists() { "./gradlew" } else { "gradle" };
    let task = |name: &str, title: &str, kind: Kind| {
        BuildTask::new(Tool::Gradle, rel, name, title, kind, vec![exe.into(), "--console=plain".into(), name.into()])
    };
    let mut tasks = vec![task("build", "Build", Kind::Task), task("test", "Test", Kind::Task), task("clean", "Clean", Kind::Task)];
    if is_spring_boot(&file) {
        let mut run = task("bootRun", "Start Spring Boot", Kind::Service);
        run.port = Some(spring_port(dir).unwrap_or(8080));
        run.health_path = Some(if file.contains("actuator") { "/actuator/health" } else { "/" }.into());
        tasks.push(run);
    }
    tasks
}

const SERVICE_SCRIPTS: [&str; 7] = ["start", "dev", "serve", "preview", "start:dev", "dev:server", "watch"];

fn node(dir: &Path, rel: &str) -> Vec<BuildTask> {
    let Some(text) = read(&dir.join("package.json")) else { return vec![] };
    let Ok(json) = serde_json::from_str::<Value>(&text) else { return vec![] };
    let manager = if dir.join("pnpm-lock.yaml").exists() {
        "pnpm"
    } else if dir.join("yarn.lock").exists() {
        "yarn"
    } else {
        "npm"
    };
    let install = if manager == "npm" && dir.join("package-lock.json").exists() {
        vec!["npm".to_string(), "ci".into()]
    } else {
        vec![manager.to_string(), "install".into()]
    };
    let mut tasks = vec![BuildTask::new(Tool::Node, rel, "install", "Install dependencies", Kind::Task, install)];
    if let Some(scripts) = json.get("scripts").and_then(Value::as_object) {
        let mut names: Vec<&String> = scripts.keys().collect();
        names.sort();
        for name in names {
            let Some(cmd) = scripts[name].as_str() else { continue };
            if !valid_name(name) {
                continue;
            }
            let service = SERVICE_SCRIPTS.contains(&name.as_str());
            let mut t = BuildTask::new(
                Tool::Node,
                rel,
                name,
                name,
                if service { Kind::Service } else { Kind::Task },
                vec![manager.into(), "run".into(), name.clone()],
            );
            if service {
                t.port = node_port(cmd);
                t.health_path = Some("/".into());
            }
            tasks.push(t);
        }
    }
    tasks
}

pub fn node_port(script: &str) -> Option<u16> {
    if let Some(p) = caps(r"(?:--port[= ]|-p\s+|PORT=)(\d{2,5})\b", script).first() {
        return port(p);
    }
    if script.contains("vite") {
        return Some(5173);
    }
    if script.contains("ng serve") {
        return Some(4200);
    }
    if script.contains("next") || script.contains("react-scripts") || script.contains("nuxt") {
        return Some(3000);
    }
    None
}

fn go_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<_> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "go") && !p.to_string_lossy().ends_with("_test.go"))
        .collect();
    v.sort();
    v.truncate(30);
    v
}

fn is_go_main(dir: &Path) -> bool {
    let re = Regex::new(r"(?m)^package main\b").unwrap();
    go_files(dir).iter().any(|f| read(f).is_some_and(|t| re.is_match(&t)))
}

fn go_port(dir: &Path) -> Option<u16> {
    go_files(dir).iter().find_map(|f| read(f).and_then(|t| caps(r#""[A-Za-z0-9.\-]*:(\d{4,5})""#, &t).first().and_then(|p| port(p))))
}

fn go(dir: &Path, rel: &str) -> Vec<BuildTask> {
    if !dir.join("go.mod").exists() {
        return vec![];
    }
    let t = |name: &str, title: &str, argv: &[&str]| {
        BuildTask::new(Tool::Go, rel, name, title, Kind::Task, argv.iter().map(|s| s.to_string()).collect())
    };
    let mut tasks = vec![
        t("build", "Build", &["go", "build", "./..."]),
        t("test", "Test", &["go", "test", "./..."]),
        t("vet", "Vet", &["go", "vet", "./..."]),
    ];
    let mut mains: Vec<(String, std::path::PathBuf)> = vec![];
    if is_go_main(dir) {
        mains.push((".".into(), dir.to_path_buf()));
    }
    if let Ok(rd) = std::fs::read_dir(dir.join("cmd")) {
        let mut cmds: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        cmds.sort();
        for c in cmds {
            let name = c.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if valid_name(&name) && is_go_main(&c) {
                mains.push((format!("./cmd/{name}"), c));
            }
        }
    }
    for (path, url) in mains.into_iter().take(10) {
        let title = if path == "." { "Start (go run .)".to_string() } else { format!("Start {}", &path[6..]) };
        let mut run = BuildTask::new(Tool::Go, rel, &format!("run:{path}"), &title, Kind::Service, vec!["go".into(), "run".into(), path]);
        run.port = go_port(&url);
        run.health_path = Some("/".into());
        tasks.push(run);
    }
    tasks
}

fn make(dir: &Path, rel: &str) -> Vec<BuildTask> {
    let Some(text) = read(&dir.join("Makefile")).or_else(|| read(&dir.join("makefile"))) else { return vec![] };
    let re = Regex::new(r"(?m)^([A-Za-z0-9][A-Za-z0-9_.-]*)[ \t]*:(.?)").unwrap();
    let mut seen: Vec<String> = vec![];
    for c in re.captures_iter(&text) {
        // `x := 1` is an assignment, not a target.
        if c.get(2).map(|m| m.as_str()) == Some("=") {
            continue;
        }
        let t = c[1].to_string();
        if !seen.contains(&t) && valid_name(&t) {
            seen.push(t);
        }
    }
    seen.into_iter()
        .take(30)
        .map(|target| {
            let service = ["run", "serve", "start", "dev", "up"].contains(&target.as_str());
            let mut t = BuildTask::new(
                Tool::Make,
                rel,
                &target,
                &target,
                if service { Kind::Service } else { Kind::Task },
                vec!["make".into(), target.clone()],
            );
            if service {
                t.health_path = Some("/".into());
            }
            t
        })
        .collect()
}

fn custom_tasks(root: &Path) -> Vec<BuildTask> {
    let Some(text) = read(&root.join(".hearth/tasks.json")) else { return vec![] };
    let Ok(json) = serde_json::from_str::<Value>(&text) else { return vec![] };
    json.get("tasks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(50)
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?;
            let command = item.get("command")?.as_str()?;
            if name.is_empty() || name.chars().count() > 80 || command.is_empty() || command.len() > 4000 || command.contains('\0') {
                return None;
            }
            let cwd = item.get("cwd").and_then(Value::as_str).unwrap_or("");
            if !(cwd.is_empty() || (valid_name(cwd) && !hearth_core::paths::looks_absolute(cwd))) {
                return None;
            }
            let service = item.get("service").and_then(Value::as_bool) == Some(true);
            let mut t = BuildTask::new(Tool::Custom, cwd, name, name, if service { Kind::Service } else { Kind::Task }, vec![]);
            t.script = Some(command.into());
            if service {
                t.port = item.get("port").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0);
                t.health_path = Some(
                    item.get("health")
                        .and_then(Value::as_str)
                        .filter(|h| h.starts_with('/') && !h.contains("..") && h.len() < 200)
                        .unwrap_or("/")
                        .into(),
                );
            }
            Some(t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actuator_exposure_keeps_the_projects_list() {
        let d = tempfile::tempdir().unwrap();
        let res = d.path().join("src/main/resources");
        std::fs::create_dir_all(&res).unwrap();
        assert_eq!(actuator_exposure(d.path()), "beans,env,health,info,mappings");
        std::fs::write(res.join("application.properties"), "management.endpoints.web.exposure.include=prometheus, health\n").unwrap();
        assert_eq!(actuator_exposure(d.path()), "beans,env,health,info,mappings,prometheus");
        std::fs::write(res.join("application.properties"), "").unwrap();
        std::fs::write(res.join("application.yml"), "management:\n  server:\n    port: 9001\n  endpoints:\n    web:\n      base-path: /manage\n      exposure:\n        include: \"*\"\n").unwrap();
        assert_eq!(actuator_exposure(d.path()), "*");
        assert_eq!(actuator_location(d.path()), (Some(9001), "/manage".into()));
    }

    #[test]
    fn detects_node_make_and_custom() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("package.json"), r#"{"scripts":{"dev":"vite","test":"vitest","bad name":"x"}}"#).unwrap();
        std::fs::write(d.path().join("Makefile"), "X := 1\nbuild:\n\techo\nrun: build\n").unwrap();
        std::fs::create_dir(d.path().join(".hearth")).unwrap();
        std::fs::write(d.path().join(".hearth/tasks.json"), r#"{"tasks":[{"name":"Up","command":"docker compose up","service":true,"port":8080}]}"#).unwrap();
        let p = scan(d.path().to_str().unwrap());
        assert_eq!(p.len(), 1);
        let t = &p[0].tasks;
        let dev = t.iter().find(|t| t.title == "dev").unwrap();
        assert_eq!((dev.kind, dev.port), (Kind::Service, Some(5173)));
        assert!(t.iter().any(|t| t.title == "build" && t.tool == Tool::Make));
        assert!(!t.iter().any(|t| t.title == "X"));
        assert!(t.iter().any(|t| t.title == "Up" && t.port == Some(8080)));
        assert!(!t.iter().any(|t| t.title == "bad name"));
    }

    #[test]
    fn maven_spring_boot() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("pom.xml"),
            "<project><artifactId>demo</artifactId><profiles><profile><id>dev</id></profile></profiles>\
             <build><plugins><plugin><artifactId>spring-boot-maven-plugin</artifactId></plugin></plugins></build></project>",
        )
        .unwrap();
        std::fs::create_dir_all(d.path().join("src/main/resources")).unwrap();
        std::fs::write(d.path().join("src/main/resources/application.properties"), "server.port=9090\n").unwrap();
        let p = scan(d.path().to_str().unwrap());
        assert_eq!(p[0].name, "demo");
        assert_eq!(p[0].profiles, vec!["dev"]);
        let run = p[0].tasks.iter().find(|t| t.kind == Kind::Service).unwrap();
        assert_eq!(run.port, Some(9090));
    }
}
