use crate::tasks::{SpecTask, parse_tasks, set_task_line};
use chrono::{DateTime, Utc};
use hearth_core::{HearthError, HearthResult};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SPECS_DIR: &str = ".hearth/specs";
pub const KIRO_SPECS_DIR: &str = ".kiro/specs";
pub const STEERING_DIR: &str = ".hearth/steering";
pub const RECORD_FILE: &str = "spec.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum SpecPhase {
    Requirements,
    Design,
    Tasks,
}

impl SpecPhase {
    pub const ALL: [SpecPhase; 3] = [SpecPhase::Requirements, SpecPhase::Design, SpecPhase::Tasks];
    pub fn key(self) -> &'static str {
        match self {
            SpecPhase::Requirements => "requirements",
            SpecPhase::Design => "design",
            SpecPhase::Tasks => "tasks",
        }
    }
    pub fn file_name(self) -> String {
        format!("{}.md", self.key())
    }
    pub fn previous(self) -> Option<SpecPhase> {
        match self {
            SpecPhase::Requirements => None,
            SpecPhase::Design => Some(SpecPhase::Requirements),
            SpecPhase::Tasks => Some(SpecPhase::Design),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DocStatus {
    Missing,
    Draft,
    Approved,
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SpecKind {
    #[default]
    Feature,
    Bugfix,
    Refactor,
}

mod iso {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Deserializer, Serializer};
    // Hearth 1 (Swift JSONEncoder .iso8601) reads whole seconds only.
    pub fn serialize<S: Serializer>(d: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&d.format("%Y-%m-%dT%H:%M:%SZ").to_string())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<DateTime<Utc>, D::Error> {
        let s = String::deserialize(d)?;
        Ok(DateTime::parse_from_rfc3339(&s).map(|d| d.with_timezone(&Utc)).unwrap_or_else(|_| Utc::now()))
    }
}

fn yes() -> bool {
    true
}
fn one() -> u32 {
    1
}

/// The GitHub/GitLab issue a spec was started from; closed when the spec is completed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecIssue {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub url: String,
}
fn now() -> DateTime<Utc> {
    Utc::now()
}

/// Hearth's record of a spec (`spec.json`, shared with Hearth 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecRecord {
    pub name: String,
    #[serde(default)]
    pub idea: String,
    #[serde(default = "now", with = "iso")]
    pub created: DateTime<Utc>,
    /// Phase → SHA-256 of the document text at approval.
    #[serde(default)]
    pub approved: BTreeMap<String, String>,
    #[serde(default)]
    pub kind: SpecKind,
    #[serde(default = "yes")]
    pub guided: bool,
    /// Phase → ticked items of its review checklist.
    #[serde(default)]
    pub checks: BTreeMap<String, Vec<usize>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<SpecIssue>,
    /// Guided flow: how often the spec went round the loop (starts at 1).
    #[serde(default = "one")]
    pub iteration: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    #[serde(skip)]
    pub folder: PathBuf,
    /// e.g. `.hearth/specs/login` (also the id).
    pub relative_path: String,
    pub record: SpecRecord,
    pub documents: BTreeMap<SpecPhase, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecView {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub record: SpecRecord,
    pub documents: BTreeMap<SpecPhase, String>,
    pub status: BTreeMap<SpecPhase, DocStatus>,
    pub tasks: Vec<SpecTask>,
    pub current_phase: Option<SpecPhase>,
    pub complete: bool,
    pub findings: Vec<crate::analysis::SpecFinding>,
    pub traces: Vec<crate::analysis::SpecTrace>,
    pub checklists: BTreeMap<SpecPhase, Vec<String>>,
    /// The seven KissSDD steps, for guided specs.
    pub kiss: Option<crate::kiss::KissView>,
}

impl Spec {
    pub fn slug(&self) -> String {
        self.folder.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
    pub fn name(&self) -> String {
        if self.record.name.is_empty() { self.slug() } else { self.record.name.clone() }
    }
    pub fn path(&self, phase: SpecPhase) -> String {
        format!("{}/{}", self.relative_path, phase.file_name())
    }
    pub fn status(&self, phase: SpecPhase) -> DocStatus {
        let Some(text) = self.documents.get(&phase).filter(|t| !t.trim().is_empty()) else { return DocStatus::Missing };
        match self.record.approved.get(phase.key()) {
            None => DocStatus::Draft,
            Some(h) if *h == approval_hash(phase, text) => DocStatus::Approved,
            Some(_) => DocStatus::Changed,
        }
    }
    pub fn tasks(&self) -> Vec<SpecTask> {
        self.documents.get(&SpecPhase::Tasks).map(|t| parse_tasks(t)).unwrap_or_default()
    }
    pub fn current_phase(&self) -> Option<SpecPhase> {
        SpecPhase::ALL.into_iter().find(|p| self.status(*p) != DocStatus::Approved)
    }
    pub fn can_write(&self, phase: SpecPhase) -> bool {
        phase.previous().is_none_or(|p| self.status(p) == DocStatus::Approved)
    }
    /// The project folder the spec lives in.
    pub fn root(&self) -> PathBuf {
        let depth = Path::new(&self.relative_path).components().count();
        self.folder.ancestors().nth(depth).map(Path::to_path_buf).unwrap_or_default()
    }
    pub fn is_complete(&self) -> bool {
        if self.record.guided {
            return crate::kiss::view(self).complete;
        }
        let t = self.tasks();
        self.current_phase().is_none() && !t.is_empty() && t.iter().all(|t| t.done)
    }
    pub fn view(&self) -> SpecView {
        let req = self.documents.get(&SpecPhase::Requirements).map(|t| crate::analysis::requirements(t)).unwrap_or_default();
        SpecView {
            id: self.relative_path.clone(),
            slug: self.slug(),
            name: self.name(),
            record: self.record.clone(),
            documents: self.documents.clone(),
            status: SpecPhase::ALL.into_iter().map(|p| (p, self.status(p))).collect(),
            tasks: self.tasks(),
            current_phase: self.current_phase(),
            complete: self.is_complete(),
            findings: crate::analysis::findings(self),
            traces: crate::analysis::trace(&req, &self.tasks()),
            checklists: SpecPhase::ALL.into_iter().map(|p| (p, crate::analysis::checklist(p, self.record.kind))).collect(),
            kiss: self.record.guided.then(|| crate::kiss::view(self)),
        }
    }
}

pub fn hash(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

static TICKED: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\s*[-*+]\s+)\[(?:x|X)\]").unwrap());

/// For tasks, ticked boxes don't count: progress is not a new version of the plan.
pub fn approval_hash(phase: SpecPhase, text: &str) -> String {
    if phase != SpecPhase::Tasks {
        return hash(text);
    }
    let lines: Vec<String> = text.split('\n').map(|l| TICKED.replace(l, "${1}[ ]").into_owned()).collect();
    hash(&lines.join("\n"))
}

fn title_from(markdown: Option<&String>) -> Option<String> {
    let line = markdown?.split('\n').find(|l| l.starts_with("# "))?;
    let mut t = line[2..].trim().to_string();
    for p in ["Requirements Document:", "Requirements:", "Requirements Document", "Anforderungen:"] {
        if t.to_lowercase().starts_with(&p.to_lowercase()) {
            t = t[p.len()..].trim().to_string();
        }
    }
    (!t.is_empty()).then_some(t)
}

fn load(folder: &Path, relative: String) -> Spec {
    let mut docs = BTreeMap::new();
    for p in SpecPhase::ALL {
        if let Ok(t) = std::fs::read_to_string(folder.join(p.file_name())) {
            docs.insert(p, t);
        }
    }
    let record = std::fs::read(folder.join(RECORD_FILE))
        .ok()
        .and_then(|d| serde_json::from_slice::<SpecRecord>(&d).ok())
        .unwrap_or_else(|| SpecRecord {
            name: title_from(docs.get(&SpecPhase::Requirements))
                .unwrap_or_else(|| folder.file_name().unwrap_or_default().to_string_lossy().into_owned()),
            idea: String::new(),
            created: Utc::now(),
            approved: BTreeMap::new(),
            kind: SpecKind::Feature,
            guided: false,
            checks: BTreeMap::new(),
            issue: None,
            iteration: 1,
        });
    Spec { folder: folder.to_path_buf(), relative_path: relative, record, documents: docs }
}

pub fn scan(root: &str) -> Vec<Spec> {
    let mut specs = vec![];
    for dir in [SPECS_DIR, KIRO_SPECS_DIR] {
        let base = Path::new(root).join(dir);
        let Ok(rd) = std::fs::read_dir(&base) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            specs.push(load(&e.path(), format!("{dir}/{name}")));
        }
    }
    specs.sort_by(|a, b| b.record.created.cmp(&a.record.created).then_with(|| a.name().cmp(&b.name())));
    specs
}

pub fn find(root: &str, id: &str) -> HearthResult<Spec> {
    if !(id.starts_with(SPECS_DIR) || id.starts_with(KIRO_SPECS_DIR)) || id.contains("..") {
        return Err(HearthError::invalid("Unknown spec."));
    }
    let folder = Path::new(root).join(id);
    if !folder.is_dir() {
        return Err(HearthError::NotFound(id.into()));
    }
    Ok(load(&folder, id.into()))
}

pub fn steering(root: &str) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(Path::new(root).join(STEERING_DIR)) else { return vec![] };
    let mut v: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md"))
        .map(|n| format!("{STEERING_DIR}/{n}"))
        .collect();
    v.sort();
    v
}

/// Lowercase ASCII words joined by dashes.
pub fn slug(name: &str) -> String {
    let folded: String = name
        .to_lowercase()
        .replace('ß', "ss")
        .replace(['ä', 'á', 'à', 'â'], "a")
        .replace(['ö', 'ó', 'ò', 'ô'], "o")
        .replace(['ü', 'ú', 'ù', 'û'], "u")
        .replace(['é', 'è', 'ê'], "e");
    let words: Vec<&str> = folded.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let s = words.join("-");
    if s.is_empty() { "spec".into() } else { s.chars().take(48).collect() }
}

fn save(record: &SpecRecord, folder: &Path) -> HearthResult<()> {
    let data = serde_json::to_vec_pretty(record).map_err(|e| HearthError::invalid(e.to_string()))?;
    let tmp = folder.join(".spec.json.tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, folder.join(RECORD_FILE))?;
    Ok(())
}

pub fn create(root: &str, name: &str, idea: &str, kind: SpecKind, guided: bool, issue: Option<SpecIssue>) -> HearthResult<Spec> {
    let base = Path::new(root).join(SPECS_DIR);
    let stem = slug(name);
    let mut s = stem.clone();
    let mut n = 2;
    while base.join(&s).exists() {
        s = format!("{stem}-{n}");
        n += 1;
    }
    let folder = base.join(&s);
    std::fs::create_dir_all(&folder)?;
    let record = SpecRecord {
        name: name.trim().into(),
        idea: idea.into(),
        created: Utc::now(),
        approved: BTreeMap::new(),
        kind,
        guided,
        checks: BTreeMap::new(),
        issue,
        iteration: 1,
    };
    save(&record, &folder)?;
    Ok(Spec { folder, relative_path: format!("{SPECS_DIR}/{s}"), record, documents: BTreeMap::new() })
}

pub fn approve(spec: &Spec, phase: SpecPhase) -> HearthResult<Spec> {
    let Some(text) = spec.documents.get(&phase) else { return Ok(spec.clone()) };
    update(spec, |r| {
        r.approved.insert(phase.key().into(), approval_hash(phase, text));
    })
}

pub fn revoke(spec: &Spec, phase: SpecPhase) -> HearthResult<Spec> {
    update(spec, |r| {
        r.approved.remove(phase.key());
    })
}

pub fn update(spec: &Spec, change: impl FnOnce(&mut SpecRecord)) -> HearthResult<Spec> {
    let mut s = spec.clone();
    change(&mut s.record);
    save(&s.record, &s.folder)?;
    Ok(s)
}

pub fn set_task(spec: &Spec, line: usize, done: bool) -> HearthResult<()> {
    let url = spec.folder.join(SpecPhase::Tasks.file_name());
    let text = std::fs::read_to_string(&url)?;
    let updated = set_task_line(&text, line, done);
    if updated != text {
        std::fs::write(url, updated)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_str().unwrap();
        let s = create(root, "Login über SSO", "idea", SpecKind::Feature, true, None).unwrap();
        assert_eq!(s.relative_path, ".hearth/specs/login-uber-sso");
        std::fs::write(s.folder.join("tasks.md"), "- [ ] 1. A\n").unwrap();
        let s = find(root, &s.relative_path).unwrap();
        let s = approve(&s, SpecPhase::Tasks).unwrap();
        set_task(&s, 0, true).unwrap();
        let s = find(root, &s.relative_path).unwrap();
        assert_eq!(s.status(SpecPhase::Tasks), DocStatus::Approved);
        assert_eq!(s.status(SpecPhase::Requirements), DocStatus::Missing);
        let json = std::fs::read_to_string(s.folder.join("spec.json")).unwrap();
        assert!(json.contains("\"created\": \"20"));
    }
}
