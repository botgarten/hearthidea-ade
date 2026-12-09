use ignore::WalkBuilder;
use serde::Serialize;
use std::path::Path;

pub const SKIPPED: [&str; 12] =
    [".git", "node_modules", ".build", "target", "build", "dist", "vendor", ".gradle", ".venv", ".idea", "DerivedData", ".next"];

/// Relative paths of the workspace's files. Honors .gitignore like IntelliJ's excluded folders.
pub fn index_files(root: &str, limit: usize) -> Vec<String> {
    let base = Path::new(root);
    let mut out = vec![];
    let walker = WalkBuilder::new(base)
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .require_git(false)
        .filter_entry(|e| !SKIPPED.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    for e in walker.flatten() {
        if out.len() >= limit {
            break;
        }
        if e.file_type().is_some_and(|t| t.is_file()) {
            if let Ok(rel) = e.path().strip_prefix(base) {
                out.push(rel.to_string_lossy().into_owned());
            }
        }
    }
    out.sort();
    out
}

pub const TEXT_EXTENSIONS: [&str; 62] = [
    "swift", "java", "kt", "kts", "go", "rs", "c", "h", "cc", "cpp", "hpp", "m", "mm", "cs", "rb", "py", "js", "mjs", "cjs",
    "ts", "tsx", "jsx", "vue", "html", "htm", "css", "scss", "less", "md", "markdown", "txt", "json", "yml", "yaml", "toml",
    "xml", "properties", "gradle", "sh", "bash", "zsh", "sql", "env", "ini", "cfg", "conf", "groovy", "scala", "php", "dart",
    "mmd", "lua", "proto", "tf", "svelte", "mdx", "ex", "exs", "graphql", "lock", "csv", "dockerfile",
];

pub fn ext(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_text_file(path: &str) -> bool {
    let name = Path::new(path).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    TEXT_EXTENSIONS.contains(&ext(path).as_str()) || ["dockerfile", "makefile", "readme", "license", "justfile"].contains(&name.as_str())
}

/// File text if it is small, UTF-8 and not binary.
pub fn read_text(root: &str, rel: &str) -> Option<String> {
    let p = Path::new(root).join(rel);
    let meta = std::fs::metadata(&p).ok()?;
    if meta.len() > 1_000_000 {
        return None;
    }
    let data = std::fs::read(p).ok()?;
    if data.iter().take(1024).any(|b| *b == 0) {
        return None;
    }
    String::from_utf8(data).ok()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextHit {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub length: usize,
    pub preview: String,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextQuery {
    pub text: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub whole_words: bool,
    #[serde(default)]
    pub regex: bool,
    /// Glob-ish file mask, e.g. `*.rs` (comma separated).
    #[serde(default)]
    pub mask: Option<String>,
}

/// Find in Files (⌘⇧F): lines matching the query in index order.
pub fn text_search(root: &str, index: &[String], q: &TextQuery, limit: usize) -> Result<Vec<TextHit>, String> {
    if q.text.chars().count() < 2 && !q.regex {
        return Ok(vec![]);
    }
    let mut pat = if q.regex { q.text.clone() } else { regex::escape(&q.text) };
    if q.whole_words {
        pat = format!(r"\b{pat}\b");
    }
    let re = regex::RegexBuilder::new(&pat).case_insensitive(!q.case_sensitive).build().map_err(|e| e.to_string())?;
    let masks: Vec<regex::Regex> = q
        .mask
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .filter_map(|m| regex::Regex::new(&format!("(?i)^{}$", regex::escape(m).replace(r"\*", ".*").replace(r"\?", "."))).ok())
        .collect();
    let mut hits = vec![];
    for path in index.iter().filter(|p| is_text_file(p)) {
        if hits.len() >= limit {
            break;
        }
        let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !masks.is_empty() && !masks.iter().any(|m| m.is_match(&name)) {
            continue;
        }
        let Some(content) = read_text(root, path) else { continue };
        if !re.is_match(&content) {
            continue;
        }
        for (i, line) in content.lines().enumerate() {
            if let Some(m) = re.find(line) {
                let lead = line.len() - line.trim_start().len();
                let preview: String = line.trim().chars().take(220).collect();
                hits.push(TextHit {
                    path: path.clone(),
                    line: i + 1,
                    column: line[lead..m.start().max(lead)].chars().count(),
                    length: line[m.start()..m.end()].chars().count(),
                    preview,
                });
                if hits.len() >= limit {
                    break;
                }
            }
        }
    }
    Ok(hits)
}
