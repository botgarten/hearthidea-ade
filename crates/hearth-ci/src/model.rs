use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pipeline {
    pub id: u64,
    pub iid: u64,
    pub r#ref: String,
    pub sha: String,
    /// GitLab vocabulary: success, failed, running, pending, canceled, skipped, manual, created.
    pub status: String,
    pub source: String,
    pub created_at: Option<String>,
    pub web_url: Option<String>,
    /// Workflow name (GitHub).
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub stage: String,
    pub status: String,
    pub duration: Option<f64>,
    pub allow_failure: bool,
    pub web_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Workflow {
    pub id: u64,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum PipelineAction {
    RetryPipeline { id: u64 },
    CancelPipeline { id: u64 },
    RetryJob { id: u64 },
    PlayJob { id: u64 },
    Run { r#ref: String, workflow: Option<u64> },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewChangeRequest {
    pub title: String,
    pub description: String,
    pub source: String,
    pub target: String,
    pub draft: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CRState {
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CRSummary {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub source: String,
    pub target: String,
    pub state: CRState,
    pub draft: bool,
    pub updated_at: Option<String>,
    pub web_url: Option<String>,
}

/// An open issue, e.g. to start a spec from.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub url: String,
}

/// SHAs a line comment is anchored to (GitLab needs all three, GitHub the head).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffRefs {
    pub base: String,
    pub start: String,
    pub head: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CRDetail {
    pub summary: CRSummary,
    pub description: String,
    /// "mergeable", "conflicts", "blocked", "checking", "merged", "closed", "draft".
    pub mergeability: String,
    pub pipeline_status: Option<String>,
    pub approvals: Vec<String>,
    pub changes_requested: Vec<String>,
    pub refs: DiffRefs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineAnchor {
    pub path: String,
    /// New-side line (added/context) or old-side line (removed).
    pub new_line: Option<u32>,
    pub old_line: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CRComment {
    pub id: String,
    /// Thread to reply to.
    pub thread: Option<String>,
    pub author: String,
    pub body: String,
    pub created_at: Option<String>,
    /// "comment", "approved", "changesRequested", "system".
    pub kind: String,
    pub anchor: Option<LineAnchor>,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CRFile {
    pub path: String,
    pub old_path: Option<String>,
    /// added, removed, renamed, modified
    pub status: String,
    pub diff: String,
    pub added: u32,
    pub removed: u32,
}

impl CRFile {
    pub fn counts(diff: &str) -> (u32, u32) {
        let mut a = 0;
        let mut r = 0;
        for l in diff.lines() {
            if l.starts_with('+') && !l.starts_with("+++") {
                a += 1
            } else if l.starts_with('-') && !l.starts_with("---") {
                r += 1
            }
        }
        (a, r)
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Approve,
    RequestChanges,
    Comment,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeOptions {
    /// merge, squash, rebase
    pub method: String,
    pub delete_source_branch: bool,
    pub commit_message: Option<String>,
}
