use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;

/// `https://host[:port]`, normalised.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct CIOrigin(String);

impl CIOrigin {
    pub fn parse(value: &str) -> Option<CIOrigin> {
        let u = url::Url::parse(value).ok()?;
        if u.scheme() != "https"
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
            || !(u.path().is_empty() || u.path() == "/")
        {
            return None;
        }
        let host = u.host_str()?.to_lowercase();
        if host.is_empty() {
            return None;
        }
        Some(match u.port() {
            Some(p) if p != 443 => CIOrigin(format!("https://{host}:{p}")),
            _ => CIOrigin(format!("https://{host}")),
        })
    }
    /// The same string Hearth 1.x used (`URL.absoluteString`).
    pub fn value(&self) -> &str {
        &self.0
    }
    pub fn authority(&self) -> &str {
        &self.0["https://".len()..]
    }
    pub fn host(&self) -> &str {
        self.authority().split(':').next().unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CIProvider {
    GitLab,
    GitHub,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CIRemote {
    pub origin: CIOrigin,
    /// e.g. "group/project" or "owner/repo".
    pub path: String,
}

static SCP: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[\w.-]+@([^:/]+):(.+)$").unwrap());
static SEGMENT: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[A-Za-z0-9_.-]+$").unwrap());

impl CIRemote {
    /// github.com and GitHub Enterprise ("github.<company>") are GitHub; everything else GitLab.
    pub fn provider(&self) -> CIProvider {
        let h = self.origin.host();
        if h == "github.com" || h.starts_with("github.") { CIProvider::GitHub } else { CIProvider::GitLab }
    }

    pub fn web_url(&self) -> String {
        format!("{}/{}", self.origin.value(), self.path)
    }

    pub fn api_base(&self) -> String {
        match self.provider() {
            CIProvider::GitLab => format!("{}/api/v4", self.origin.value()),
            CIProvider::GitHub if self.origin.host() == "github.com" => "https://api.github.com".into(),
            CIProvider::GitHub => format!("{}/api/v3", self.origin.value()),
        }
    }

    pub fn pipelines_page(&self) -> String {
        format!("{}/{}", self.web_url(), if self.provider() == CIProvider::GitLab { "-/pipelines" } else { "actions" })
    }

    pub fn token_page(&self, writing: bool) -> String {
        match self.provider() {
            CIProvider::GitLab => format!(
                "{}/-/user_settings/personal_access_tokens?name=hearth&scopes={}",
                self.origin.value(),
                if writing { "api" } else { "read_api" }
            ),
            CIProvider::GitHub => format!("{}/settings/personal-access-tokens/new", self.origin.value()),
        }
    }

    /// Parses git@host:group/repo.git, ssh://git@host[:port]/group/repo.git and https://host/group/repo.git.
    pub fn parse(remote: &str) -> Option<CIRemote> {
        let mut s = remote.trim().trim_end_matches('/').to_string();
        if s.ends_with(".git") {
            s.truncate(s.len() - 4);
        }
        if let Some(c) = SCP.captures(&s) {
            return Self::validated(&format!("https://{}", &c[1]), &c[2]);
        }
        let u = url::Url::parse(&s).ok()?;
        if !(u.scheme() == "https" || u.scheme() == "ssh")
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
            || (u.scheme() == "https" && !u.username().is_empty())
        {
            return None;
        }
        let host = u.host_str()?;
        let port = if u.scheme() == "https" { u.port().map(|p| format!(":{p}")).unwrap_or_default() } else { String::new() };
        Self::validated(&format!("https://{host}{port}"), u.path().trim_matches('/'))
    }

    fn validated(origin: &str, path: &str) -> Option<CIRemote> {
        let origin = CIOrigin::parse(origin)?;
        let segments: Vec<&str> = path.split('/').collect();
        if segments.len() < 2 || !segments.iter().all(|s| !s.is_empty() && *s != "." && *s != ".." && SEGMENT.is_match(s)) {
            return None;
        }
        Some(CIRemote { origin, path: path.into() })
    }

    pub fn of_repo(dir: &str) -> Option<CIRemote> {
        hearth_git::host::remote_url(dir).and_then(|u| Self::parse(&u))
    }

    /// URL-encoded project path for GitLab ("group%2Fproject").
    pub fn encoded_path(&self) -> String {
        self.path.replace('/', "%2F")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_remotes() {
        let r = CIRemote::parse("git@gitlab.example.com:group/sub/proj.git").unwrap();
        assert_eq!(r.origin.value(), "https://gitlab.example.com");
        assert_eq!(r.path, "group/sub/proj");
        assert_eq!(r.provider(), CIProvider::GitLab);
        assert_eq!(r.api_base(), "https://gitlab.example.com/api/v4");
        let g = CIRemote::parse("https://github.com/o/r").unwrap();
        assert_eq!(g.provider(), CIProvider::GitHub);
        assert_eq!(g.api_base(), "https://api.github.com");
        assert!(CIRemote::parse("https://user@github.com/o/r").is_none());
        assert!(CIRemote::parse("https://github.com/o/../r").is_none());
        let e = CIRemote::parse("ssh://git@github.acme.com:2222/o/r.git").unwrap();
        assert_eq!(e.api_base(), "https://github.acme.com/api/v3");
    }
}
