use crate::{
    CIRemote, CRComment, CRDetail, CRFile, CRState, CRSummary, DiffRefs, Issue, Job, LineAnchor, MergeOptions, NewChangeRequest,
    Pipeline, PipelineAction, Verdict, check, http_client, net, strip_ansi,
};
use hearth_core::{HearthError, HearthResult};
use serde_json::{Value, json};

pub struct GitLab {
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

impl GitLab {
    pub fn new(remote: CIRemote, token: String) -> Self {
        Self { remote, token, http: http_client() }
    }

    fn project(&self) -> String {
        format!("/projects/{}", self.remote.encoded_path())
    }

    async fn req(&self, method: reqwest::Method, path: &str, query: &[(&str, String)], body: Option<Value>) -> HearthResult<reqwest::Response> {
        let mut r = self
            .http
            .request(method, format!("{}{}", self.remote.api_base(), path))
            .header("PRIVATE-TOKEN", &self.token)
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
        let mut q = vec![("per_page", "15".to_string()), ("order_by", "id".to_string())];
        if let Some(r) = r#ref {
            q.push(("ref", r.into()));
        }
        let v = self.get(&format!("{}/pipelines", self.project()), &q).await?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .map(|j| Pipeline {
                id: n(j, "id"),
                iid: j.get("iid").and_then(Value::as_u64).unwrap_or(n(j, "id")),
                r#ref: s(j, "ref"),
                sha: s(j, "sha"),
                status: os(j, "status").unwrap_or("unknown".into()),
                source: s(j, "source"),
                created_at: os(j, "created_at"),
                web_url: os(j, "web_url"),
                name: os(j, "name"),
            })
            .collect())
    }

    pub async fn jobs(&self, pipeline: u64) -> HearthResult<Vec<Job>> {
        let v = self
            .get(
                &format!("{}/pipelines/{pipeline}/jobs", self.project()),
                &[("per_page", "100".into()), ("include_retried", "false".into())],
            )
            .await?;
        let mut jobs: Vec<Job> = v
            .as_array()
            .into_iter()
            .flatten()
            .map(|j| Job {
                id: n(j, "id"),
                name: os(j, "name").unwrap_or("job".into()),
                stage: s(j, "stage"),
                status: os(j, "status").unwrap_or("unknown".into()),
                duration: j.get("duration").and_then(Value::as_f64),
                allow_failure: j.get("allow_failure").and_then(Value::as_bool).unwrap_or(false),
                web_url: os(j, "web_url"),
            })
            .collect();
        jobs.sort_by_key(|j| j.id);
        Ok(jobs)
    }

    pub async fn log(&self, job: u64) -> HearthResult<String> {
        let r = self.req(reqwest::Method::GET, &format!("{}/jobs/{job}/trace", self.project()), &[], None).await?;
        let raw = r.text().await.map_err(net)?;
        let re = regex::Regex::new(r"section_(start|end):\d+:[^\n\r]*?(\r|\n)?").unwrap();
        Ok(re.replace_all(&strip_ansi(&raw), "").into_owned())
    }

    pub async fn action(&self, a: PipelineAction) -> HearthResult<()> {
        let p = self.project();
        let path = match a {
            PipelineAction::RetryPipeline { id } => format!("{p}/pipelines/{id}/retry"),
            PipelineAction::CancelPipeline { id } => format!("{p}/pipelines/{id}/cancel"),
            PipelineAction::RetryJob { id } => format!("{p}/jobs/{id}/retry"),
            PipelineAction::PlayJob { id } => format!("{p}/jobs/{id}/play"),
            PipelineAction::Run { r#ref, .. } => {
                if !hearth_git::ops::valid_ref(&r#ref) {
                    return Err(HearthError::invalid("Invalid branch name."));
                }
                self.req(reqwest::Method::POST, &format!("{p}/pipeline"), &[("ref", r#ref)], None).await?;
                return Ok(());
            }
        };
        self.post(&path, json!({})).await.map(|_| ())
    }

    pub async fn create_change_request(&self, cr: &NewChangeRequest) -> HearthResult<String> {
        let title = if cr.draft && !cr.title.to_lowercase().starts_with("draft:") {
            format!("Draft: {}", cr.title)
        } else {
            cr.title.clone()
        };
        let v = self
            .post(
                &format!("{}/merge_requests", self.project()),
                json!({"source_branch": cr.source, "target_branch": cr.target, "title": title, "description": cr.description}),
            )
            .await?;
        os(&v, "web_url").filter(|u| u.starts_with("https://")).ok_or_else(|| HearthError::Network("no web_url in response".into()))
    }

    fn state(v: &str) -> CRState {
        match v {
            "merged" => CRState::Merged,
            "closed" | "locked" => CRState::Closed,
            _ => CRState::Open,
        }
    }

    fn summary(j: &Value) -> CRSummary {
        CRSummary {
            number: n(j, "iid"),
            title: s(j, "title"),
            author: j.get("author").map(|a| s(a, "username")).unwrap_or_default(),
            source: s(j, "source_branch"),
            target: s(j, "target_branch"),
            state: Self::state(&s(j, "state")),
            draft: j.get("draft").and_then(Value::as_bool).unwrap_or(false),
            updated_at: os(j, "updated_at"),
            web_url: os(j, "web_url"),
        }
    }

    fn mr(&self, number: u64) -> String {
        format!("{}/merge_requests/{number}", self.project())
    }

    pub async fn change_requests(&self, state: CRState) -> HearthResult<Vec<CRSummary>> {
        let st = match state {
            CRState::Open => "opened",
            CRState::Merged => "merged",
            CRState::Closed => "closed",
        };
        let v = self
            .get(
                &format!("{}/merge_requests", self.project()),
                &[("state", st.into()), ("per_page", "50".into()), ("order_by", "updated_at".into())],
            )
            .await?;
        Ok(v.as_array().into_iter().flatten().map(Self::summary).collect())
    }

    pub async fn issues(&self) -> HearthResult<Vec<Issue>> {
        let v = self.get(&format!("{}/issues", self.project()), &[("state", "opened".into()), ("per_page", "50".into())]).await?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .map(|i| Issue { number: n(i, "iid"), title: s(i, "title"), body: s(i, "description"), url: s(i, "web_url") })
            .collect())
    }

    pub async fn close_issue(&self, number: u64, comment: &str) -> HearthResult<()> {
        let path = format!("{}/issues/{number}", self.project());
        if !comment.trim().is_empty() {
            self.post(&format!("{path}/notes"), json!({ "body": comment })).await?;
        }
        self.req(reqwest::Method::PUT, &path, &[], Some(json!({ "state_event": "close" }))).await?;
        Ok(())
    }

    pub async fn change_request(&self, number: u64) -> HearthResult<CRDetail> {
        let j = self.get(&self.mr(number), &[]).await?;
        let summary = Self::summary(&j);
        let approvals = match self.get(&format!("{}/approvals", self.mr(number)), &[]).await {
            Ok(a) => a
                .get("approved_by")
                .and_then(Value::as_array)
                .map(|l| l.iter().filter_map(|x| x.get("user").map(|u| s(u, "username"))).collect())
                .unwrap_or_default(),
            Err(_) => vec![],
        };
        let detailed = s(&j, "detailed_merge_status");
        let mergeability = match summary.state {
            CRState::Merged => "merged".into(),
            CRState::Closed => "closed".into(),
            _ if summary.draft => "draft".into(),
            _ if j.get("has_conflicts").and_then(Value::as_bool) == Some(true) => "conflicts".into(),
            _ => match detailed.as_str() {
                "mergeable" => "mergeable".into(),
                "checking" | "unchecked" | "preparing" | "approvals_syncing" => "checking".into(),
                "" => match s(&j, "merge_status").as_str() {
                    "can_be_merged" => "mergeable".into(),
                    "cannot_be_merged" => "conflicts".into(),
                    _ => "checking".into(),
                },
                _ => "blocked".into(),
            },
        };
        let refs = j
            .get("diff_refs")
            .map(|d| DiffRefs { base: s(d, "base_sha"), start: s(d, "start_sha"), head: s(d, "head_sha") })
            .unwrap_or_default();
        Ok(CRDetail {
            summary,
            description: s(&j, "description"),
            mergeability,
            pipeline_status: j.get("head_pipeline").or(j.get("pipeline")).and_then(|p| os(p, "status")),
            approvals,
            changes_requested: vec![],
            refs,
        })
    }

    pub async fn files(&self, number: u64) -> HearthResult<Vec<CRFile>> {
        let v = self.get(&format!("{}/diffs", self.mr(number)), &[("per_page", "100".into())]).await?;
        Ok(v.as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let diff = s(f, "diff");
                let (added, removed) = CRFile::counts(&diff);
                let status = if f.get("new_file").and_then(Value::as_bool) == Some(true) {
                    "added"
                } else if f.get("deleted_file").and_then(Value::as_bool) == Some(true) {
                    "removed"
                } else if f.get("renamed_file").and_then(Value::as_bool) == Some(true) {
                    "renamed"
                } else {
                    "modified"
                };
                let old = s(f, "old_path");
                let new = s(f, "new_path");
                CRFile { path: new.clone(), old_path: (old != new).then_some(old), status: status.into(), diff, added, removed }
            })
            .collect())
    }

    pub async fn comments(&self, number: u64) -> HearthResult<Vec<CRComment>> {
        let v = self.get(&format!("{}/discussions", self.mr(number)), &[("per_page", "100".into())]).await?;
        let mut out = vec![];
        for d in v.as_array().into_iter().flatten() {
            let thread = os(d, "id");
            for note in d.get("notes").and_then(Value::as_array).into_iter().flatten() {
                let system = note.get("system").and_then(Value::as_bool).unwrap_or(false);
                let anchor = note.get("position").filter(|p| !p.is_null()).map(|p| LineAnchor {
                    path: os(p, "new_path").or_else(|| os(p, "old_path")).unwrap_or_default(),
                    new_line: p.get("new_line").and_then(Value::as_u64).map(|x| x as u32),
                    old_line: p.get("old_line").and_then(Value::as_u64).map(|x| x as u32),
                });
                out.push(CRComment {
                    id: n(note, "id").to_string(),
                    thread: thread.clone(),
                    author: note.get("author").map(|a| s(a, "username")).unwrap_or_default(),
                    body: s(note, "body"),
                    created_at: os(note, "created_at"),
                    kind: if system { "system".into() } else { "comment".into() },
                    anchor,
                    resolved: note.get("resolved").and_then(Value::as_bool).unwrap_or(false),
                });
            }
        }
        Ok(out)
    }

    pub async fn add_comment(&self, number: u64, body: &str, anchor: Option<&LineAnchor>, refs: &DiffRefs) -> HearthResult<()> {
        let mut b = json!({ "body": body });
        if let Some(a) = anchor {
            let mut pos = json!({
                "position_type": "text", "base_sha": refs.base, "start_sha": refs.start, "head_sha": refs.head,
                "new_path": a.path, "old_path": a.path,
            });
            if let Some(l) = a.new_line {
                pos["new_line"] = json!(l);
            }
            if let Some(l) = a.old_line {
                pos["old_line"] = json!(l);
            }
            b["position"] = pos;
        }
        self.post(&format!("{}/discussions", self.mr(number)), b).await.map(|_| ())
    }

    pub async fn reply(&self, number: u64, thread: &str, body: &str) -> HearthResult<()> {
        if !thread.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(HearthError::invalid("Invalid thread."));
        }
        self.post(&format!("{}/discussions/{thread}/notes", self.mr(number)), json!({"body": body})).await.map(|_| ())
    }

    pub async fn review(&self, number: u64, verdict: Verdict, body: &str) -> HearthResult<()> {
        if !body.trim().is_empty() {
            self.post(&format!("{}/notes", self.mr(number)), json!({"body": body})).await?;
        }
        match verdict {
            Verdict::Approve => self.post(&format!("{}/approve", self.mr(number)), json!({})).await.map(|_| ()),
            Verdict::RequestChanges => {
                // GitLab ≥ 17 has "request changes" on the reviewer; older servers just get the note.
                let _ = self.post(&format!("{}/reviewers/request_changes", self.mr(number)), json!({})).await;
                Ok(())
            }
            Verdict::Comment => Ok(()),
        }
    }

    pub async fn merge(&self, number: u64, o: &MergeOptions, sha: &str) -> HearthResult<()> {
        let mut b = json!({ "sha": sha, "should_remove_source_branch": o.delete_source_branch, "squash": o.method == "squash" });
        if let Some(m) = &o.commit_message {
            b[if o.method == "squash" { "squash_commit_message" } else { "merge_commit_message" }] = json!(m);
        }
        self.req(reqwest::Method::PUT, &format!("{}/merge", self.mr(number)), &[], Some(b)).await.map(|_| ())
    }
}
