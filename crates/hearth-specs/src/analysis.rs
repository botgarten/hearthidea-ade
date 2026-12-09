//! Reads the spec documents the way a reviewer would: requirements, EARS criteria, open
//! questions, design coverage and which criterion is covered by which task.

use crate::library::{Spec, SpecKind, SpecPhase};
use crate::tasks::SpecTask;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecCriterion {
    pub id: String,
    pub text: String,
    pub ears: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecRequirement {
    pub id: String,
    pub title: String,
    pub has_story: bool,
    pub criteria: Vec<SpecCriterion>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementsDoc {
    pub requirements: Vec<SpecRequirement>,
    pub open_questions: Vec<String>,
}

impl RequirementsDoc {
    pub fn criteria(&self) -> Vec<&SpecCriterion> {
        self.requirements.iter().flat_map(|r| r.criteria.iter()).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceState {
    Uncovered,
    Planned,
    Partial,
    Done,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecTrace {
    pub criterion: SpecCriterion,
    pub tasks: Vec<String>,
    pub state: TraceState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Issue,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecFinding {
    pub id: String,
    pub severity: Severity,
    pub phase: SpecPhase,
    pub message: String,
    /// What the agent is asked to do; None when only the user can act.
    pub fix: Option<String>,
    pub answer_questions: bool,
}

static REQ_HEADING: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^#{2,4}\s+(?:Requirement|Anforderung|Requisito|Exigence)\s+(\d+)\s*[:.–-]?\s*(.*)$").unwrap()
});
static NUM_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"^#{3,4}\s+(\d+)[.)]\s+(.+)$").unwrap());
static NUM_ITEM: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\s*(\d+)[.)]\s+(.+)$").unwrap());
static ANY_HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"^#{1,6}\s+(.*)$").unwrap());
static SHALL: Lazy<Regex> = Lazy::new(|| Regex::new(r"\bSHALL\b").unwrap());

pub fn requirements(markdown: &str) -> RequirementsDoc {
    let mut doc = RequirementsDoc::default();
    let mut current: Option<SpecRequirement> = None;
    let (mut questions, mut fence) = (false, false);
    for raw in markdown.split('\n') {
        let line = raw.replace('\r', "");
        if line.trim().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if let Some(m) = REQ_HEADING.captures(&line).or_else(|| NUM_HEADING.captures(&line)) {
            doc.requirements.extend(current.take());
            questions = false;
            current = Some(SpecRequirement { id: m[1].into(), title: m[2].trim().into(), has_story: false, criteria: vec![] });
            continue;
        }
        if let Some(h) = ANY_HEADING.captures(&line) {
            let t = h[1].to_lowercase();
            if t.contains("open question") || t.contains("offene frage") {
                doc.requirements.extend(current.take());
                questions = true;
                continue;
            }
            if line.starts_with("## ") || line.starts_with("# ") {
                doc.requirements.extend(current.take());
                questions = false;
            }
            continue;
        }
        let trimmed = line.trim();
        if questions {
            let mut q = trimmed.to_string();
            if let Some(m) = NUM_ITEM.captures(&q.clone()) {
                q = m[2].into();
            }
            for p in ["- ", "* ", "+ "] {
                if let Some(r) = q.strip_prefix(p) {
                    q = r.into();
                }
            }
            let plain = q.trim_matches(|c| c == ' ' || c == '_' || c == '*').to_string();
            let low = plain.to_lowercase();
            let none = ["none", "keine", "n/a", "-", "—", "none.", "keine."];
            if !plain.is_empty() && !none.contains(&low.as_str()) && !low.starts_with("none ") && !low.starts_with("keine ") {
                doc.open_questions.push(plain);
            }
            continue;
        }
        let Some(req) = current.as_mut() else { continue };
        let lower = trimmed.to_lowercase();
        if lower.contains("as a ") || lower.contains("as an ") || (lower.contains("als ") && (lower.contains("möchte") || lower.contains("will"))) {
            req.has_story = true;
        }
        if !line.starts_with(' ') && !line.starts_with('\t') {
            if let Some(m) = NUM_ITEM.captures(&line) {
                let text = m[2].replace("**", "");
                let ears = SHALL.is_match(&text);
                req.criteria.push(SpecCriterion { id: format!("{}.{}", req.id, &m[1]), text, ears });
            }
        }
    }
    doc.requirements.extend(current.take());
    doc
}

pub fn trace(doc: &RequirementsDoc, tasks: &[SpecTask]) -> Vec<SpecTrace> {
    doc.criteria()
        .into_iter()
        .map(|c| {
            let req = c.id.split('.').next().unwrap_or("");
            let covering: Vec<&SpecTask> =
                tasks.iter().filter(|t| t.requirements.iter().any(|r| *r == c.id || r == req)).collect();
            let done = covering.iter().filter(|t| t.done).count();
            let state = if covering.is_empty() {
                TraceState::Uncovered
            } else if done == covering.len() {
                TraceState::Done
            } else if done > 0 {
                TraceState::Partial
            } else {
                TraceState::Planned
            };
            SpecTrace { criterion: c.clone(), tasks: covering.iter().map(|t| t.id.clone()).collect(), state }
        })
        .collect()
}

pub const DESIGN_TOPICS: [(&str, &[&str]); 6] = [
    ("Overview", &["overview", "übersicht", "summary", "zusammenfassung"]),
    ("Architecture", &["architecture", "architektur"]),
    ("Components and interfaces", &["component", "komponente", "interface", "schnittstelle"]),
    ("Data models", &["data", "daten", "model", "modell"]),
    ("Error handling", &["error", "fehler"]),
    ("Testing strategy", &["test"]),
];

pub fn missing_design_topics(markdown: &str) -> Vec<String> {
    let headings: Vec<String> = markdown.split('\n').filter(|l| l.starts_with('#')).map(|l| l.to_lowercase()).collect();
    DESIGN_TOPICS
        .iter()
        .filter(|(_, words)| !headings.iter().any(|h| words.iter().any(|w| h.contains(w))))
        .map(|(t, _)| t.to_string())
        .collect()
}

fn list(ids: &[String], max: usize) -> String {
    let mut s = ids.iter().take(max).cloned().collect::<Vec<_>>().join(", ");
    if ids.len() > max {
        s.push_str(" …");
    }
    s
}

pub fn findings(spec: &Spec) -> Vec<SpecFinding> {
    let mut out = vec![];
    let mut push = |id: &str, severity, phase, message: String, fix: Option<String>, answer: bool| {
        out.push(SpecFinding { id: id.into(), severity, phase, message, fix, answer_questions: answer })
    };
    let doc = spec.documents.get(&SpecPhase::Requirements).map(|t| requirements(t)).unwrap_or_default();
    use SpecPhase::*;
    use Severity::*;
    if spec.documents.get(&Requirements).is_some_and(|t| !t.is_empty()) {
        if doc.requirements.is_empty() {
            push("req-none", Issue, Requirements, "No requirements found (### Requirement N).".into(),
                Some("There are no `### Requirement N` sections; restructure the document accordingly.".into()), false);
        }
        let missing: Vec<String> = doc.requirements.iter().filter(|r| r.criteria.is_empty()).map(|r| r.id.clone()).collect();
        if !missing.is_empty() {
            let l = missing.join(", ");
            push("req-nocriteria", Issue, Requirements, format!("Requirements without acceptance criteria: {l}"),
                Some(format!("Requirements {l} have no numbered acceptance criteria; add testable EARS criteria.")), false);
        }
        let not_ears: Vec<String> = doc.criteria().iter().filter(|c| !c.ears).map(|c| c.id.clone()).collect();
        if !not_ears.is_empty() {
            push("req-ears", Issue, Requirements, format!("Not testable (no EARS “SHALL”): {}", list(&not_ears, 8)),
                Some(format!("Acceptance criteria {} are not in EARS form; rewrite them as WHEN/IF/WHILE … THEN the system SHALL …", not_ears.join(", "))), false);
        }
        if spec.record.kind == SpecKind::Feature {
            let no_story: Vec<String> = doc.requirements.iter().filter(|r| !r.has_story).map(|r| r.id.clone()).collect();
            if !no_story.is_empty() && !doc.requirements.is_empty() {
                let l = no_story.join(", ");
                push("req-story", Hint, Requirements, format!("Without a user story: {l}"),
                    Some(format!("Requirements {l} lack a user story (As a …, I want …, so that …); add one.")), false);
            }
        }
        if !doc.open_questions.is_empty() {
            push("req-questions", Issue, Requirements,
                format!("{} open questions: answer them before you approve.", doc.open_questions.len()), None, true);
        }
    }
    if let Some(text) = spec.documents.get(&Design).filter(|t| !t.is_empty()) {
        let missing = missing_design_topics(text);
        if !missing.is_empty() {
            let l = missing.join(", ");
            push("design-topics", Hint, Design, format!("Not covered: {l}"),
                Some(format!("The design has no section on: {l}. Add them where they apply.")), false);
        }
        let left: Vec<String> = doc
            .requirements
            .iter()
            .filter(|r| {
                let re = Regex::new(&format!(r"(?i)(requirement|anforderung|req\.?|r)\s*{}\b", regex::escape(&r.id))).unwrap();
                !(re.is_match(text) || r.criteria.iter().any(|c| text.contains(&c.id)))
            })
            .map(|r| r.id.clone())
            .collect();
        if doc.requirements.len() > 1 && !left.is_empty() {
            let l = left.join(", ");
            push("design-trace", Hint, Design, format!("Requirements the design doesn’t mention: {l}"),
                Some(format!("The design doesn't say how requirements {l} are met; add that.")), false);
        }
    }
    if spec.documents.get(&Tasks).is_some_and(|t| !t.is_empty()) {
        let tasks = spec.tasks();
        if tasks.is_empty() {
            push("tasks-none", Issue, Tasks, "No checkbox tasks found (- [ ] 1. …).".into(),
                Some("The task list has no `- [ ] 1. …` checkbox items; rewrite it in that format.".into()), false);
        }
        let uncovered: Vec<String> =
            trace(&doc, &tasks).into_iter().filter(|t| t.state == TraceState::Uncovered).map(|t| t.criterion.id).collect();
        if !uncovered.is_empty() {
            push("tasks-uncovered", Issue, Tasks, format!("Criteria no task covers: {}", list(&uncovered, 8)),
                Some(format!("No task covers acceptance criteria {}; add tasks (with _Requirements:_ references) for them.", uncovered.join(", "))), false);
        }
        let known: BTreeSet<String> =
            doc.criteria().iter().map(|c| c.id.clone()).chain(doc.requirements.iter().map(|r| r.id.clone())).collect();
        let unknown: Vec<String> = tasks
            .iter()
            .flat_map(|t| t.requirements.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|r| !known.contains(r))
            .collect();
        if !unknown.is_empty() && !doc.requirements.is_empty() {
            let l = unknown.join(", ");
            push("tasks-unknown", Issue, Tasks, format!("Tasks name criteria that don’t exist: {l}"),
                Some(format!("Tasks reference {l}, which are not in requirements.md; correct the references.")), false);
        }
        let unlinked: Vec<String> = tasks
            .iter()
            .filter(|t| t.requirements.is_empty() && !tasks.iter().any(|o| o.depth > t.depth && o.id.starts_with(&format!("{}.", t.id))))
            .map(|t| t.id.clone())
            .collect();
        if !unlinked.is_empty() && !doc.requirements.is_empty() {
            push("tasks-unlinked", Hint, Tasks, format!("Tasks without a requirement: {}", list(&unlinked, 8)),
                Some(format!("Tasks {} have no `_Requirements:_` line; add the criteria they serve.", unlinked.join(", "))), false);
        }
    }
    out
}

pub fn checklist(phase: SpecPhase, kind: SpecKind) -> Vec<String> {
    let v: &[&str] = match (phase, kind) {
        (SpecPhase::Requirements, SpecKind::Feature) => &[
            "The stories describe what I actually want",
            "Edge cases and errors are covered",
            "Every criterion can be tested",
            "Nothing is missing and nothing is too much",
        ],
        (SpecPhase::Requirements, SpecKind::Bugfix) => &[
            "Current and expected behaviour are right",
            "The steps reproduce the bug",
            "A regression criterion protects the fix",
        ],
        (SpecPhase::Requirements, SpecKind::Refactor) => &[
            "The goals are the right ones",
            "What must not change is stated",
            "It says how unchanged behaviour is verified",
        ],
        (SpecPhase::Design, _) => &[
            "The approach fits the existing architecture",
            "Interfaces and data models make sense",
            "Errors and edge cases are handled",
            "The testing strategy is enough",
        ],
        (SpecPhase::Tasks, _) => &[
            "Steps are small and in a sensible order",
            "Tests are part of the plan",
            "Nothing outside the spec sneaks in",
        ],
    };
    v.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_requirements() {
        let md = "# Requirements: X\n### Requirement 1: Login\nAs a user, I want …\n1. WHEN a THEN the system SHALL b\n2. it works\n## Open questions\n- Which IdP?\n";
        let d = requirements(md);
        assert_eq!(d.requirements.len(), 1);
        assert!(d.requirements[0].has_story);
        assert_eq!(d.criteria().len(), 2);
        assert!(!d.criteria()[1].ears);
        assert_eq!(d.open_questions, vec!["Which IdP?"]);
    }
}
