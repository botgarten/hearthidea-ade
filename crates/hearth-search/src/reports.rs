//! Test results and coverage from report files: JUnit XML, JaCoCo, Cobertura, LCOV, Go cover;
//! each test placed on its level of the test pyramid (`pyramid`).

use crate::pyramid::{self, Level};
use quick_xml::events::Event;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Passed,
    Failed,
    Error,
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCase {
    pub id: String,
    pub suite: String,
    pub class_name: String,
    pub name: String,
    pub time: f64,
    pub outcome: Outcome,
    pub message: Option<String>,
    pub details: Option<String>,
    pub level: Level,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuite {
    pub id: String,
    pub name: String,
    pub file: String,
    pub cases: Vec<TestCase>,
    pub failed: usize,
    pub level: Level,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub source: String,
    pub covered: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestReport {
    pub suites: Vec<TestSuite>,
    pub coverage: Vec<Coverage>,
    /// Newest report file (ms since 1970).
    pub newest: Option<u64>,
    /// Test sources and their level.
    pub files: Vec<pyramid::TestFile>,
    pub pyramid: Option<pyramid::Pyramid>,
}

fn looks_like_junit(name: &str, rel: &str) -> bool {
    name.starts_with("test-")
        || name.starts_with("junit")
        || ["surefire-reports", "failsafe-reports", "test-results", "test-reports", "junit"].iter().any(|d| rel.contains(d))
}

pub fn scan(root: &str, index: &[String]) -> TestReport {
    let mut r = TestReport::default();
    let mut seen = 0;
    // Report folders are usually gitignored, so walk them directly too.
    let mut paths: Vec<String> = index.to_vec();
    for dir in ["target", "build", "coverage", "test-results", "reports", "playwright-report", "cypress/results"] {
        let base = Path::new(root).join(dir);
        if base.is_dir() {
            for e in ignore::WalkBuilder::new(&base).standard_filters(false).max_depth(Some(6)).build().flatten() {
                if e.file_type().is_some_and(|t| t.is_file()) {
                    if let Ok(rel) = e.path().strip_prefix(root) {
                        let rel = rel.to_string_lossy();
                        paths.push(if cfg!(windows) { rel.replace('\\', "/") } else { rel.into_owned() });
                    }
                }
            }
        }
    }
    paths.sort();
    paths.dedup();
    for rel in paths {
        if seen >= 2000 {
            break;
        }
        let lower = Path::new(&rel).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let full = Path::new(root).join(&rel);
        let mut matched = false;
        if lower.ends_with(".xml") {
            if lower == "jacoco.xml" || (lower.starts_with("jacoco") && rel.contains("jacoco")) {
                if let Some(c) = jacoco(&full, &rel) {
                    r.coverage.push(c);
                    matched = true;
                }
            } else if lower == "coverage.xml" || lower == "cobertura.xml" || lower.ends_with("cobertura-coverage.xml") {
                if let Some(c) = cobertura(&full, &rel) {
                    r.coverage.push(c);
                    matched = true;
                }
            } else if looks_like_junit(&lower, &rel) {
                let s = junit(&full, &rel);
                matched = !s.is_empty();
                r.suites.extend(s);
            }
        } else if lower == "lcov.info" {
            if let Some(c) = lcov(&full, &rel) {
                r.coverage.push(c);
                matched = true;
            }
        } else if lower == "coverage.out" || lower == "cover.out" || lower.ends_with(".coverprofile") {
            if let Some(c) = go_cover(&full, &rel) {
                r.coverage.push(c);
                matched = true;
            }
        }
        if matched {
            seen += 1;
            if let Ok(m) = std::fs::metadata(&full).and_then(|m| m.modified()) {
                let ms = m.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                r.newest = Some(r.newest.map_or(ms, |n| n.max(ms)));
            }
        }
    }
    classify(root, index, &mut r);
    r.suites.sort_by(|a, b| ((a.failed == 0), &a.name).cmp(&((b.failed == 0), &b.name)));
    r
}

/// Levels for reported tests and the pyramid from sources and reports.
fn classify(root: &str, index: &[String], r: &mut TestReport) {
    let rules = pyramid::Rules::load(root);
    let files = pyramid::inventory(root, index, &rules);
    let c = pyramid::Classifier::new(&rules, &files);
    for s in &mut r.suites {
        let mut votes = [0usize; 4];
        for case in &mut s.cases {
            case.level = c.level(&s.file, &[&s.name, &case.class_name]);
            votes[case.level as usize] += 1;
        }
        s.level = Level::ALL[(0..4).max_by_key(|i| (votes[*i], *i)).unwrap_or(0)];
    }
    let mut levels: Vec<pyramid::LevelStats> = Level::ALL.iter().map(|l| pyramid::LevelStats { level: *l, ..Default::default() }).collect();
    for f in &files {
        let s = &mut levels[f.level as usize];
        s.files += 1;
        s.tests += f.tests;
    }
    for case in r.suites.iter().flat_map(|s| &s.cases) {
        let s = &mut levels[case.level as usize];
        s.reported += 1;
        s.time += case.time;
        match case.outcome {
            Outcome::Failed | Outcome::Error => s.failed += 1,
            Outcome::Skipped => s.skipped += 1,
            Outcome::Passed => {}
        }
    }
    r.pyramid = Some(pyramid::summarize(levels, &files, std::path::Path::new(root).join(".hearth/tests.json").is_file()));
    r.files = files;
}

fn attrs(e: &quick_xml::events::BytesStart) -> HashMap<String, String> {
    e.attributes()
        .flatten()
        .map(|a| (a.key.as_ref().to_string(), a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default()))
        .collect()
}

pub fn junit(path: &Path, file: &str) -> Vec<TestSuite> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    parse_junit(&text, file)
}

pub fn parse_junit(text: &str, file: &str) -> Vec<TestSuite> {
    let mut reader = quick_xml::Reader::from_str(text);
    let mut suites: Vec<TestSuite> = vec![];
    let mut stack: Vec<TestSuite> = vec![];
    let mut current: Option<HashMap<String, String>> = None;
    let (mut outcome, mut message, mut body, mut counter) = (Outcome::Passed, None::<String>, String::new(), 0);
    let fname = Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let finish_case = |stack: &mut Vec<TestSuite>, a: HashMap<String, String>, outcome: Outcome, message: Option<String>, body: &str| {
        if stack.is_empty() {
            stack.push(TestSuite { id: format!("{file}#0"), name: fname.clone(), file: file.into(), cases: vec![], failed: 0, level: Level::Unit });
        }
        let s = stack.last_mut().unwrap();
        let details = matches!(outcome, Outcome::Failed | Outcome::Error).then(|| body.trim().to_string()).filter(|d| !d.is_empty());
        if matches!(outcome, Outcome::Failed | Outcome::Error) {
            s.failed += 1;
        }
        s.cases.push(TestCase {
            id: format!("{}#{}", s.id, s.cases.len()),
            suite: s.name.clone(),
            class_name: a.get("classname").cloned().unwrap_or_else(|| s.name.clone()),
            name: a.get("name").cloned().unwrap_or_else(|| "?".into()),
            time: a.get("time").and_then(|t| t.parse().ok()).unwrap_or(0.0),
            outcome,
            message,
            details,
            level: Level::Unit,
        });
    };
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "testsuite" => {
                counter += 1;
                let a = attrs(&e);
                stack.push(TestSuite {
                    id: format!("{file}#{counter}"),
                    name: a.get("name").cloned().unwrap_or_else(|| fname.clone()),
                    file: file.into(),
                    cases: vec![],
                    failed: 0,
                    level: Level::Unit,
                });
            }
            Ok(Event::Start(e)) if e.name().as_ref() == "testcase" => {
                current = Some(attrs(&e));
                outcome = Outcome::Passed;
                message = None;
                body.clear();
            }
            Ok(Event::Empty(e)) if e.name().as_ref() == "testcase" => {
                finish_case(&mut stack, attrs(&e), Outcome::Passed, None, "");
            }
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if matches!(e.name().as_ref(), "failure" | "error") => {
                let a = attrs(&e);
                outcome = if e.name().as_ref() == "failure" { Outcome::Failed } else { Outcome::Error };
                message = a.get("message").or(a.get("type")).cloned();
                body.clear();
            }
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if matches!(e.name().as_ref(), "skipped" | "ignored" | "disabled") => {
                outcome = Outcome::Skipped;
                message = attrs(&e).get("message").cloned();
            }
            Ok(Event::Text(t)) => body.push_str(&t.xml10_content()),
            Ok(Event::GeneralRef(r)) => body.push_str(&quick_xml::escape::unescape(&format!("&{};", &*r)).map(|s| s.into_owned()).unwrap_or_default()),
            Ok(Event::CData(t)) => body.push_str(&t),
            Ok(Event::End(e)) if e.name().as_ref() == "testcase" => {
                if let Some(a) = current.take() {
                    finish_case(&mut stack, a, outcome, message.take(), &body);
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == "testsuite" => {
                if let Some(s) = stack.pop() {
                    suites.push(s);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    suites.extend(stack);
    suites.into_iter().filter(|s| !s.cases.is_empty()).collect()
}

fn jacoco(path: &Path, label: &str) -> Option<Coverage> {
    let xml = std::fs::read_to_string(path).ok()?;
    let re = regex::Regex::new(r#"<counter type="LINE" missed="(\d+)" covered="(\d+)"/>"#).ok()?;
    let c = re.captures_iter(&xml).last()?;
    let (missed, covered): (u64, u64) = (c[1].parse().ok()?, c[2].parse().ok()?);
    Some(Coverage { source: label.into(), covered, total: missed + covered })
}

fn cobertura(path: &Path, label: &str) -> Option<Coverage> {
    let xml = std::fs::read_to_string(path).ok()?;
    let start = xml.find("<coverage ")?;
    let tag = &xml[start..start + xml[start..].find('>')?];
    let attr = |n: &str| regex::Regex::new(&format!(r#"{n}="(\d+)""#)).ok()?.captures(tag)?[1].parse::<u64>().ok();
    Some(Coverage { source: label.into(), covered: attr("lines-covered")?, total: attr("lines-valid")? })
}

fn lcov(path: &Path, label: &str) -> Option<Coverage> {
    let text = std::fs::read_to_string(path).ok()?;
    let (mut found, mut hit) = (0u64, 0u64);
    for l in text.lines() {
        if let Some(v) = l.strip_prefix("LF:") {
            found += v.trim().parse::<u64>().unwrap_or(0);
        }
        if let Some(v) = l.strip_prefix("LH:") {
            hit += v.trim().parse::<u64>().unwrap_or(0);
        }
    }
    (found > 0).then(|| Coverage { source: label.into(), covered: hit, total: found })
}

fn go_cover(path: &Path, label: &str) -> Option<Coverage> {
    let text = std::fs::read_to_string(path).ok()?;
    if !text.starts_with("mode:") {
        return None;
    }
    let mut blocks: HashMap<&str, (u64, bool)> = HashMap::new();
    for l in text.lines().skip(1) {
        let f: Vec<&str> = l.split(' ').collect();
        if f.len() != 3 {
            continue;
        }
        let (Ok(n), Ok(c)) = (f[1].parse::<u64>(), f[2].parse::<u64>()) else { continue };
        let prev = blocks.get(f[0]).map(|p| p.1).unwrap_or(false);
        blocks.insert(f[0], (n, prev || c > 0));
    }
    let total: u64 = blocks.values().map(|b| b.0).sum();
    let covered: u64 = blocks.values().filter(|b| b.1).map(|b| b.0).sum();
    (total > 0).then(|| Coverage { source: label.into(), covered, total })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_junit() {
        let xml = r#"<testsuites><testsuite name="S"><testcase classname="C" name="a" time="0.1"/><testcase name="b"><failure message="boom">trace</failure></testcase><testcase name="c"><skipped/></testcase></testsuite></testsuites>"#;
        let s = parse_junit(xml, "target/surefire-reports/TEST-S.xml");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].cases.len(), 3);
        assert_eq!(s[0].failed, 1);
        assert_eq!(s[0].cases[1].message.as_deref(), Some("boom"));
        assert_eq!(s[0].cases[1].details.as_deref(), Some("trace"));
        assert_eq!(s[0].cases[2].outcome, Outcome::Skipped);
    }
}
