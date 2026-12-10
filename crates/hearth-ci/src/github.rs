use crate::{
    CIRemote, CRComment, CRDetail, CRFile, CRState, CRSummary, DiffRefs, Issue, Job, LineAnchor, MergeOptions, NewChangeRequest,
    Pipeline, PipelineAction, Verdict, Workflow, check, http_client, net, strip_ansi,
};
use hearth_core::{HearthError, HearthResult};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct GitHub {
    remote: CIRemote,
    token: String,
    http: reqwest::Client,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn os(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(String::from)
}
fn n(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

/// GitHub's status/conclusion in GitLab's vocabulary.
pub fn status(status: Option<&str>, conclusion: Option<&str>) -> String {
    match status {
        Some("completed") => match conclusion {
            Some("success") => "success",
            Some("failure" | "timed_out" | "startup_failure") => "failed",
            Some("cancelled") => "canceled",
            Some("skipped" | "neutral" | "stale") => "skipped",
            Some("action_required") => "manual",
            Some(c) => return c.into(),
            None => "unknown",
        },
        Some("in_progress") => "running",
        Some("queued" | "waiting" | "requested" | "pending") => "pending",
        Some(s) => return s.into(),
        None => "unknown",
    }
    .into()
}

pub fn clean_log(raw: &str) -> String {
    let ts = regex::Regex::new(r"(?m)^\x{FEFF}?\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z ?").unwrap();
    ts.replace_all(&strip_ansi(raw), "")
        .replace("##[group]", "▸ ")
        .replace("##[endgroup]\n", "")
        .replace("##[endgroup]", "")
        .replace("##[error]", "✖ ")
        .replace("##[warning]", "⚠ ")
}

fn iso_seconds(v: &str) -> Option<i64> {
    // 2024-01-02T03:04:05Z → seconds (enough for durations).
    let d: Vec<i64> = v.get(0..19)?.split(['-', 'T', ':']).filter_map(|p| p.parse().ok()).collect();
    if d.len() != 6 {
        return None;
    }
    let days = d[0] * 366 + d[1] * 31 + d[2];
    Some(((days * 24 + d[3]) * 60 + d[4]) * 60 + d[5])
}

impl GitHub {
    pub fn new(remote: CIRemote, token: String) -> Self {
        Self { remote, token, http: http_client() }
    }

    fn repo(&self) -> String {
        format!("/repos/{}", self.remote.path)
    }

    async fn req(&self, method: reqwest::Method, path: &str, query: &[(&str, String)], body: Option<Value>) -> HearthResult<reqwest::Response> {
        let mut r = self
            .http
            .request(method, format!("{}{}", self.remote.api_base(), path))
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .query(query);
        if let Some(b) = body {
            r = r.json(&b);
        }
        check(r.send().await.map_err(net)?).await
    }

    async fn get(&self, path: &str, query: &[(&str, String)]) -> HearthResult<Value> {
        self.req(reqwest::Method::GET, path, query, None).await?.json().await.map_err(net)
    }

    async fn post(&self, path: &str, body: Value) -> HearthResult<Value> {
        let r = self.req(reqwest::Method::POST, path, &[], Some(body)).await?;
        Ok(r.json().await.unwrap_or(Value::Null))
    }

    pub async fn pipelines(&self, r#ref: Option<&str>) -> HearthResult<Vec<Pipeline>> {
        let mut q = vec![("per_page", "15".to_string())];
        if let Some(r) = r#ref {
            q.push(("branch", r.into()));
        }
        let v = self.get(&format!("{}/actions/runs", self.repo()), &q).await?;
        Ok(v.get("workflow_runs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|j| Pipeline {
                id: n(j, "id"),
                iid: j.get("run_number").and_then(Value::as_u64).unwrap_or(n(j, "id")),
                r#ref: s(j, "head_branch"),
                sha: s(j, "head_sha"),
                status: status(j.get("status").and_then(Value::as_str), j.get("conclusion").and_then(Value::as_str)),
                source: s(j, "event"),
                created_at: os(j, "created_at"),
                web_url: os(j, "html_url"),
                name: os(j, "name"),
            })
            .collect())
    }

    pub async fn jobs(&self, pipeline: u64) -> HearthResult<Vec<Job>> {
        let v = self
            .get(
                &format!("{}/actions/runs/{pipeline}/jobs", self.repo()),
                &[("per_page", "100".into()), ("filter", "latest".into())],
            )
            .await?;
        Ok(v.get("jobs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|j| {
                let full = os(j, "name").unwrap_or("job".into());
                let parts: Vec<&str> = full.split(" / ").collect();
                let duration = match (os(j, "started_at"), os(j, "completed_at")) {
                    (Some(a), Some(b)) => iso_seconds(&a).zip(iso_seconds(&b)).map(|(a, b)| (b - a).max(0) as f64),
                    _ => None,
                };
                Job {
                    id: n(j, "id"),
                    name: if parts.len() > 1 { parts[1..].join(" / ") } else { full.clone() },
                    stage: if parts.len() > 1 { parts[0].into() } else { os(j, "workflow_name").unwrap_or("Jobs".into()) },
                    status: status(j.get("status").and_then(Value::as_str), j.get("conclusion").and_then(Value::as_str)),
                    duration,
                    allow_failure: false,
                    web_url: os(j, "html_url"),
                }
            })
            .collect())
    }

    pub async fn log(&self, job: u64) -> HearthResult<String> {
        let resp = self
            .http
            .get(format!("{}{}/actions/jobs/{job}/logs", self.remote.api_base(), self.repo()))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(net)?;
        let code = resp.status().as_u16();
        let raw = if resp.status().is_success() {
            resp.text().await.map_err(net)?
        } else if [301, 302, 303, 307, 308].contains(&code) {
            // A signed URL on another host: fetch it without the token.
            let loc = resp.headers().get("location").and_then(|h| h.to_str().ok()).unwrap_or_default().to_string();
            let u = url::Url::parse(&loc).map_err(|_| HearthError::Network("Invalid log location".into()))?;
            if u.scheme() != "https" || !u.username().is_empty() {
                return Err(HearthError::Network("Invalid log location".into()));
            }
            let r = reqwest::Client::builder().user_agent("Hearth-IDE").build().map_err(net)?.get(u).send().await.map_err(net)?;
            check(r).await?.text().await.map_err(net)?
        } else {
            return Err(check(resp).await.err().unwrap_or(HearthError::Network(format!("HTTP {code}"))));
        };
        let tail = if raw.len() > 8_000_000 { &raw[raw.len() - 8_000_000..] } else { &raw[..] };
        Ok(clean_log(tail))
    }

    pub async fn action(&self, a: PipelineAction) -> HearthResult<()> {
        let r = self.repo();
        match a {
            PipelineAction::RetryPipeline { id } => self.post(&format!("{r}/actions/runs/{id}/rerun-failed-jobs"), json!({})).await,
            PipelineAction::CancelPipeline { id } => self.post(&format!("{r}/actions/runs/{id}/cancel"), json!({})).await,
            PipelineAction::RetryJob { id } => self.post(&format!("{r}/actions/jobs/{id}/rerun"), json!({})).await,
            PipelineAction::PlayJob { .. } => return Err(HearthError::invalid("GitHub Actions has no manual jobs.")),
            PipelineAction::Run { r#ref, workflow } => {
                let w = workflow.ok_or_else(|| HearthError::invalid("Please choose a workflow."))?;
                if !hearth_git::ops::valid_ref(&r#ref) {
                    return Err(HearthError::invalid("Invalid branch name."));
                }
                self.post(&format!("{r}/actions/workflows/{w}/dispatches"), json!({ "ref": r#ref })).await
            }
        }
        .map(|_| ())
    }

    pub async fn workflows(&self) -> HearthResult<Vec<Workflow>> {
        let v = self.get(&format!("{}/actions/workflows", self.repo()), &[("per_page", "100".into())]).await?;
        Ok(v.get("workflows")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|w| s(w, "state") == "active")
            .map(|w| Workflow { id: n(w, "id"), name: s(w, "name"), path: s(w, "path") })
            .collect())
    }

    pub async fn create_change_request(&self, cr: &NewChangeRequest) -> HearthResult<String> {
        let v = self
            .post(
                &format!("{}/pulls", self.repo()),
                json!({"title": cr.title, "body": cr.description, "head": cr.source, "base": cr.target, "draft": cr.draft}),
            )
            .await?;
        os(&v, "html_url").filter(|u| u.starts_with("https://")).ok_or_else(|| HearthError::Network("no html_url in response".into()))
    }

    fn summary(j: &Value) -> CRSummary {
        let state = if j.get("merged_at").and_then(Value::as_str).is_some() {
            CRState::Merged
        } else if s(j, "state") == "closed" {
            CRState::Closed
        } else {
            CRState::Open
        };
        CRSummary {
            number: n(j, "number"),
            title: s(j, "title"),
            author: j.get("user").map(|u| s(u, "login")).unwrap_or_default(),
            source: j.get("head").map(|h| s(h, "ref")).unwrap_or_default(),
            target: j.get("base").map(|h| s(h, "ref")).unwrap_or_default(),
            state,
            draft: j.get("draft").and_then(Value::as_bool).unwrap_or(false),
            updated_at: os(j, "updated_at"),
            web_url: os(j, "html_url"),
        }
    }

    fn pr(&self, number: u64) -> String {
        format!("{}/pulls/{number}", self.repo())
    }

    pub async fn change_requests(&self, state: CRState) -> HearthResult<Vec<CRSummary>> {
        let st = if state == CRState::Open { "open" } else { "closed" };
        let v = self
            .get(
                &format!("{}/pulls", self.repo()),
                &[("state", st.into()), ("per_page", "50".into()), ("sort", "updated".into()), ("direction", "desc".into())],
            )
            .await?;
        Ok(v.as_array().into_iter().flatten().map(Self::summary).filter(|c| c.state == state).collect())
    }

    /// Open issues; the API lists pull requests as issues too, those are left out.
    pub async fn issues(&self) -> HearthResult<Vec<Issue>> {
        let v = self.get(&format!("{}/issues", self.repo()), &[("state", "open".into()), ("per_page", "50".into())]).await?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .filter(|i| i.get("pull_request").is_none())
            .map(|i| Issue { number: i.get("number").and_then(Value::as_u64).unwrap_or(0), title: s(i, "title"), body: s(i, "body"), url: s(i, "html_url") })
            .collect())
    }

    pub async fn close_issue(&self, number: u64, comment: &str) -> HearthResult<()> {
        let path = format!("{}/issues/{number}", self.repo());
        if !comment.trim().is_empty() {
            self.post(&format!("{path}/comments"), json!({ "body": comment })).await?;
        }
        self.req(reqwest::Method::PATCH, &path, &[], Some(json!({ "state": "closed", "state_reason": "completed" }))).await?;
        Ok(())
    }

    /// Latest verdict per reviewer (later reviews replace earlier ones; plain comments don't).
    pub fn latest_verdicts(reviews: &[Value]) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        for r in reviews {
            let state = s(r, "state");
            if state == "APPROVED" || state == "CHANGES_REQUESTED" || state == "DISMISSED" {
                m.insert(r.get("user").map(|u| s(u, "login")).unwrap_or_default(), state);
            }
        }
        m
    }

    pub async fn change_request(&self, number: u64) -> HearthResult<CRDetail> {
        let j = self.get(&self.pr(number), &[]).await?;
        let summary = Self::summary(&j);
        let reviews = self.get(&format!("{}/reviews", self.pr(number)), &[("per_page", "100".into())]).await.unwrap_or(Value::Null);
        let verdicts = Self::latest_verdicts(reviews.as_array().map(Vec::as_slice).unwrap_or(&[]));
        let head = j.get("head").map(|h| s(h, "sha")).unwrap_or_default();
        let base = j.get("base").map(|h| s(h, "sha")).unwrap_or_default();
        let checks = self.get(&format!("{}/commits/{head}/status", self.repo()), &[]).await.ok().and_then(|v| os(&v, "state"));
        let mergeability = match summary.state {
            CRState::Merged => "merged".to_string(),
            CRState::Closed => "closed".to_string(),
            _ if summary.draft => "draft".into(),
            _ => match (j.get("mergeable").and_then(Value::as_bool), s(&j, "mergeable_state").as_str()) {
                (Some(false), _) | (_, "dirty") => "conflicts".into(),
                (_, "clean" | "has_hooks" | "unstable") => "mergeable".into(),
                (None, _) | (_, "unknown") => "checking".into(),
                _ => "blocked".into(),
            },
        };
        Ok(CRDetail {
            summary,
            description: s(&j, "body"),
            mergeability,
            pipeline_status: checks.map(|c| match c.as_str() {
                "failure" | "error" => "failed".into(),
                other => other.into(),
            }),
            approvals: verdicts.iter().filter(|(_, v)| *v == "APPROVED").map(|(k, _)| k.clone()).collect(),
            changes_requested: verdicts.iter().filter(|(_, v)| *v == "CHANGES_REQUESTED").map(|(k, _)| k.clone()).collect(),
            refs: DiffRefs { base: base.clone(), start: base, head },
        })
    }

    pub async fn files(&self, number: u64) -> HearthResult<Vec<CRFile>> {
        let v = self.get(&format!("{}/files", self.pr(number)), &[("per_page", "100".into())]).await?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let path = s(f, "filename");
                let diff = format!("--- a/{p}\n+++ b/{p}\n{}", s(f, "patch"), p = path);
                CRFile {
                    old_path: os(f, "previous_filename"),
                    status: s(f, "status"),
                    added: n(f, "additions") as u32,
                    removed: n(f, "deletions") as u32,
                    path,
                    diff,
                }
            })
            .collect())
    }

    pub async fn comments(&self, number: u64) -> HearthResult<Vec<CRComment>> {
        let issue = self
            .get(&format!("{}/issues/{number}/comments", self.repo()), &[("per_page", "100".into())])
            .await
            .unwrap_or(Value::Null);
        let review = self.get(&format!("{}/comments", self.pr(number)), &[("per_page", "100".into())]).await.unwrap_or(Value::Null);
        let reviews = self.get(&format!("{}/reviews", self.pr(number)), &[("per_page", "100".into())]).await.unwrap_or(Value::Null);
        let mut out = vec![];
        for c in issue.as_array().into_iter().flatten() {
            out.push(CRComment {
                id: n(c, "id").to_string(),
                thread: None,
                author: c.get("user").map(|u| s(u, "login")).unwrap_or_default(),
                body: s(c, "body"),
                created_at: os(c, "created_at"),
                kind: "comment".into(),
                anchor: None,
                resolved: false,
            });
        }
        for r in reviews.as_array().into_iter().flatten() {
            let state = s(r, "state");
            let kind = match state.as_str() {
                "APPROVED" => "approved",
                "CHANGES_REQUESTED" => "changesRequested",
                _ if s(r, "body").is_empty() => continue,
                _ => "comment",
            };
            out.push(CRComment {
                id: format!("r{}", n(r, "id")),
                thread: None,
                author: r.get("user").map(|u| s(u, "login")).unwrap_or_default(),
                body: s(r, "body"),
                created_at: os(r, "submitted_at"),
                kind: kind.into(),
                anchor: None,
                resolved: false,
            });
        }
        for c in review.as_array().into_iter().flatten() {
            let root = c.get("in_reply_to_id").and_then(Value::as_u64).unwrap_or(n(c, "id"));
            let side_left = s(c, "side") == "LEFT";
            let line = c.get("line").and_then(Value::as_u64).map(|l| l as u32);
            out.push(CRComment {
                id: n(c, "id").to_string(),
                thread: Some(root.to_string()),
                author: c.get("user").map(|u| s(u, "login")).unwrap_or_default(),
                body: s(c, "body"),
                created_at: os(c, "created_at"),
                kind: "comment".into(),
                anchor: Some(LineAnchor {
                    path: s(c, "path"),
                    new_line: if side_left { None } else { line },
                    old_line: if side_left { line } else { None },
                }),
                resolved: false,
            });
        }
        out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        Ok(out)
    }

    pub async fn add_comment(&self, number: u64, body: &str, anchor: Option<&LineAnchor>, refs: &DiffRefs) -> HearthResult<()> {
        match anchor {
            None => self.post(&format!("{}/issues/{number}/comments", self.repo()), json!({"body": body})).await.map(|_| ()),
            Some(a) => {
                let (line, side) = match (a.new_line, a.old_line) {
                    (Some(l), _) => (l, "RIGHT"),
                    (None, Some(l)) => (l, "LEFT"),
                    _ => return Err(HearthError::invalid("No line selected.")),
                };
                self.post(
                    &format!("{}/comments", self.pr(number)),
                    json!({"body": body, "commit_id": refs.head, "path": a.path, "line": line, "side": side}),
                )
                .await
                .map(|_| ())
            }
        }
    }

    pub async fn reply(&self, number: u64, thread: &str, body: &str) -> HearthResult<()> {
        let id: u64 = thread.parse().map_err(|_| HearthError::invalid("Invalid thread."))?;
        self.post(&format!("{}/comments/{id}/replies", self.pr(number)), json!({"body": body})).await.map(|_| ())
    }

    pub async fn review(&self, number: u64, verdict: Verdict, body: &str) -> HearthResult<()> {
        let event = match verdict {
            Verdict::Approve => "APPROVE",
            Verdict::RequestChanges => "REQUEST_CHANGES",
            Verdict::Comment => "COMMENT",
        };
        self.post(&format!("{}/reviews", self.pr(number)), json!({"event": event, "body": body})).await.map(|_| ())
    }

    pub async fn merge(&self, number: u64, o: &MergeOptions, sha: &str) -> HearthResult<()> {
        let method = match o.method.as_str() {
            "squash" | "rebase" => o.method.as_str(),
            _ => "merge",
        };
        let mut b = json!({"merge_method": method, "sha": sha});
        if let Some(m) = &o.commit_message {
            b["commit_title"] = json!(m.lines().next().unwrap_or(""));
        }
        self.req(reqwest::Method::PUT, &format!("{}/merge", self.pr(number)), &[], Some(b)).await?;
        if o.delete_source_branch {
            if let Ok(pr) = self.get(&self.pr(number), &[]).await {
                let head = pr.get("head").cloned().unwrap_or(Value::Null);
                let same_repo = head.get("repo").and_then(|r| r.get("full_name")).and_then(Value::as_str) == Some(self.remote.path.as_str());
                let r#ref = s(&head, "ref");
                if same_repo && hearth_git::ops::valid_ref(&r#ref) {
                    let _ = self.req(reqwest::Method::DELETE, &format!("{}/git/refs/heads/{ref}", self.repo()), &[], None).await;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses() {
        assert_eq!(status(Some("completed"), Some("failure")), "failed");
        assert_eq!(status(Some("queued"), None), "pending");
    }

    #[test]
    fn logs() {
        assert_eq!(clean_log("2024-01-01T00:00:00.123Z ##[group]Run x\n"), "▸ Run x\n");
    }

    #[test]
    fn verdicts() {
        let r = vec![
            json!({"user":{"login":"a"},"state":"CHANGES_REQUESTED"}),
            json!({"user":{"login":"a"},"state":"COMMENTED"}),
            json!({"user":{"login":"a"},"state":"APPROVED"}),
        ];
        assert_eq!(GitHub::latest_verdicts(&r).get("a").map(String::as_str), Some("APPROVED"));
    }
}
