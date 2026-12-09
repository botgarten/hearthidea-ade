use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;

/// One checkbox line of `tasks.md`, e.g. `- [ ] 1.2 Add the parser` with its detail lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpecTask {
    pub id: String,
    pub title: String,
    pub done: bool,
    pub depth: usize,
    /// 0-based line of the checkbox in tasks.md.
    pub line: usize,
    pub details: Vec<String>,
    pub requirements: Vec<String>,
}

static CHECKBOX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\s*)[-*+]\s+\[( |x|X)\]\s+(.*)$").unwrap());
static NUMBER: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d+(?:\.\d+)*)\.?\s+(.*)$").unwrap());
static REFS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^[_*]*Requirements?[_*]*\s*:\s*(.*?)[_*]*$").unwrap());

fn strip(s: &str) -> String {
    s.replace("**", "").replace("__", "").replace('`', "")
}

pub fn parse_tasks(markdown: &str) -> Vec<SpecTask> {
    let mut tasks: Vec<SpecTask> = vec![];
    let mut fence = false;
    for (index, raw) in markdown.split('\n').enumerate() {
        let line = raw.replace('\r', "");
        if line.trim().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if let Some(m) = CHECKBOX.captures(&line) {
            let indent = m[1].replace('\t', "  ").chars().count();
            let done = &m[2] != " ";
            let mut text = m[3].trim().to_string();
            let mut id = format!("L{}", index + 1);
            if let Some(n) = NUMBER.captures(&text.clone()) {
                id = n[1].to_string();
                text = n[2].to_string();
            }
            tasks.push(SpecTask {
                id,
                title: strip(&text),
                done,
                depth: indent / 2,
                line: index,
                details: vec![],
                requirements: vec![],
            });
            continue;
        }
        if tasks.is_empty() || !(line.starts_with(' ') || line.starts_with('\t')) {
            continue;
        }
        let mut detail = line.trim().to_string();
        for p in ["- ", "* ", "+ "] {
            if let Some(rest) = detail.strip_prefix(p) {
                detail = rest.to_string();
            }
        }
        if detail.is_empty() {
            continue;
        }
        let last = tasks.last_mut().unwrap();
        if let Some(r) = REFS.captures(&detail) {
            last.requirements.extend(
                r[1].split([',', ';'])
                    .map(|s| s.trim_matches(|c| c == ' ' || c == '_' || c == '*').to_string())
                    .filter(|s| !s.is_empty()),
            );
        } else {
            last.details.push(strip(&detail));
        }
    }
    tasks
}

/// The markdown with the checkbox on `line` set to `done` (unchanged if that line has none).
pub fn set_task_line(markdown: &str, line: usize, done: bool) -> String {
    let mut lines: Vec<String> = markdown.split('\n').map(String::from).collect();
    let Some(l) = lines.get(line) else { return markdown.into() };
    let Some(m) = CHECKBOX.captures(l) else { return markdown.into() };
    let r = m.get(2).unwrap().range();
    let mut s = l.clone();
    s.replace_range(r, if done { "x" } else { " " });
    lines[line] = s;
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses() {
        let md = "# Tasks\n- [ ] 1. Parser\n  - Build it\n  - _Requirements: 1.1, 2_\n  - [x] 1.1 **Lexer**\n```\n- [ ] no\n```\n";
        let t = parse_tasks(md);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].id, "1");
        assert_eq!(t[0].requirements, vec!["1.1", "2"]);
        assert_eq!(t[0].details, vec!["Build it"]);
        assert_eq!((t[1].title.as_str(), t[1].done, t[1].depth), ("Lexer", true, 1));
        assert!(set_task_line(md, 1, true).contains("- [x] 1. Parser"));
    }
}
