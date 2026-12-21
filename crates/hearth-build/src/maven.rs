//! Maven tool window: the project tree of a reactor (modules, lifecycle, plugins with their
//! goals, dependencies, profiles) read from the POMs, and goal lines checked before they run.
//! Reads files only; the model is what the POMs declare, not Maven's effective model.

use crate::detector::{BuildTask, Kind, Tool};
use once_cell::sync::Lazy;
use quick_xml::events::Event;
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// The default lifecycle phases IDEA lists (clean and site included).
pub const LIFECYCLE: [&str; 9] = ["clean", "validate", "compile", "test", "package", "verify", "install", "site", "deploy"];

const MAX_PROJECTS: usize = 200;
const MAX_DEPTH: usize = 6;
const MAX_POM: u64 = 1_000_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MavenPlugin {
    pub group_id: String,
    pub artifact_id: String,
    pub version: Option<String>,
    /// Goal prefix: `maven-surefire-plugin` → `surefire`, `spring-boot-maven-plugin` → `spring-boot`.
    pub prefix: String,
    pub goals: Vec<String>,
    /// Bound by the packaging, not declared in the POM.
    pub implicit: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MavenDependency {
    pub group_id: String,
    pub artifact_id: String,
    /// None: managed by a parent or BOM.
    pub version: Option<String>,
    pub scope: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MavenProject {
    /// Folder relative to the workspace root ("" = root).
    pub path: String,
    /// `<name>` or the artifactId.
    pub name: String,
    pub group_id: String,
    pub artifact_id: String,
    pub version: String,
    pub packaging: String,
    pub plugins: Vec<MavenPlugin>,
    pub dependencies: Vec<MavenDependency>,
    pub profiles: Vec<String>,
    pub modules: Vec<MavenProject>,
}

// ---------- A minimal element tree on top of quick-xml ----------

#[derive(Debug, Default)]
struct El {
    name: String,
    text: String,
    children: Vec<El>,
}

impl El {
    fn child(&self, name: &str) -> Option<&El> {
        self.children.iter().find(|c| c.name == name)
    }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
    fn path(&self, names: &[&str]) -> Option<&El> {
        names.iter().try_fold(self, |e, n| e.child(n))
    }
    fn text_of(&self, name: &str) -> Option<String> {
        self.child(name).map(|c| c.text.trim().to_string()).filter(|t| !t.is_empty())
    }
}

fn parse(xml: &str) -> Option<El> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut stack: Vec<El> = vec![El::default()];
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => stack.push(El { name: e.local_name().as_ref().to_string(), ..Default::default() }),
            Event::Empty(e) => {
                let el = El { name: e.local_name().as_ref().to_string(), ..Default::default() };
                stack.last_mut()?.children.push(el);
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t.xml10_content());
                }
            }
            // Entity and character references (`&amp;`, `&#64;`) arrive on their own.
            Event::GeneralRef(r) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&crate::xml_ref(&r));
                }
            }
            Event::CData(t) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t);
                }
            }
            Event::End(_) => {
                let el = stack.pop()?;
                stack.last_mut()?.children.push(el);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    stack.pop()?.children.into_iter().find(|e| e.name == "project")
}

// ---------- Plugins ----------

/// Goal prefix of a plugin artifact, as Maven derives it.
pub fn prefix(artifact_id: &str) -> String {
    if let Some(p) = artifact_id.strip_prefix("maven-").and_then(|p| p.strip_suffix("-plugin")) {
        return p.into();
    }
    if let Some(p) = artifact_id.strip_suffix("-maven-plugin") {
        return p.into();
    }
    artifact_id.strip_suffix("-plugin").unwrap_or(artifact_id).into()
}

/// Goals of well-known plugins (IDEA reads them from the plugin descriptor in ~/.m2).
fn known_goals(prefix: &str) -> &'static [&'static str] {
    match prefix {
        "clean" => &["clean"],
        "resources" => &["resources", "testResources", "copy-resources"],
        "compiler" => &["compile", "testCompile"],
        "surefire" => &["test"],
        "failsafe" => &["integration-test", "verify"],
        "jar" => &["jar", "test-jar"],
        "war" => &["war", "exploded", "inplace"],
        "ear" => &["ear", "generate-application-xml"],
        "install" => &["install", "install-file"],
        "deploy" => &["deploy", "deploy-file"],
        "site" => &["site", "deploy", "run", "stage", "stage-deploy", "attach-descriptor", "jar", "effective-site"],
        "dependency" => &["analyze", "copy-dependencies", "list", "resolve", "sources", "tree", "purge-local-repository"],
        "help" => &["active-profiles", "describe", "effective-pom", "effective-settings"],
        "source" => &["jar", "jar-no-fork", "test-jar"],
        "javadoc" => &["javadoc", "jar", "test-javadoc"],
        "spring-boot" => &["build-image", "build-info", "help", "process-aot", "repackage", "run", "start", "stop", "test-run"],
        "quarkus" => &["build", "dev", "generate-code", "test"],
        "jacoco" => &["check", "prepare-agent", "report"],
        "versions" => &["display-dependency-updates", "display-plugin-updates", "display-property-updates", "set", "use-latest-releases"],
        "enforcer" => &["display-info", "enforce"],
        "exec" => &["exec", "java"],
        "shade" => &["shade"],
        "assembly" => &["single"],
        "antrun" => &["run"],
        "checkstyle" => &["check", "checkstyle"],
        "spotless" => &["apply", "check"],
        "release" => &["clean", "perform", "prepare", "rollback"],
        "flyway" => &["clean", "info", "migrate", "validate"],
        "liquibase" => &["dropAll", "rollback", "status", "update"],
        "jib" => &["build", "buildTar", "dockerBuild"],
        "frontend" => &["install-node-and-npm", "npm", "npx", "yarn"],
        "kotlin" => &["compile", "test-compile"],
        "openapi-generator" => &["generate"],
        "flatten" => &["clean", "flatten"],
        "build-helper" => &["add-source", "add-test-source", "regex-property"],
        "git-commit-id" => &["revision"],
        "spotbugs" => &["check", "gui", "spotbugs"],
        "pmd" => &["check", "cpd", "cpd-check", "pmd"],
        _ => &[],
    }
}

fn implicit(packaging: &str) -> &'static [&'static str] {
    match packaging {
        "pom" => &["clean", "install", "deploy", "site"],
        "war" => &["clean", "resources", "compiler", "surefire", "war", "install", "deploy", "site"],
        "ear" => &["clean", "ear", "resources", "install", "deploy", "site"],
        _ => &["clean", "resources", "compiler", "surefire", "jar", "install", "deploy", "site"],
    }
}

// ---------- Properties ----------

static PLACEHOLDER: Lazy<Regex> = Lazy::new(|| Regex::new(r"\$\{([^}]+)\}").unwrap());

fn interpolate(v: &str, props: &HashMap<String, String>) -> String {
    let mut s = v.to_string();
    for _ in 0..5 {
        let next = PLACEHOLDER.replace_all(&s, |c: &regex::Captures| props.get(&c[1]).cloned().unwrap_or_else(|| c[0].to_string())).into_owned();
        if next == s {
            break;
        }
        s = next;
    }
    s
}

// ---------- The model ----------

fn read_pom(dir: &Path) -> Option<El> {
    let p = dir.join("pom.xml");
    let meta = std::fs::symlink_metadata(&p).ok()?;
    if meta.file_type().is_symlink() || meta.len() > MAX_POM {
        return None;
    }
    parse(&std::fs::read_to_string(p).ok()?)
}

fn load(root: &Path, rel: &str, inherited: &HashMap<String, String>, depth: usize, budget: &mut usize) -> Option<MavenProject> {
    if *budget == 0 {
        return None;
    }
    let dir = if rel.is_empty() { root.to_path_buf() } else { root.join(rel) };
    let pom = read_pom(&dir)?;
    *budget -= 1;
    let parent = pom.child("parent");
    let group_id = pom.text_of("groupId").or_else(|| parent.and_then(|p| p.text_of("groupId"))).unwrap_or_default();
    let artifact_id = pom.text_of("artifactId").unwrap_or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    let raw_version = pom.text_of("version").or_else(|| parent.and_then(|p| p.text_of("version"))).unwrap_or_default();
    let packaging = pom.text_of("packaging").unwrap_or_else(|| "jar".into());

    let mut props = inherited.clone();
    if let Some(p) = pom.child("properties") {
        for c in &p.children {
            props.insert(c.name.clone(), c.text.trim().to_string());
        }
    }
    if let Some(v) = parent.and_then(|p| p.text_of("version")) {
        props.insert("project.parent.version".into(), v);
    }
    let version = interpolate(&raw_version, &props);
    for (k, v) in [("project.version", &version), ("project.groupId", &group_id), ("project.artifactId", &artifact_id)] {
        props.insert(k.into(), v.clone());
    }
    let name = pom.text_of("name").map(|n| interpolate(&n, &props)).filter(|n| !n.contains("${")).unwrap_or_else(|| artifact_id.clone());

    // Plugins: declared ones (versions from pluginManagement too), then the packaging's defaults.
    let managed: HashMap<String, String> = pom
        .path(&["build", "pluginManagement", "plugins"])
        .into_iter()
        .flat_map(|p| p.all("plugin"))
        .filter_map(|p| Some((p.text_of("artifactId")?, interpolate(&p.text_of("version")?, &props))))
        .collect();
    let mut plugins: Vec<MavenPlugin> = vec![];
    for p in pom.path(&["build", "plugins"]).into_iter().flat_map(|p| p.all("plugin")) {
        let Some(aid) = p.text_of("artifactId") else { continue };
        let pre = prefix(&aid);
        let mut goals: Vec<String> = known_goals(&pre).iter().map(|g| g.to_string()).collect();
        for g in p.path(&["executions"]).into_iter().flat_map(|e| e.all("execution")).flat_map(|e| e.child("goals")).flat_map(|g| g.all("goal")) {
            let g = g.text.trim().to_string();
            if !g.is_empty() && !goals.contains(&g) {
                goals.push(g);
            }
        }
        goals.sort();
        plugins.push(MavenPlugin {
            group_id: p.text_of("groupId").unwrap_or_else(|| "org.apache.maven.plugins".into()),
            version: p.text_of("version").map(|v| interpolate(&v, &props)).or_else(|| managed.get(&aid).cloned()),
            artifact_id: aid,
            prefix: pre,
            goals,
            implicit: false,
        });
    }
    for pre in implicit(&packaging) {
        if plugins.iter().any(|p| p.prefix == *pre) {
            continue;
        }
        let aid = format!("maven-{pre}-plugin");
        let mut goals: Vec<String> = known_goals(pre).iter().map(|g| g.to_string()).collect();
        goals.sort();
        plugins.push(MavenPlugin {
            group_id: "org.apache.maven.plugins".into(),
            version: managed.get(&aid).cloned(),
            artifact_id: aid,
            prefix: (*pre).into(),
            goals,
            implicit: true,
        });
    }
    plugins.sort_by(|a, b| a.prefix.cmp(&b.prefix));

    let dependencies = pom
        .child("dependencies")
        .into_iter()
        .flat_map(|d| d.all("dependency"))
        .filter_map(|d| {
            Some(MavenDependency {
                group_id: interpolate(&d.text_of("groupId")?, &props),
                artifact_id: interpolate(&d.text_of("artifactId")?, &props),
                version: d.text_of("version").map(|v| interpolate(&v, &props)),
                scope: d.text_of("scope").unwrap_or_else(|| "compile".into()),
                optional: d.text_of("optional").is_some_and(|o| o == "true"),
            })
        })
        .collect();

    let profiles = pom.child("profiles").into_iter().flat_map(|p| p.all("profile")).filter_map(|p| p.text_of("id")).collect();

    let mut modules = vec![];
    if depth < MAX_DEPTH {
        let declared: Vec<String> = pom.child("modules").into_iter().flat_map(|m| m.all("module")).map(|m| m.text.trim().trim_end_matches('/').to_string()).collect();
        for m in declared {
            let m = m.strip_suffix("/pom.xml").unwrap_or(&m).to_string();
            if m.is_empty() || hearth_core::paths::looks_absolute(&m) || m.split('/').any(|s| s == ".." || s == "." || s.is_empty()) {
                continue; // stays below this project
            }
            let child = if rel.is_empty() { m } else { format!("{rel}/{m}") };
            if let Some(p) = load(root, &child, &props, depth + 1, budget) {
                modules.push(p);
            }
        }
    }
    Some(MavenProject { path: rel.into(), name, group_id, artifact_id, version, packaging, plugins, dependencies, profiles, modules })
}

/// Maven projects of the workspace: the root reactor, or POMs one folder down.
pub fn projects(root: &str) -> Vec<MavenProject> {
    let base = Path::new(root);
    let mut budget = MAX_PROJECTS;
    if let Some(p) = load(base, "", &HashMap::new(), 0, &mut budget) {
        return vec![p];
    }
    let mut names: Vec<String> = std::fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && !["node_modules", "target", "build", "dist", "vendor", "out"].contains(&n.as_str()))
        .collect();
    names.sort();
    names.into_iter().filter_map(|n| load(base, &n, &HashMap::new(), 0, &mut budget)).collect()
}

fn flatten<'a>(ps: &'a [MavenProject], out: &mut Vec<&'a MavenProject>) {
    for p in ps {
        out.push(p);
        flatten(&p.modules, out);
    }
}

// ---------- Running goals ----------

static GOAL: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.-]*(:[A-Za-z0-9][A-Za-z0-9_.-]*){0,3}(@[A-Za-z0-9_.-]+)?$").unwrap());
static PROPERTY: Lazy<Regex> = Lazy::new(|| Regex::new(r"^-D[A-Za-z0-9_.-]+(=[A-Za-z0-9_.,:/@+=-]*)?$").unwrap());
static LIST: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9_.:,!?-]+$").unwrap());
const FLAGS: [&str; 14] = ["-o", "-U", "-q", "-X", "-e", "-N", "-am", "-amd", "-fae", "-ff", "-fn", "--offline", "--update-snapshots", "--also-make"];

/// Splits a goal line (`clean install -DskipTests -pl api`) into checked arguments.
/// Options that read other files or change Maven's setup (`-f`, `-s`, `-gs`, `-Dmaven.repo.local`…) are refused.
pub fn arguments(line: &str) -> Result<Vec<String>, String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("Enter a goal or phase.".into());
    }
    if tokens.len() > 40 {
        return Err("Too many arguments.".into());
    }
    let mut out = vec![];
    let mut it = tokens.into_iter();
    let mut goals = 0;
    while let Some(t) = it.next() {
        match t {
            "mvn" | "./mvnw" | "mvnw" if out.is_empty() => continue,
            "-pl" | "--projects" | "-P" | "--activate-profiles" | "-T" | "--threads" => {
                let v = it.next().ok_or_else(|| format!("{t} needs a value."))?;
                if !LIST.is_match(v) {
                    return Err(format!("Invalid value for {t}: {v}"));
                }
                out.extend([t.to_string(), v.to_string()]);
            }
            _ if t.starts_with("-P") && t.len() > 2 && LIST.is_match(&t[2..]) => out.push(t.into()),
            _ if t.starts_with("-D") => {
                let key = t[2..].split('=').next().unwrap_or("");
                if !PROPERTY.is_match(t) || key.starts_with("maven.repo") || key.starts_with("maven.ext") || key == "settings" {
                    return Err(format!("This option isn't supported here: {t}"));
                }
                out.push(t.into());
            }
            _ if FLAGS.contains(&t) => out.push(t.into()),
            _ if t.starts_with('-') => return Err(format!("This option isn't supported here: {t}")),
            _ if GOAL.is_match(t) => {
                goals += 1;
                out.push(t.into());
            }
            _ => return Err(format!("Not a goal or phase: {t}")),
        }
    }
    if goals == 0 {
        return Err("Enter a goal or phase.".into());
    }
    Ok(out)
}

/// A one-off task for a goal line in one of the workspace's Maven projects.
pub fn goal_task(root: &str, project: &str, line: &str, profiles: &[String], offline: bool, skip_tests: bool) -> Result<BuildTask, String> {
    let all = projects(root);
    let mut flat = vec![];
    flatten(&all, &mut flat);
    let p = flat.iter().find(|p| p.path == project).ok_or("This Maven project no longer exists. Reload the projects.")?;
    let mut args = arguments(line)?;
    for prof in profiles {
        if !p.profiles.contains(prof) && !flat.iter().any(|x| x.profiles.contains(prof)) {
            return Err(format!("Unknown profile: {prof}"));
        }
    }
    if !profiles.is_empty() {
        args.push(format!("-P{}", profiles.join(",")));
    }
    if offline && !args.iter().any(|a| a == "-o" || a == "--offline") {
        args.push("-o".into());
    }
    if skip_tests && !args.iter().any(|a| a.starts_with("-DskipTests")) {
        args.push("-DskipTests".into());
    }
    // Nearest wrapper at or above the project, relative to it.
    let depth = if project.is_empty() { 0 } else { project.split('/').count() };
    let exe = (0..=depth)
        .find_map(|up| {
            let parts: Vec<&str> = if project.is_empty() { vec![] } else { project.split('/').collect() };
            let dir = parts[..parts.len() - up].join("/");
            let at = if dir.is_empty() { Path::new(root).join("mvnw") } else { Path::new(root).join(&dir).join("mvnw") };
            at.is_file().then(|| if up == 0 { "./mvnw".to_string() } else { format!("{}mvnw", "../".repeat(up)) })
        })
        .unwrap_or_else(|| "mvn".into());
    let shown = args.iter().filter(|a| !a.starts_with('-')).cloned().collect::<Vec<_>>().join(" ");
    let mut argv = vec![exe, "-B".into(), "--no-transfer-progress".into()];
    argv.extend(args.iter().cloned());
    let mut t = BuildTask {
        id: format!("Maven:{project}:goal:{}", args.join(" ")),
        tool: Tool::Maven,
        project: project.into(),
        title: format!("{} [{shown}]", p.name),
        kind: Kind::Task,
        argv,
        script: None,
        port: None,
        health_path: None,
        accepts_profile: false,
        debuggable: false,
    };
    if args.iter().any(|a| a == "spring-boot:run") {
        t.kind = Kind::Service;
        t.port = crate::detector::spring_port(&Path::new(root).join(project)).or(Some(8080));
        t.health_path = Some("/".into());
    }
    t.debuggable = crate::runner::debug_task(&t, 1).is_some();
    Ok(t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn xml_text_keeps_entities_and_cdata() {
        let p = super::parse("<project><d>Tom &amp; Jerry &#64;home &lt;3</d><c><![CDATA[a<b]]></c></project>").unwrap();
        assert_eq!(p.children[0].text, "Tom & Jerry @home <3");
        assert_eq!(p.children[1].text, "a<b");
    }

    use super::*;

    const PARENT: &str = r#"<?xml version="1.0"?>
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <groupId>com.acme</groupId>
  <artifactId>shop</artifactId>
  <version>1.4.0-SNAPSHOT</version>
  <packaging>pom</packaging>
  <name>Acme Shop</name>
  <properties><boot.version>3.3.1</boot.version></properties>
  <modules><module>api</module><module>../escape</module></modules>
  <profiles><profile><id>ci</id></profile><profile><id>native</id></profile></profiles>
</project>"#;

    const API: &str = r#"<project>
  <parent><groupId>com.acme</groupId><artifactId>shop</artifactId><version>1.4.0-SNAPSHOT</version></parent>
  <artifactId>shop-api</artifactId>
  <!-- <packaging>war</packaging> -->
  <dependencies>
    <dependency><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter-web</artifactId><version>${boot.version}</version></dependency>
    <dependency><groupId>com.acme</groupId><artifactId>shop-core</artifactId><version>${project.version}</version></dependency>
    <dependency><groupId>org.junit.jupiter</groupId><artifactId>junit-jupiter</artifactId><scope>test</scope></dependency>
  </dependencies>
  <build><plugins>
    <plugin><groupId>org.springframework.boot</groupId><artifactId>spring-boot-maven-plugin</artifactId></plugin>
    <plugin><artifactId>maven-surefire-plugin</artifactId><version>3.2.5</version></plugin>
    <plugin><groupId>org.acme</groupId><artifactId>codegen-maven-plugin</artifactId>
      <executions><execution><goals><goal>generate</goal></goals></execution></executions></plugin>
  </plugins></build>
</project>"#;

    fn workspace() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("pom.xml"), PARENT).unwrap();
        std::fs::create_dir_all(t.path().join("api")).unwrap();
        std::fs::write(t.path().join("api/pom.xml"), API).unwrap();
        std::fs::write(t.path().join("mvnw"), "#!/bin/sh").unwrap();
        t
    }

    #[test]
    fn reads_the_reactor() {
        let t = workspace();
        let ps = projects(t.path().to_str().unwrap());
        assert_eq!(ps.len(), 1);
        let root = &ps[0];
        assert_eq!((root.name.as_str(), root.packaging.as_str(), root.profiles.len()), ("Acme Shop", "pom", 2));
        assert_eq!(root.modules.len(), 1, "modules outside the project are skipped");
        assert_eq!(root.plugins.iter().map(|p| p.prefix.as_str()).collect::<Vec<_>>(), vec!["clean", "deploy", "install", "site"]);

        let api = &root.modules[0];
        assert_eq!((api.path.as_str(), api.name.as_str(), api.group_id.as_str(), api.version.as_str()), ("api", "shop-api", "com.acme", "1.4.0-SNAPSHOT"));
        assert_eq!(api.packaging, "jar", "commented-out packaging doesn't count");
        let deps: Vec<(&str, Option<&str>, &str)> = api.dependencies.iter().map(|d| (d.artifact_id.as_str(), d.version.as_deref(), d.scope.as_str())).collect();
        assert_eq!(
            deps,
            vec![
                ("spring-boot-starter-web", Some("3.3.1"), "compile"),
                ("shop-core", Some("1.4.0-SNAPSHOT"), "compile"),
                ("junit-jupiter", None, "test"),
            ]
        );
        let plugin = |pre: &str| api.plugins.iter().find(|p| p.prefix == pre).unwrap();
        assert!(plugin("spring-boot").goals.contains(&"run".to_string()) && !plugin("spring-boot").implicit);
        assert_eq!(plugin("surefire").version.as_deref(), Some("3.2.5"));
        assert_eq!(plugin("codegen").goals, vec!["generate"]);
        assert!(plugin("compiler").implicit && plugin("jar").implicit);
    }

    #[test]
    fn prefixes_follow_maven() {
        assert_eq!(prefix("maven-surefire-plugin"), "surefire");
        assert_eq!(prefix("spring-boot-maven-plugin"), "spring-boot");
        assert_eq!(prefix("jacoco-plugin"), "jacoco");
    }

    #[test]
    fn goal_lines_are_checked() {
        assert_eq!(arguments("mvn clean install -DskipTests -pl api -am -Pci").unwrap(), vec!["clean", "install", "-DskipTests", "-pl", "api", "-am", "-Pci"]);
        assert_eq!(arguments("org.apache.maven.plugins:maven-dependency-plugin:3.6.1:tree@x").unwrap().len(), 1);
        for bad in ["", "-DskipTests", "clean -f other/pom.xml", "clean -s evil.xml", "clean -Dmaven.repo.local=/tmp/x", "install; rm -rf /", "test $(id)", "-pl"] {
            assert!(arguments(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn goal_tasks_run_in_the_module_with_the_wrapper() {
        let t = workspace();
        let root = t.path().to_str().unwrap();
        let task = goal_task(root, "api", "clean verify", &["ci".into()], true, true).unwrap();
        assert_eq!(task.argv, vec!["../mvnw", "-B", "--no-transfer-progress", "clean", "verify", "-Pci", "-o", "-DskipTests"]);
        assert_eq!(task.title, "shop-api [clean verify]");
        assert_eq!(task.kind, Kind::Task);
        assert_eq!(goal_task(root, "api", "spring-boot:run", &[], false, false).unwrap().kind, Kind::Service);
        assert!(goal_task(root, "elsewhere", "clean", &[], false, false).is_err());
        assert!(goal_task(root, "", "clean", &["nope".into()], false, false).is_err());
    }
}
