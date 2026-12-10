//! CI/CD and code review for GitLab (merge requests, pipelines) and GitHub (pull requests,
//! Actions), on github.com, GitHub Enterprise and any GitLab host. Tokens live in the
//! keychain per confirmed origin, separately for reading and writing (same entries as
//! Hearth 1.x). Requests never follow redirects to another origin.

pub mod github;
pub mod gitlab;
pub mod model;
pub mod remote;

pub use model::*;
pub use remote::{CIOrigin, CIProvider, CIRemote};

use hearth_core::{HearthError, HearthResult};

/// Read or write token of an origin.
pub mod token {
    use super::CIOrigin;
    use hearth_sandbox::keychain;

    fn account(origin: &CIOrigin, writing: bool) -> String {
        format!("{}{}", origin.value(), if writing { "#write" } else { "#read" })
    }
    pub fn load(origin: &CIOrigin, writing: bool) -> Option<String> {
        keychain::load(keychain::CI_SERVICE, &account(origin, writing)).map(|t| t.trim().to_string())
    }
    pub fn save(origin: &CIOrigin, writing: bool, token: &str) -> bool {
        keychain::store(keychain::CI_SERVICE, &account(origin, writing), token.trim(), None)
    }
    pub fn delete(origin: &CIOrigin, writing: bool) {
        keychain::delete(keychain::CI_SERVICE, &account(origin, writing));
    }
}

/// An API client for one remote with one token.
pub enum Client {
    GitLab(gitlab::GitLab),
    GitHub(github::GitHub),
}

impl Client {
    /// The client for `remote`, using the stored read (or write) token.
    pub fn for_remote(remote: &CIRemote, writing: bool) -> HearthResult<Client> {
        let token = token::load(&remote.origin, writing)
            .or_else(|| if writing { None } else { token::load(&remote.origin, true) })
            .ok_or_else(|| {
                HearthError::invalid(if writing {
                    "No write token for this server yet. Add one in the CI/CD tool window."
                } else {
                    "No token for this server yet. Add one in the CI/CD tool window."
                })
            })?;
        Ok(match remote.provider() {
            CIProvider::GitLab => Client::GitLab(gitlab::GitLab::new(remote.clone(), token)),
            CIProvider::GitHub => Client::GitHub(github::GitHub::new(remote.clone(), token)),
        })
    }

    pub async fn pipelines(&self, r#ref: Option<&str>) -> HearthResult<Vec<Pipeline>> {
        match self {
            Client::GitLab(c) => c.pipelines(r#ref).await,
            Client::GitHub(c) => c.pipelines(r#ref).await,
        }
    }
    pub async fn jobs(&self, pipeline: u64) -> HearthResult<Vec<Job>> {
        match self {
            Client::GitLab(c) => c.jobs(pipeline).await,
            Client::GitHub(c) => c.jobs(pipeline).await,
        }
    }
    pub async fn log(&self, job: u64) -> HearthResult<String> {
        match self {
            Client::GitLab(c) => c.log(job).await,
            Client::GitHub(c) => c.log(job).await,
        }
    }
    pub async fn action(&self, action: PipelineAction) -> HearthResult<()> {
        match self {
            Client::GitLab(c) => c.action(action).await,
            Client::GitHub(c) => c.action(action).await,
        }
    }
    pub async fn workflows(&self) -> HearthResult<Vec<Workflow>> {
        match self {
            Client::GitLab(_) => Ok(vec![]),
            Client::GitHub(c) => c.workflows().await,
        }
    }
    pub async fn create_change_request(&self, cr: &NewChangeRequest) -> HearthResult<String> {
        if !hearth_git::ops::valid_ref(&cr.source) || !hearth_git::ops::valid_ref(&cr.target) {
            return Err(HearthError::invalid("Invalid branch name."));
        }
        match self {
            Client::GitLab(c) => c.create_change_request(cr).await,
            Client::GitHub(c) => c.create_change_request(cr).await,
        }
    }
    pub async fn change_requests(&self, state: CRState) -> HearthResult<Vec<CRSummary>> {
        match self {
            Client::GitLab(c) => c.change_requests(state).await,
            Client::GitHub(c) => c.change_requests(state).await,
        }
    }
    pub async fn issues(&self) -> HearthResult<Vec<Issue>> {
        match self {
            Client::GitLab(c) => c.issues().await,
            Client::GitHub(c) => c.issues().await,
        }
    }
    pub async fn close_issue(&self, number: u64, comment: &str) -> HearthResult<()> {
        match self {
            Client::GitLab(c) => c.close_issue(number, comment).await,
            Client::GitHub(c) => c.close_issue(number, comment).await,
        }
    }
    pub async fn change_request(&self, number: u64) -> HearthResult<CRDetail> {
        match self {
            Client::GitLab(c) => c.change_request(number).await,
            Client::GitHub(c) => c.change_request(number).await,
        }
    }
    pub async fn change_request_files(&self, number: u64) -> HearthResult<Vec<CRFile>> {
        match self {
            Client::GitLab(c) => c.files(number).await,
            Client::GitHub(c) => c.files(number).await,
        }
    }
    pub async fn change_request_comments(&self, number: u64) -> HearthResult<Vec<CRComment>> {
        match self {
            Client::GitLab(c) => c.comments(number).await,
            Client::GitHub(c) => c.comments(number).await,
        }
    }
    pub async fn add_comment(&self, number: u64, body: &str, anchor: Option<&LineAnchor>, refs: &DiffRefs) -> HearthResult<()> {
        if body.trim().is_empty() {
            return Err(HearthError::invalid("The comment is empty."));
        }
        match self {
            Client::GitLab(c) => c.add_comment(number, body, anchor, refs).await,
            Client::GitHub(c) => c.add_comment(number, body, anchor, refs).await,
        }
    }
    pub async fn reply(&self, number: u64, thread: &str, body: &str) -> HearthResult<()> {
        match self {
            Client::GitLab(c) => c.reply(number, thread, body).await,
            Client::GitHub(c) => c.reply(number, thread, body).await,
        }
    }
    pub async fn review(&self, number: u64, verdict: Verdict, body: &str) -> HearthResult<()> {
        match self {
            Client::GitLab(c) => c.review(number, verdict, body).await,
            Client::GitHub(c) => c.review(number, verdict, body).await,
        }
    }
    pub async fn merge(&self, number: u64, options: &MergeOptions, sha: &str) -> HearthResult<()> {
        match self {
            Client::GitLab(c) => c.merge(number, options, sha).await,
            Client::GitHub(c) => c.merge(number, options, sha).await,
        }
    }
}

/// Shared HTTP plumbing: no redirects, a UA, a timeout, readable errors.
pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Hearth-IDE")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("http client")
}

pub(crate) async fn check(resp: reqwest::Response) -> HearthResult<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.get("message").or(v.get("error")).map(|m| m.to_string().trim_matches('"').to_string()))
        .unwrap_or_else(|| body.chars().take(300).collect());
    let hint = match status.as_u16() {
        401 => " – the token is invalid or expired.",
        403 => " – the token lacks the needed rights.",
        404 => " – not found (or the token can't see this project).",
        _ => "",
    };
    Err(HearthError::Network(format!("HTTP {}{hint} {detail}", status.as_u16()).trim().to_string()))
}

pub(crate) fn net(e: reqwest::Error) -> HearthError {
    HearthError::Network(e.to_string())
}

/// Removes ANSI escape sequences from logs.
pub fn strip_ansi(s: &str) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07").unwrap());
    RE.replace_all(s, "").into_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn job_logs_lose_colours_and_titles() {
        let log = "\x1b[32;1mRunning\x1b[0m tests\x1b]0;job title\x07 \x1b[?25ldone\x1b[K";
        assert_eq!(super::strip_ansi(log), "Running tests done");
    }

    #[test]
    fn diff_counts_ignore_file_headers() {
        let diff = "--- a/x.rs\n+++ b/x.rs\n@@ -1,3 +1,3 @@\n-old\n+new\n+more\n context\n";
        assert_eq!(super::model::CRFile::counts(diff), (2, 1));
    }
}
