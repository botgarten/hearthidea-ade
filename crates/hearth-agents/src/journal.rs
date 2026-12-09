//! The structured history of an agent session ("Overview"): steps, decisions with their
//! reasons and open questions as a tree. Lines come from `hearth-journal` inside the sandbox,
//! so everything read is bounded and sanitized. Later lines with the same id update earlier ones.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JournalKind {
    Step,
    Decision,
    Question,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum JournalStatus {
    Planned,
    Running,
    Done,
    Blocked,
    Open,
    Answered,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Revocation {
    pub reason: String,
    pub replaced_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalNode {
    pub id: String,
    pub kind: JournalKind,
    pub parent: Option<String>,
    pub title: String,
    pub status: JournalStatus,
    pub why: Option<String>,
    pub rejected: Vec<String>,
    pub answer: Option<String>,
    pub revoked: Option<Revocation>,
    pub order: usize,
}

/// A node with its children, as the UI renders the tree.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalTree {
    #[serde(flatten)]
    pub node: JournalNode,
    pub path: String,
    pub open_below: usize,
    pub children: Vec<JournalTree>,
}

pub const MAX_TEXT: usize = 600;
pub const MAX_NODES: usize = 2000;
pub const MAX_REJECTED: usize = 8;

static ID: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,47}$").unwrap());

pub fn valid_id(id: &str) -> bool {
    ID.is_match(id)
}

fn clean(v: Option<&Value>) -> Option<String> {
    hearth_core::text::clean_spaced(v.and_then(Value::as_str), MAX_TEXT)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Journal {
    nodes: HashMap<String, JournalNode>,
    next_order: usize,
}

impl Journal {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, id: &str) -> Option<&JournalNode> {
        self.nodes.get(id)
    }

    fn effective_parent(&self, node: &JournalNode) -> Option<String> {
        let parent = node.parent.as_ref()?;
        if *parent == node.id || !self.nodes.contains_key(parent) {
            return None;
        }
        let mut seen: HashSet<&str> = HashSet::from([node.id.as_str()]);
        let mut current = Some(parent.as_str());
        while let Some(c) = current {
            if !seen.insert(c) {
                return None;
            }
            current = self.nodes.get(c).and_then(|n| n.parent.as_deref());
        }
        Some(parent.clone())
    }

    pub fn children(&self, parent: Option<&str>) -> Vec<&JournalNode> {
        let mut v: Vec<&JournalNode> =
            self.nodes.values().filter(|n| self.effective_parent(n).as_deref() == parent).collect();
        v.sort_by_key(|n| n.order);
        v
    }

    pub fn path(&self, id: &str) -> String {
        let mut parts = vec![];
        let mut seen = HashSet::new();
        let mut current = Some(id.to_string());
        while let Some(c) = current {
            if !seen.insert(c.clone()) {
                break;
            }
            let Some(n) = self.nodes.get(&c) else { break };
            parts.push(c.clone());
            current = self.effective_parent(n);
        }
        parts.reverse();
        parts.join(".")
    }

    pub fn open_count(&self, id: &str) -> usize {
        self.children(Some(id))
            .iter()
            .map(|c| usize::from(c.status == JournalStatus::Open && c.revoked.is_none()) + self.open_count(&c.id))
            .sum()
    }

    /// The step currently being worked on: the deepest running step.
    pub fn current_id(&self) -> Option<String> {
        fn deepest(j: &Journal, parent: Option<&str>) -> Option<String> {
            for n in j.children(parent).into_iter().rev().filter(|n| n.revoked.is_none()) {
                if let Some(inner) = deepest(j, Some(&n.id)) {
                    return Some(inner);
                }
                if n.kind == JournalKind::Step && n.status == JournalStatus::Running {
                    return Some(n.id.clone());
                }
            }
            None
        }
        deepest(self, None)
    }

    pub fn tree(&self) -> Vec<JournalTree> {
        fn build(j: &Journal, parent: Option<&str>, depth: usize) -> Vec<JournalTree> {
            if depth > 64 {
                return vec![];
            }
            j.children(parent)
                .into_iter()
                .map(|n| JournalTree {
                    node: n.clone(),
                    path: j.path(&n.id),
                    open_below: j.open_count(&n.id),
                    children: build(j, Some(&n.id), depth + 1),
                })
                .collect()
        }
        build(self, None, 0)
    }

    fn allowed(status: JournalStatus, kind: JournalKind) -> bool {
        use JournalStatus::*;
        match kind {
            JournalKind::Step => matches!(status, Planned | Running | Done | Blocked),
            JournalKind::Question => matches!(status, Open | Answered),
            JournalKind::Decision => status == Done,
        }
    }

    /// Applies one decoded journal line; returns false when it was ignored.
    pub fn apply(&mut self, line: &Value) -> bool {
        let Some(t) = line.get("t").and_then(Value::as_str) else { return false };
        if t == "revoke" {
            return self.apply_revoke(line);
        }
        let kind = match t {
            "step" => JournalKind::Step,
            "decision" => JournalKind::Decision,
            "question" => JournalKind::Question,
            _ => return false,
        };
        let Some(id) = line.get("id").and_then(Value::as_str).filter(|i| valid_id(i)) else { return false };
        let existing = self.nodes.get(id).cloned();
        if existing.is_none() && self.nodes.len() >= MAX_NODES {
            return false;
        }
        let mut node = existing.clone().unwrap_or(JournalNode {
            id: id.into(),
            kind,
            parent: None,
            title: id.into(),
            status: if kind == JournalKind::Question { JournalStatus::Open } else { JournalStatus::Planned },
            why: None,
            rejected: vec![],
            answer: None,
            revoked: None,
            order: self.next_order,
        });
        if existing.is_none() {
            self.next_order += 1;
        }
        if let Some(p) = line.get("parent").and_then(Value::as_str) {
            node.parent = valid_id(p).then(|| p.to_string());
        }
        if let Some(title) = clean(line.get("title")) {
            node.title = title;
        }
        if let Some(raw) = line.get("status").and_then(Value::as_str) {
            let status = match raw {
                "planned" => Some(JournalStatus::Planned),
                "running" => Some(JournalStatus::Running),
                "done" => Some(JournalStatus::Done),
                "blocked" => Some(JournalStatus::Blocked),
                "open" => Some(JournalStatus::Open),
                "answered" => Some(JournalStatus::Answered),
                _ => None,
            };
            if let Some(s) = status.filter(|s| Self::allowed(*s, node.kind)) {
                node.status = s;
            }
        }
        if let Some(why) = clean(line.get("why")) {
            node.why = Some(why);
        }
        if let Some(list) = line.get("rejected").and_then(Value::as_array) {
            node.rejected = list.iter().take(MAX_REJECTED).filter_map(|v| clean(Some(v))).collect();
        }
        if let Some(answer) = clean(line.get("answer")) {
            node.answer = Some(answer);
            if node.kind == JournalKind::Question {
                node.status = JournalStatus::Answered;
            }
        }
        self.nodes.insert(id.into(), node);
        true
    }

    fn apply_revoke(&mut self, line: &Value) -> bool {
        let Some(target) = line.get("target").and_then(Value::as_str) else { return false };
        let Some(node) = self.nodes.get_mut(target) else { return false };
        let replaced = line
            .get("replacedBy")
            .and_then(Value::as_str)
            .filter(|r| valid_id(r) && *r != target)
            .map(String::from);
        node.revoked = Some(Revocation { reason: clean(line.get("reason")).unwrap_or_default(), replaced_by: replaced });
        true
    }

    /// Instruction typed into the agent's prompt when the user revokes a node.
    pub fn revoke_prompt(&self, id: &str, reason: &str) -> String {
        let Some(n) = self.nodes.get(id) else { return String::new() };
        let kind = match n.kind {
            JournalKind::Step => "step",
            JournalKind::Decision => "decision",
            JournalKind::Question => "question",
        };
        let mut t = format!("I am revoking {kind} {id} (\"{}\").", n.title);
        if let Some(r) = hearth_core::text::clean_spaced(Some(reason), MAX_TEXT) {
            t.push_str(&format!(" Reason: {r}."));
        }
        t.push_str(" Undo or adjust the work that depended on it, then record the replacement with hearth-journal.");
        t
    }
}

/// Reads a JSON-lines file written by the sandbox incrementally: complete lines only, at most
/// 1 MiB per poll, an oversized line is skipped.
#[derive(Debug, Default, Clone)]
pub struct LineReader {
    offset: u64,
}

pub const MAX_CHUNK: usize = 1 << 20;

impl LineReader {
    pub fn at_end(path: &Path) -> Self {
        Self { offset: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) }
    }

    pub fn poll(&mut self, path: &Path) -> Vec<Value> {
        let Ok(mut f) = std::fs::File::open(path) else { return vec![] };
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return vec![];
        }
        let mut buf = vec![0u8; MAX_CHUNK];
        let mut read = 0;
        while read < MAX_CHUNK {
            match f.read(&mut buf[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(_) => break,
            }
        }
        buf.truncate(read);
        if buf.is_empty() {
            return vec![];
        }
        let Some(last_nl) = buf.iter().rposition(|b| *b == b'\n') else {
            if buf.len() >= MAX_CHUNK {
                self.offset += buf.len() as u64;
            }
            return vec![];
        };
        self.offset += (last_nl + 1) as u64;
        buf[..=last_nl]
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .filter_map(|l| serde_json::from_slice(l).ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_tree_and_updates() {
        let mut j = Journal::default();
        j.apply(&json!({"t":"step","id":"s1","title":"Plan","status":"running"}));
        j.apply(&json!({"t":"decision","id":"d1","parent":"s1","title":"Use X","why":"fast","rejected":["Y"]}));
        j.apply(&json!({"t":"question","id":"q1","parent":"s1","title":"Which DB?"}));
        j.apply(&json!({"t":"step","id":"s1","status":"bogus"}));
        assert_eq!(j.node("s1").unwrap().status, JournalStatus::Running);
        assert_eq!(j.path("d1"), "s1.d1");
        assert_eq!(j.open_count("s1"), 1);
        assert_eq!(j.current_id().as_deref(), Some("s1"));
        assert_eq!(j.tree()[0].children.len(), 2);
    }

    #[test]
    fn cycles_become_roots() {
        let mut j = Journal::default();
        j.apply(&json!({"t":"step","id":"a","parent":"b"}));
        j.apply(&json!({"t":"step","id":"b","parent":"a"}));
        assert_eq!(j.children(None).len(), 2);
    }

    #[test]
    fn revoke() {
        let mut j = Journal::default();
        j.apply(&json!({"t":"decision","id":"d1","title":"Use X"}));
        assert!(j.apply(&json!({"t":"revoke","target":"d1","reason":"no\u{202E}pe"})));
        assert_eq!(j.node("d1").unwrap().revoked.as_ref().unwrap().reason, "nope");
        assert!(j.revoke_prompt("d1", "slow").contains("Reason: slow."));
    }

    #[test]
    fn line_reader_reads_complete_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("e.jsonl");
        std::fs::write(&p, "{\"a\":1}\n{\"b\":").unwrap();
        let mut r = LineReader::default();
        assert_eq!(r.poll(&p).len(), 1);
        std::fs::write(&p, "{\"a\":1}\n{\"b\":2}\n").unwrap();
        assert_eq!(r.poll(&p), vec![json!({"b":2})]);
    }
}
