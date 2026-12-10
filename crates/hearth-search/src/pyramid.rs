//! The test pyramid ("test house"): which tests a project has, on two axes.
//!
//! - **Scope** (the level): unit → component → integration → system. Read from the sources, so
//!   the pyramid shows before anything ran, and joined with the reports for results.
//! - **Purpose**: functional correctness, performance, reliability, security, usability.
//!
//! Plus kinds that cut across both (smoke, acceptance, contract, snapshot, property-based).
//! Conventions decide; `.hearth/tests.json` overrides them:
//!
//! ```json
//! { "levels": { "system": ["ui-tests/**"], "integration": ["**/*Repository*Test.java"] },
//!   "purposes": { "performance": ["load/**"] },
//!   "ignore": ["**/fixtures/**"] }
//! ```
//!
//! Patterns are globs (`**`, `*`, `?`) over the project-relative path; a pattern without `/`
//! also matches the file name and the class name of reported tests.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Scope of a test, from the developer's view (unit) to the user's (system).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, Default)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Unit,
    Component,
    Integration,
    #[serde(alias = "e2e")]
    System,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Unit, Level::Component, Level::Integration, Level::System];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, Default)]
#[serde(rename_all = "lowercase")]
pub enum Purpose {
    /// Correctness.
    #[default]
    Functional,
    Performance,
    Reliability,
    Security,
    /// Accessibility and visual checks.
    Usability,
}

impl Purpose {
    pub const ALL: [Purpose; 5] = [Purpose::Functional, Purpose::Performance, Purpose::Reliability, Purpose::Security, Purpose::Usability];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Smoke,
    Acceptance,
    Contract,
    Snapshot,
    Property,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Smoke, Kind::Acceptance, Kind::Contract, Kind::Snapshot, Kind::Property];
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestFile {
    pub path: String,
    pub level: Level,
    pub purpose: Purpose,
    pub kinds: Vec<Kind>,
    pub tests: usize,
    /// Why it got its level (shown as a tooltip).
    pub reason: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Config {
    #[serde(default)]
    levels: HashMap<Level, Vec<String>>,
    #[serde(default)]
    purposes: HashMap<Purpose, Vec<String>>,
    #[serde(default)]
    ignore: Vec<String>,
}

type Globs = Vec<(Regex, bool)>;

/// Compiled `.hearth/tests.json`.
#[derive(Debug, Default)]
pub struct Rules {
    levels: Vec<(Level, Globs)>,
    purposes: Vec<(Purpose, Globs)>,
    ignore: Globs,
}

fn glob(p: &str) -> Option<(Regex, bool)> {
    let mut re = String::from("^");
    let chars: Vec<char> = p.trim().trim_start_matches("./").chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' if chars.get(i + 1) == Some(&'*') => {
                // `**/` also matches no folder at all.
                if chars.get(i + 2) == Some(&'/') {
                    re.push_str("(?:.*/)?");
                    i += 1;
                } else {
                    re.push_str(".*");
                }
                i += 1;
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    re.push('$');
    Some((Regex::new(&re).ok()?, p.contains('/')))
}

fn matches(rules: &Globs, path: &str, name: Option<&str>) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    rules.iter().any(|(re, has_slash)| re.is_match(path) || (!has_slash && (re.is_match(file) || name.is_some_and(|n| re.is_match(n)))))
}

impl Rules {
    pub fn load(root: &str) -> Rules {
        let Ok(text) = std::fs::read_to_string(Path::new(root).join(".hearth/tests.json")) else { return Rules::default() };
        Rules::parse(&text)
    }

    pub fn parse(text: &str) -> Rules {
        let Ok(c) = serde_json::from_str::<Config>(text) else { return Rules::default() };
        let compile = |v: &[String]| v.iter().filter_map(|p| glob(p)).collect::<Globs>();
        // Widest scope first: a system rule wins over an integration rule.
        let levels = [Level::System, Level::Integration, Level::Component, Level::Unit]
            .into_iter()
            .filter_map(|l| c.levels.get(&l).map(|v| (l, compile(v))))
            .collect();
        let purposes = Purpose::ALL.into_iter().filter_map(|p| c.purposes.get(&p).map(|v| (p, compile(v)))).collect();
        Rules { levels, purposes, ignore: compile(&c.ignore) }
    }

    pub fn level(&self, path: &str, name: Option<&str>) -> Option<Level> {
        self.levels.iter().find(|(_, r)| matches(r, path, name)).map(|(l, _)| *l)
    }

    pub fn purpose(&self, path: &str) -> Option<Purpose> {
        self.purposes.iter().find(|(_, r)| matches(r, path, None)).map(|(p, _)| *p)
    }

    pub fn ignored(&self, path: &str) -> bool {
        matches(&self.ignore, path, None)
    }
}

fn segments(path: &str) -> Vec<String> {
    path.to_ascii_lowercase().split('/').map(str::to_owned).collect()
}

/// Folder names (any level of the path) that name a scope or purpose.
const SYSTEM_DIRS: &[&str] = &[
    "e2e", "e2e-tests", "end2end", "end-to-end", "cypress", "playwright", "ui-tests", "uitests", "selenium", "webdriver",
    "system-tests", "systemtests", "system", "acceptance", "acceptance-tests",
];
const IT_DIRS: &[&str] = &["integration", "integration-tests", "integration_tests", "integrationtest", "integrationtests", "it", "itest"];
const COMPONENT_DIRS: &[&str] = &["component-tests", "componenttests", "componenttest", "component_tests"];
const PERF_DIRS: &[&str] = &["perf", "performance", "load", "loadtest", "load-tests", "loadtests", "stress", "benchmark", "benchmarks", "benches", "jmh", "gatling", "k6", "locust"];
const SECURITY_DIRS: &[&str] = &["security", "security-tests", "securitytests", "pentest", "zap", "owasp"];
const RELIABILITY_DIRS: &[&str] = &["chaos", "resilience", "reliability", "failover", "fault-injection"];
const USABILITY_DIRS: &[&str] = &["a11y", "accessibility", "visual", "visual-tests", "lighthouse"];

// Content signals count only as real imports, annotations or calls at the start of a line,
// so a file that merely mentions a library (like this one) is not taken for such a test.
const IMPORT: &str = r#"(?m)^\s*(?:import\b[^\n]*?\bfrom\s*|import\s*|(?:const|let|var)\s[^\n]*?=\s*require\()['"]"#;

fn js_import(libs: &str) -> String {
    format!(r#"{IMPORT}(?:{libs})['"/]"#)
}

static SYSTEM_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[
        js_import(r"@playwright/test|playwright|cypress|puppeteer|webdriverio|selenium-webdriver|@wdio/[\w-]+|testcafe|nightwatch"),
        r"(?m)^\s*import\s+(?:static\s+)?(?:org\.openqa\.selenium|com\.codeborne\.selenide|com\.microsoft\.playwright)\.".into(),
        r"(?m)^\s*(?:from|import)\s+(?:selenium|playwright|splinter)\b".into(),
        r"(?m)^\s*cy\.visit\(".into(),
    ].join("|"))
    .unwrap()
});
static IT_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[
        r"(?m)^\s*@(?:SpringBootTest|Testcontainers|QuarkusTest|QuarkusIntegrationTest|MicronautTest)\b".into(),
        r"(?m)^\s*import\s+(?:static\s+)?org\.testcontainers\.".into(),
        js_import(r"supertest|testcontainers|@testcontainers/[\w-]+"),
        r"(?m)^\s*(?:from|import)\s+testcontainers\b".into(),
        r#"(?m)^\s*"github\.com/testcontainers/"#.into(),
        r"(?m)^//go:build\s+integration|(?m)^// \+build integration|(?m)^\s*@pytest\.mark\.integration".into(),
    ].join("|"))
    .unwrap()
});
static COMPONENT_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[
        r"(?m)^\s*@(?:WebMvcTest|WebFluxTest|DataJpaTest|DataMongoTest|DataJdbcTest|JdbcTest|JsonTest|RestClientTest|GraphQlTest)\b".into(),
        js_import(r"@testing-library/(?:react|vue|svelte|angular|preact|react-native)|@vue/test-utils|enzyme|@angular/core/testing|@playwright/experimental-ct-[\w-]+"),
    ].join("|"))
    .unwrap()
});
static PERF_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[
        r"(?m)^\s*@Benchmark\b".into(),
        r"(?m)^\s*import\s+(?:static\s+)?io\.gatling\.".into(),
        js_import(r"k6|k6/http|autocannon|artillery"),
        r"(?m)^\s*from\s+locust\s+import|(?m)^\s*use\s+criterion::|(?m)^\s*criterion_group!".into(),
    ].join("|"))
    .unwrap()
});
static SECURITY_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[js_import(r"zaproxy|@zaproxy/[\w-]+"), r"(?m)^\s*(?:from|import)\s+zapv2\b|(?m)^\s*import\s+org\.zaproxy\.".into()].join("|")).unwrap()
});
static RELIABILITY_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[js_import(r"toxiproxy-node-client|chaos-[\w-]+"), r"(?m)^\s*import\s+(?:static\s+)?(?:eu\.rekawek\.toxiproxy|org\.testcontainers\.containers\.ToxiproxyContainer|de\.codecentric\.spring\.boot\.chaos)".into()].join("|")).unwrap()
});
static USABILITY_CONTENT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[js_import(r"@axe-core/[\w-]+|axe-core|jest-axe|vitest-axe|pa11y|lighthouse|@percy/[\w-]+|backstopjs"), r"(?m)^\s*import\s+(?:static\s+)?com\.deque\.html\.axecore".into(), r"toHaveScreenshot\(|toMatchImageSnapshot\(".into()].join("|")).unwrap()
});
static SMOKE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"@Tag\(\s*"smoke"\s*\)|@smoke\b|pytest\.mark\.smoke|\{\s*tag:\s*['"]@smoke"#).unwrap());
static CONTRACT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[js_import(r"@pact-foundation/[\w-]+"), r"(?m)^\s*import\s+(?:static\s+)?(?:au\.com\.dius\.pact|org\.springframework\.cloud\.contract)\.|(?m)^\s*from\s+pact\s+import|(?m)^\s*@(?:Pact|PactTestFor|Provider)\b".into()].join("|")).unwrap()
});
static SNAPSHOT: Lazy<Regex> = Lazy::new(|| Regex::new(r"toMatchSnapshot\(|toMatchInlineSnapshot\(|assert_snapshot!|assert_debug_snapshot!|assert_yaml_snapshot!|Approvals\.verify|\bsnapshot\.assert_match\(").unwrap());
static PROPERTY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&[js_import(r"fast-check"), r"proptest!|quickcheck!|#\[quickcheck\]|(?m)^\s*@(?:Property|given)\b|(?m)^\s*from\s+hypothesis\s+import|(?m)^\s*import\s+net\.jqwik\.|\bfc\.assert\(".into()].join("|")).unwrap()
});

/// Test cases in a file, by language (at least 1 for a test file).
fn count_tests(path: &str, text: &str) -> usize {
    static JVM: Lazy<Regex> = Lazy::new(|| Regex::new(r"@(Test|ParameterizedTest|RepeatedTest|TestFactory|TestTemplate|Property|Benchmark)\b").unwrap());
    static SPOCK: Lazy<Regex> = Lazy::new(|| Regex::new(r#"(?m)^\s*def\s+["']"#).unwrap());
    static GATLING: Lazy<Regex> = Lazy::new(|| Regex::new(r"\bscenario\(").unwrap());
    static GO: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^func (?:Test|Benchmark|Fuzz)\w*\(").unwrap());
    static JS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^\s*(?:it|test|bench)(?:\.(?:only|skip|todo|concurrent|each\s*\([^\n]*?\)|each`[^`]*`))?\s*\(").unwrap());
    static PY: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^\s*(?:async\s+)?def test\w*\(|(?m)^\s*@task\b").unwrap());
    static RS: Lazy<Regex> = Lazy::new(|| Regex::new(r"#\[(?:tokio::|async_std::)?test\b|(?m)^\s*fn \w+\(c: &mut Criterion\)").unwrap());
    static FEATURE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?m)^\s*Scenario(?: Outline)?:").unwrap());
    static CS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[(?:Fact|Theory|Test|TestMethod|TestCase)\b").unwrap());
    static RB: Lazy<Regex> = Lazy::new(|| Regex::new(r#"(?m)^\s*(?:it|scenario|specify)\s*\(?\s*["']|^\s*def test_"#).unwrap());
    static PHP: Lazy<Regex> = Lazy::new(|| Regex::new(r"function test\w*\s*\(|@test\b|#\[Test\]").unwrap());
    let ext = path.rsplit('.').next().unwrap_or("");
    let n = match ext {
        "java" | "kt" => JVM.find_iter(text).count(),
        "scala" => JVM.find_iter(text).count().max(GATLING.find_iter(text).count()),
        "groovy" => JVM.find_iter(text).count().max(SPOCK.find_iter(text).count()),
        "go" => GO.find_iter(text).count(),
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" => JS.find_iter(text).count(),
        "py" => PY.find_iter(text).count(),
        "rs" => RS.find_iter(text).count(),
        "feature" => FEATURE.find_iter(text).count(),
        "cs" => CS.find_iter(text).count(),
        "rb" => RB.find_iter(text).count(),
        "php" => PHP.find_iter(text).count(),
        _ => 0,
    };
    n.max(1)
}

fn in_dir(segs: &[String], names: &[&str]) -> bool {
    segs[..segs.len().saturating_sub(1)].iter().any(|s| names.contains(&s.as_str()))
}

/// Whether `path` is a test source by naming conventions (Rust: decided by its content).
fn is_test_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let file = lower.rsplit('/').next().unwrap_or(&lower);
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    let segs = segments(path);
    match ext {
        "java" | "kt" | "groovy" | "scala" => {
            let original = path.rsplit('/').next().unwrap_or(path);
            let ostem = original.rsplit_once('.').map_or(original, |x| x.0);
            ["Test", "Tests", "IT", "ITCase", "Spec", "TestCase", "E2E", "Benchmark", "Simulation"].iter().any(|s| ostem.ends_with(s))
                || (ostem.starts_with("Test") && ostem.len() > 4)
        }
        "go" => stem.ends_with("_test"),
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" => {
            [".test", ".spec", ".cy", ".e2e", ".e2e-spec", ".int.test", ".integration", ".bench", ".ct"].iter().any(|s| stem.ends_with(s) || stem.contains(&format!("{s}.")))
                || in_dir(&segs, &["__tests__"])
                // Load-test scripts (k6, artillery) are plain scripts in their folder.
                || in_dir(&segs, &["k6", "load", "loadtest", "load-tests", "perf", "performance"])
        }
        "py" => stem.starts_with("test_") || stem.ends_with("_test") || stem == "locustfile",
        "feature" => true,
        "cs" => stem.ends_with("tests") || stem.ends_with("test"),
        "rb" => stem.ends_with("_spec") || stem.ends_with("_test"),
        "php" => stem.ends_with("test"),
        "rs" => true, // decided by content
        _ => false,
    }
}

/// Playwright projects: their test folders (`testDir`, default `tests`); component-test configs
/// (`playwright-ct.config`) are told apart.
fn playwright_dirs(root: &str, index: &[String]) -> Vec<(String, bool)> {
    static TEST_DIR: Lazy<Regex> = Lazy::new(|| Regex::new(r#"testDir\s*:\s*['"]\.?/?([^'"]+)['"]"#).unwrap());
    index
        .iter()
        .filter_map(|p| {
            let f = p.rsplit('/').next().unwrap_or(p);
            let ct = f.starts_with("playwright-ct.config.");
            (f.starts_with("playwright.config.") || ct).then_some((p, ct))
        })
        .map(|(p, ct)| {
            let dir = p.rsplit_once('/').map_or("", |x| x.0);
            let text = std::fs::read_to_string(Path::new(root).join(p)).unwrap_or_default();
            let test_dir = TEST_DIR.captures(&text).map_or_else(|| "tests".to_owned(), |c| c[1].trim_end_matches('/').to_owned());
            (if dir.is_empty() { test_dir } else { format!("{dir}/{test_dir}") }, ct)
        })
        .collect()
}

/// The level by path and name alone (reports, and files before reading them).
pub fn level_by_name(path: &str, name: Option<&str>) -> Option<(Level, &'static str)> {
    let segs = segments(path);
    let file = segs.last().cloned().unwrap_or_default();
    let original = path.rsplit('/').next().unwrap_or(path);
    let ostem = original.split('.').next().unwrap_or(original);
    let cls = name.map(|n| n.rsplit(['.', '/', ':']).next().unwrap_or(n)).unwrap_or("");
    let ends = |suffixes: &[&str]| [ostem, cls].iter().any(|s| suffixes.iter().any(|x| s.ends_with(x)));
    if in_dir(&segs, SYSTEM_DIRS)
        || [".cy.", ".e2e.", ".e2e-spec."].iter().any(|s| file.contains(s))
        || file.ends_with(".feature")
        || ends(&["E2E", "E2ETest", "E2ETests", "UITest", "UITests", "SystemTest", "SystemTests", "AcceptanceTest"])
        || name.is_some_and(|n| n.to_ascii_lowercase().contains("e2e"))
    {
        return Some((Level::System, "system / end-to-end naming"));
    }
    if in_dir(&segs, IT_DIRS)
        || segs.iter().any(|s| s == "failsafe-reports" || s == "integrationtest")
        || [".int.test.", ".integration.", "_integration_test."].iter().any(|s| file.contains(s))
        || ends(&["IT", "ITCase", "IntegrationTest", "IntegrationTests"])
    {
        return Some((Level::Integration, "integration naming"));
    }
    if in_dir(&segs, COMPONENT_DIRS)
        || [".ct.", ".component.test.", ".component.spec."].iter().any(|s| file.contains(s))
        || ends(&["ComponentTest", "ComponentTests"])
        || segs.iter().any(|s| s == "componenttest")
    {
        return Some((Level::Component, "component naming"));
    }
    None
}

/// Purpose by folder, file name or content.
fn purpose_of(path: &str, text: &str) -> Purpose {
    let segs = segments(path);
    let file = segs.last().cloned().unwrap_or_default();
    let by = |dirs: &[&str], words: &[&str], content: &Regex| {
        in_dir(&segs, dirs) || words.iter().any(|w| file.contains(w)) || content.is_match(text)
    };
    if by(PERF_DIRS, &["benchmark", ".bench.", "simulation.", "loadtest", "perftest", "locustfile"], &PERF_CONTENT)
        || (path.contains("benches/") && path.ends_with(".rs"))
    {
        Purpose::Performance
    } else if by(SECURITY_DIRS, &["securitytest", ".security."], &SECURITY_CONTENT) {
        Purpose::Security
    } else if by(RELIABILITY_DIRS, &["chaostest", "resiliencetest", ".chaos."], &RELIABILITY_CONTENT) {
        Purpose::Reliability
    } else if by(USABILITY_DIRS, &["a11y", "accessibility", ".visual."], &USABILITY_CONTENT) {
        Purpose::Usability
    } else {
        Purpose::Functional
    }
}

fn kinds_of(path: &str, text: &str) -> Vec<Kind> {
    let segs = segments(path);
    let file = segs.last().cloned().unwrap_or_default();
    let mut k = vec![];
    if in_dir(&segs, &["smoke", "smoke-tests"]) || file.contains("smoke") || SMOKE.is_match(text) {
        k.push(Kind::Smoke);
    }
    if file.ends_with(".feature") || in_dir(&segs, &["acceptance", "acceptance-tests", "features"]) || file.contains("acceptance") {
        k.push(Kind::Acceptance);
    }
    if in_dir(&segs, &["pact", "pacts", "contract", "contracts", "contract-tests"]) || file.contains("contract") || CONTRACT.is_match(text) {
        k.push(Kind::Contract);
    }
    if SNAPSHOT.is_match(text) {
        k.push(Kind::Snapshot);
    }
    if PROPERTY.is_match(text) {
        k.push(Kind::Property);
    }
    k
}

/// The signal that matched, for the tooltip.
fn signal(re: &Regex, text: &str) -> String {
    re.find(text).map(|m| m.as_str().trim().chars().take(60).collect()).unwrap_or_default()
}

/// Test files of the project with level, purpose, kinds and number of tests.
pub fn inventory(root: &str, index: &[String], rules: &Rules) -> Vec<TestFile> {
    let playwright = playwright_dirs(root, index);
    let mut out = vec![];
    for path in index {
        if out.len() >= 20_000 || !is_test_file(path) || rules.ignored(path) {
            continue;
        }
        let full = Path::new(root).join(path);
        if std::fs::metadata(&full).map(|m| m.len() > 1 << 20).unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&full) else { continue };
        let rust = path.ends_with(".rs");
        // Rust: crate-level `tests/` are integration tests, `benches/` benchmarks; elsewhere only
        // files with tests count.
        let outside_src = !path.starts_with("src/") && !path.contains("/src/");
        let rust_integration = rust && outside_src && (path.starts_with("tests/") || path.contains("/tests/"));
        let rust_bench = rust && outside_src && (path.starts_with("benches/") || path.contains("/benches/"));
        if rust && !rust_integration && !rust_bench && !text.contains("#[cfg(test)]") && !text.contains("#[test]") {
            continue;
        }
        let tests = count_tests(path, &text);
        let pw = playwright.iter().find(|(d, _)| path.starts_with(&format!("{d}/")));
        let (level, reason) = if let Some(l) = rules.level(path, None) {
            (l, ".hearth/tests.json".to_owned())
        } else if let Some((_, ct)) = pw {
            if *ct { (Level::Component, "Playwright component tests".into()) } else { (Level::System, "Playwright test folder".into()) }
        } else if let Some((l, why)) = level_by_name(path, None) {
            (l, why.into())
        } else if SYSTEM_CONTENT.is_match(&text) {
            (Level::System, signal(&SYSTEM_CONTENT, &text))
        } else if rust_integration {
            (Level::Integration, "Rust tests/ folder".into())
        } else if IT_CONTENT.is_match(&text) {
            (Level::Integration, signal(&IT_CONTENT, &text))
        } else if COMPONENT_CONTENT.is_match(&text) {
            (Level::Component, signal(&COMPONENT_CONTENT, &text))
        } else {
            (Level::Unit, "default".into())
        };
        let purpose = rules.purpose(path).unwrap_or_else(|| purpose_of(path, &text));
        out.push(TestFile { path: path.clone(), level, purpose, kinds: kinds_of(path, &text), tests, reason });
    }
    out
}

/// Level of a reported suite/case: config, then the source file it came from, then names.
pub struct Classifier<'a> {
    rules: &'a Rules,
    by_stem: HashMap<String, Level>,
    files: &'a [TestFile],
}

impl<'a> Classifier<'a> {
    pub fn new(rules: &'a Rules, files: &'a [TestFile]) -> Self {
        let mut by_stem = HashMap::new();
        for f in files {
            let name = f.path.rsplit('/').next().unwrap_or(&f.path);
            let stem = name.split('.').next().unwrap_or(name).to_owned();
            by_stem.entry(stem).or_insert(f.level);
        }
        Classifier { rules, by_stem, files }
    }

    /// `report`: the report file; `names`: suite name, class name (most specific last).
    pub fn level(&self, report: &str, names: &[&str]) -> Level {
        for n in names.iter().rev() {
            if let Some(l) = self.rules.level(n, Some(n)) {
                return l;
            }
        }
        if let Some(l) = self.rules.level(report, None) {
            return l;
        }
        for n in names.iter().rev() {
            // A path (JS reporters name suites by file).
            if n.contains('/') {
                if let Some(f) = self.files.iter().find(|f| f.path.ends_with(n.trim_start_matches("./")) || n.ends_with(&f.path)) {
                    return f.level;
                }
            }
            let simple = n.rsplit(['.', '/', '\\', ':', '$']).find(|s| !s.is_empty() && !["java", "kt", "ts", "js", "tsx", "py"].contains(s)).unwrap_or(n);
            if let Some(l) = self.by_stem.get(simple) {
                return *l;
            }
        }
        for n in names.iter().rev() {
            if let Some((l, _)) = level_by_name(n, Some(n)) {
                return l;
            }
        }
        level_by_name(report, None).map_or(Level::Unit, |x| x.0)
    }
}

// ---------- Shape ----------

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelStats {
    pub level: Level,
    /// From the sources.
    pub files: usize,
    pub tests: usize,
    /// From the reports.
    pub reported: usize,
    pub failed: usize,
    pub skipped: usize,
    pub time: f64,
}

/// Tests of one scope and purpose (the matrix).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub level: Level,
    pub purpose: Purpose,
    pub files: usize,
    pub tests: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindStats {
    pub kind: Kind,
    pub files: usize,
    pub tests: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// No tests found.
    Empty,
    /// Many unit, fewer integration, fewest system tests.
    Pyramid,
    /// Only unit and component tests.
    UnitOnly,
    /// Unit and system tests, few integration tests in between.
    Hourglass,
    /// Integration tests dominate (testing trophy / diamond).
    Trophy,
    /// More system than unit tests: slow, brittle feedback.
    IceCreamCone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "code")]
pub enum Hint {
    NoUnit,
    NoIntegration,
    NoSystem,
    /// System tests outnumber integration tests.
    TopHeavy,
    /// Only correctness is tested: no performance, reliability, security or usability tests.
    OnlyFunctional,
    /// Tests found in the sources but no report for this level.
    NotRun { level: Level },
    Failing { level: Level, count: usize },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pyramid {
    pub levels: Vec<LevelStats>,
    pub matrix: Vec<Cell>,
    pub kinds: Vec<KindStats>,
    pub shape: Shape,
    pub hints: Vec<Hint>,
    /// `.hearth/tests.json` exists.
    pub configured: bool,
}

/// `base`: unit + component tests, `mid`: integration, `top`: system.
pub fn shape(base: usize, mid: usize, top: usize) -> Shape {
    match (base, mid, top) {
        (0, 0, 0) => Shape::Empty,
        (_, 0, 0) => Shape::UnitOnly,
        _ if top > base => Shape::IceCreamCone,
        _ if mid > base => Shape::Trophy,
        _ if top > mid => Shape::Hourglass,
        _ => Shape::Pyramid,
    }
}

pub fn summarize(levels: Vec<LevelStats>, files: &[TestFile], configured: bool) -> Pyramid {
    let get = |l: Level| levels.iter().find(|s| s.level == l).cloned().unwrap_or(LevelStats { level: l, ..Default::default() });
    let all: Vec<LevelStats> = Level::ALL.iter().map(|l| get(*l)).collect();
    // Sources first; projects whose tests aren't recognised still get a shape from reports.
    let from_sources = all.iter().any(|s| s.tests > 0);
    let count = |l: Level| {
        let s = &all[l as usize];
        if from_sources { s.tests } else { s.reported }
    };
    let (u, c, i, s) = (count(Level::Unit), count(Level::Component), count(Level::Integration), count(Level::System));
    let shape = shape(u + c, i, s);
    let mut hints = vec![];
    if u + c + i + s > 0 {
        if u == 0 {
            hints.push(Hint::NoUnit);
        }
        if i == 0 {
            hints.push(Hint::NoIntegration);
        }
        if s == 0 {
            hints.push(Hint::NoSystem);
        }
        if s > i && i > 0 {
            hints.push(Hint::TopHeavy);
        }
        if !files.is_empty() && files.iter().all(|f| f.purpose == Purpose::Functional) {
            hints.push(Hint::OnlyFunctional);
        }
    }
    for st in &all {
        if st.failed > 0 {
            hints.push(Hint::Failing { level: st.level, count: st.failed });
        }
    }
    if all.iter().any(|st| st.reported > 0) {
        for st in &all {
            if st.tests > 0 && st.reported == 0 {
                hints.push(Hint::NotRun { level: st.level });
            }
        }
    }
    let mut matrix = vec![];
    for l in Level::ALL {
        for p in Purpose::ALL {
            let fs: Vec<&TestFile> = files.iter().filter(|f| f.level == l && f.purpose == p).collect();
            matrix.push(Cell { level: l, purpose: p, files: fs.len(), tests: fs.iter().map(|f| f.tests).sum() });
        }
    }
    let kinds = Kind::ALL
        .iter()
        .map(|k| {
            let fs: Vec<&TestFile> = files.iter().filter(|f| f.kinds.contains(k)).collect();
            KindStats { kind: *k, files: fs.len(), tests: fs.iter().map(|f| f.tests).sum() }
        })
        .collect();
    Pyramid { levels: all, matrix, kinds, shape, hints, configured }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(level_by_name("src/test/java/shop/CheckoutIT.java", None).unwrap().0, Level::Integration);
        assert_eq!(level_by_name("target/failsafe-reports/TEST-x.xml", None).unwrap().0, Level::Integration);
        assert_eq!(level_by_name("build/test-results/integrationTest/TEST-x.xml", None).unwrap().0, Level::Integration);
        assert_eq!(level_by_name("e2e/login.spec.ts", None).unwrap().0, Level::System);
        assert_eq!(level_by_name("cypress/e2e/a.cy.ts", None).unwrap().0, Level::System);
        assert_eq!(level_by_name("src/test/java/shop/CheckoutSystemTest.java", None).unwrap().0, Level::System);
        assert_eq!(level_by_name("src/api/user.integration.test.ts", None).unwrap().0, Level::Integration);
        assert_eq!(level_by_name("src/ui/Button.ct.tsx", None).unwrap().0, Level::Component);
        assert_eq!(level_by_name("x.xml", Some("shop.CartComponentTest")).unwrap().0, Level::Component);
        assert!(level_by_name("src/test/java/shop/CheckoutTest.java", None).is_none());
        assert!(level_by_name("src/main/java/shop/Item.java", Some("shop.ItemTest")).is_none());
        assert_eq!(level_by_name("x.xml", Some("shop.CheckoutServiceIT")).unwrap().0, Level::Integration);
    }

    #[test]
    fn globs() {
        let r = Rules::parse(r#"{"levels":{"e2e":["ui/**"],"integration":["*RepositoryTest","**/db/*.ts"],"component":["web/**"]},"purposes":{"security":["sec/**"]},"ignore":["**/fixtures/**"]}"#);
        assert_eq!(r.level("ui/a/b.ts", None), Some(Level::System), "e2e is an alias of system");
        assert_eq!(r.level("web/a.ts", None), Some(Level::Component));
        assert_eq!(r.level("src/test/UserRepositoryTest.java", None), None, "no extension in the pattern");
        assert_eq!(r.level("x", Some("UserRepositoryTest")), Some(Level::Integration));
        assert_eq!(r.level("src/db/x.ts", None), Some(Level::Integration));
        assert_eq!(r.level("db/x.ts", None), Some(Level::Integration), "**/ matches no folder too");
        assert_eq!(r.purpose("sec/a.test.ts"), Some(Purpose::Security));
        assert!(r.ignored("test/fixtures/a.test.ts"));
        assert!(!r.ignored("test/a.test.ts"));
    }

    #[test]
    fn counts() {
        assert_eq!(count_tests("a.test.ts", "describe('x', () => {\n  it('a', () => {});\n  it.each([1])('b', () => {});\n  test.skip('c', () => {});\n});"), 3);
        assert_eq!(count_tests("A.java", "@Test void a(){}\n@ParameterizedTest void b(){}"), 2);
        assert_eq!(count_tests("a_test.go", "func TestA(t *testing.T) {}\nfunc BenchmarkB(b *testing.B) {}\nfunc helper() {}"), 2);
        assert_eq!(count_tests("test_a.py", "def test_a():\n    pass\nasync def test_b():\n    pass"), 2);
        assert_eq!(count_tests("lib.rs", "#[test]\nfn a(){}\n#[tokio::test]\nasync fn b(){}"), 2);
        assert_eq!(count_tests("a.feature", "Feature: x\n  Scenario: a\n  Scenario Outline: b"), 2);
    }

    #[test]
    fn inventory_classifies() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().to_str().unwrap();
        let files = [
            ("src/test/java/shop/CartTest.java", "@Test void a(){}\n@Test void b(){}\n@Test void c(){}"),
            ("src/test/java/shop/CheckoutApiTest.java", "@SpringBootTest\nclass X { @Test void a(){} }"),
            ("src/test/java/shop/CartControllerTest.java", "@WebMvcTest(CartController.class)\nclass X { @Test void a(){} }"),
            ("src/test/java/shop/OrderIT.java", "@Test void a(){}"),
            ("src/test/java/shop/OrderPactTest.java", "import au.com.dius.pact.consumer.junit5.PactTestFor;\n@Test void a(){}"),
            ("src/jmh/java/shop/PriceBenchmark.java", "@Benchmark public void a(){}"),
            ("web/playwright.config.ts", "export default { testDir: './specs' }"),
            ("web/specs/login.spec.ts", "import { test } from '@playwright/test';\ntest('login', async ({ page }) => {});"),
            ("web/specs/a11y.spec.ts", "import AxeBuilder from '@axe-core/playwright';\ntest('a11y', async () => {});"),
            ("web/src/cart.test.ts", "it('a', () => {})\nit('b', () => { expect(x).toMatchSnapshot() })"),
            ("web/src/Cart.test.tsx", "import { render } from '@testing-library/react';\nit('renders', () => {})"),
            ("web/src/browser.test.ts", "import { test } from '@playwright/test';\ntest('x', async () => {});"),
            ("web/src/api.test.ts", "import request from 'supertest';\nit('x', () => {});"),
            ("load/k6/checkout.js", "import http from 'k6/http';\nexport default function () {}"),
            ("src/test/java/shop/MentionTest.java", "// see @SpringBootTest docs\nString s = \"org.openqa.selenium\";\n@Test void a(){}"),
            ("tests/api.rs", "#[test]\nfn a(){}"),
            ("src/lib.rs", "#[cfg(test)]\nmod t { #[test] fn a(){} proptest! { } }"),
            ("src/main.rs", "fn main(){}"),
            ("test/fixtures/x.test.ts", "it('x')"),
        ];
        for (p, text) in files {
            let full = t.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        let index: Vec<String> = files.iter().map(|f| f.0.to_string()).collect();
        let rules = Rules::parse(r#"{"ignore":["**/fixtures/**"]}"#);
        let inv = inventory(root, &index, &rules);
        let get = |p: &str| inv.iter().find(|f| f.path == p).cloned();
        let level = |p: &str| get(p).map(|f| (f.level, f.tests));
        assert_eq!(level("src/test/java/shop/CartTest.java"), Some((Level::Unit, 3)));
        assert_eq!(level("src/test/java/shop/CheckoutApiTest.java"), Some((Level::Integration, 1)));
        assert_eq!(level("src/test/java/shop/CartControllerTest.java"), Some((Level::Component, 1)));
        assert_eq!(level("src/test/java/shop/OrderIT.java"), Some((Level::Integration, 1)));
        assert_eq!(level("web/specs/login.spec.ts"), Some((Level::System, 1)));
        assert_eq!(level("web/src/cart.test.ts"), Some((Level::Unit, 2)));
        assert_eq!(level("web/src/Cart.test.tsx"), Some((Level::Component, 1)));
        assert_eq!(level("web/src/browser.test.ts"), Some((Level::System, 1)));
        assert_eq!(level("web/src/api.test.ts"), Some((Level::Integration, 1)));
        assert_eq!(level("src/test/java/shop/MentionTest.java"), Some((Level::Unit, 1)), "mentions are no signals");
        assert_eq!(level("tests/api.rs"), Some((Level::Integration, 1)));
        assert_eq!(level("src/lib.rs"), Some((Level::Unit, 1)));
        assert_eq!(level("src/main.rs"), None);
        assert_eq!(level("test/fixtures/x.test.ts"), None);
        assert!(level("web/playwright.config.ts").is_none());

        assert_eq!(get("src/jmh/java/shop/PriceBenchmark.java").unwrap().purpose, Purpose::Performance);
        assert_eq!(get("load/k6/checkout.js").unwrap().purpose, Purpose::Performance);
        assert_eq!(get("web/specs/a11y.spec.ts").unwrap().purpose, Purpose::Usability);
        assert_eq!(get("web/src/cart.test.ts").unwrap().purpose, Purpose::Functional);
        assert_eq!(get("src/test/java/shop/OrderPactTest.java").unwrap().kinds, vec![Kind::Contract]);
        assert_eq!(get("web/src/cart.test.ts").unwrap().kinds, vec![Kind::Snapshot]);
        assert_eq!(get("src/lib.rs").unwrap().kinds, vec![Kind::Property]);

        let c = Classifier::new(&rules, &inv);
        assert_eq!(c.level("target/surefire-reports/TEST-shop.CheckoutApiTest.xml", &["shop.CheckoutApiTest", "shop.CheckoutApiTest"]), Level::Integration);
        assert_eq!(c.level("target/surefire-reports/TEST-shop.CartTest.xml", &["shop.CartTest"]), Level::Unit);
        assert_eq!(c.level("web/test-results/junit.xml", &["specs/login.spec.ts"]), Level::System);
        assert_eq!(c.level("target/failsafe-reports/TEST-shop.Unknown.xml", &["shop.Unknown"]), Level::Integration);

        let p = summarize(vec![], &inv, false);
        assert!(!p.hints.contains(&Hint::OnlyFunctional));
        assert_eq!(p.matrix.len(), 20);
        assert!(p.matrix.iter().any(|c| c.level == Level::System && c.purpose == Purpose::Usability && c.tests == 1));
    }

    #[test]
    fn shapes() {
        assert_eq!(shape(0, 0, 0), Shape::Empty);
        assert_eq!(shape(100, 20, 5), Shape::Pyramid);
        assert_eq!(shape(100, 0, 0), Shape::UnitOnly);
        assert_eq!(shape(100, 2, 30), Shape::Hourglass);
        assert_eq!(shape(20, 60, 5), Shape::Trophy);
        assert_eq!(shape(5, 10, 40), Shape::IceCreamCone);
        let files = vec![TestFile { path: "a".into(), level: Level::Unit, purpose: Purpose::Functional, kinds: vec![], tests: 50, reason: String::new() }];
        let p = summarize(
            vec![
                LevelStats { level: Level::Unit, tests: 50, reported: 50, failed: 2, ..Default::default() },
                LevelStats { level: Level::System, tests: 5, ..Default::default() },
            ],
            &files,
            false,
        );
        assert_eq!(p.shape, Shape::Hourglass);
        assert_eq!(p.levels.len(), 4);
        assert!(p.hints.contains(&Hint::NoIntegration));
        assert!(p.hints.contains(&Hint::OnlyFunctional));
        assert!(p.hints.contains(&Hint::Failing { level: Level::Unit, count: 2 }));
        assert!(p.hints.contains(&Hint::NotRun { level: Level::System }));
    }
}
