//! Find Usages (⌥F7): every whole-word occurrence, classified as declaration, code, import or
//! comment, with the containing declaration as scope.

use crate::index::{ext, read_text};
use crate::symbols::{SOURCE_EXTENSIONS, declaration_regexes, family, is_identifier};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageKind {
    Definition,
    Code,
    ImportLine,
    Comment,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub length: usize,
    pub preview: String,
    pub kind: UsageKind,
    pub container: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageResult {
    pub usages: Vec<Usage>,
    pub scanned_files: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageQuery {
    pub text: String,
    #[serde(default)]
    pub all_files: bool,
    #[serde(default)]
    pub imports_only: bool,
    pub source_path: Option<String>,
}

const MAX_RESULTS: usize = 2000;

static IMPORT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"^(?:import\b|from\s+\S+\s+import\b|using\b|use\s|require\b|#\s*(?:include|import)\b|@import\b|extern\s+crate\b|export\s+(?:\*|\{[^}]*\})\s+from\b|(?:const|let|var)\s+[\w${},\s:]+=\s*(?:await\s+)?require\()"#).unwrap()
});
static QUOTED_IMPORT: Lazy<Regex> = Lazy::new(|| Regex::new(r#"^(?:[\w.]+\s+)?"[^"]+"\s*$"#).unwrap());
static CLASS_LIKE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(?:class|interface|enum|record|struct|protocol|extension|object|trait|actor|namespace|module|mod|impl)\s+([A-Za-z_$][\w$]*)").unwrap()
});
static FUNC: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?:\bfunc|\bfn|\bfunction\*?|\bdef|\bfun\s+(?:<[^>]*>\s*)?(?:[\w.]+\.)?)\s+(?:self\.)?([A-Za-z_$][\w$]*)").unwrap()
});
static METHOD: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^\s*(?:@\w+(?:\([^)]*\))?\s+)*(?:(?:public|private|protected|static|final|abstract|synchronized|override|async|virtual|internal|default|suspend|open|export)\s+)*(?:[\w$.<>\[\],?*&]+\s+)*?([A-Za-z_$][\w$]*)\s*\([^;]*\)\s*(?:throws\s+[\w.,\s]+)?(?::\s*[^{;=]+)?\s*\{\s*$").unwrap()
});
const CONTROL: [&str; 20] =
    ["if", "for", "while", "switch", "catch", "return", "else", "foreach", "using", "when", "with", "match", "guard", "do", "throw", "new", "await", "function", "super", "this"];

fn is_comment(trimmed: &str, before: &str, ext: &str) -> bool {
    let hash = ["py", "rb", "sh", "yml", "yaml", "toml", "properties", "ini", "cfg", "conf", "tf", "ex", "exs"].contains(&ext);
    if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with("* ") || trimmed == "*" {
        return !hash || trimmed.starts_with("//");
    }
    if hash && trimmed.starts_with('#') {
        return true;
    }
    before.contains("//") && !hash || (hash && before.contains(" #"))
}

/// Name of a declaration on this line, if any.
pub fn declaration(line: &str) -> Option<String> {
    let t = line.trim();
    if t.is_empty() || t.starts_with("//") || t.starts_with('*') {
        return None;
    }
    for re in [&*CLASS_LIKE, &*FUNC, &*METHOD] {
        if let Some(c) = re.captures(line) {
            let n = c[1].to_string();
            if !CONTROL.contains(&n.as_str()) {
                return Some(n);
            }
        }
    }
    None
}

fn indent(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

/// Nearest enclosing declaration: walk up to lines with less indentation that declare something.
pub fn container(lines: &[&str], index: usize) -> Option<String> {
    let mut limit = indent(lines.get(index)?);
    for l in lines[..index].iter().rev() {
        if l.trim().is_empty() {
            continue;
        }
        let ind = indent(l);
        if ind < limit {
            if let Some(d) = declaration(l) {
                return Some(d);
            }
            limit = ind;
            if ind == 0 {
                break;
            }
        }
    }
    None
}

pub fn find(root: &str, index: &[String], q: &UsageQuery, overrides: &HashMap<String, String>) -> UsageResult {
    let mut result = UsageResult::default();
    if q.text.is_empty() {
        return result;
    }
    let ident = is_identifier(&q.text);
    let name_char = |c: char| c.is_alphanumeric() || c == '_' || c == '$' || (!ident && c == '-');
    let src_ext = q.source_path.as_deref().map(ext);
    let restrict = !q.all_files && src_ext.as_deref().is_some_and(|e| SOURCE_EXTENSIONS.contains(&e));
    let mut decl_cache: HashMap<String, Vec<Regex>> = HashMap::new();
    for path in index {
        let e = ext(path);
        if restrict {
            if !SOURCE_EXTENSIONS.contains(&e.as_str()) || family(&e) != family(src_ext.as_deref().unwrap()) {
                continue;
            }
        } else if !crate::index::is_text_file(path) {
            continue;
        }
        result.scanned_files += 1;
        let Some(text) = overrides.get(path).cloned().or_else(|| read_text(root, path)) else { continue };
        if !text.contains(&q.text) {
            continue;
        }
        let decl = decl_cache.entry(e.clone()).or_insert_with(|| declaration_regexes(&e, &q.text));
        let lines: Vec<&str> = text.split('\n').collect();
        for (li, raw) in lines.iter().enumerate() {
            let line = raw.trim_end_matches('\r');
            let mut from = 0;
            while let Some(pos) = line[from..].find(&q.text) {
                let start = from + pos;
                let end = start + q.text.len();
                from = end;
                if line[..start].chars().next_back().is_some_and(name_char) || line[end..].chars().next().is_some_and(name_char) {
                    continue;
                }
                let trimmed = line.trim();
                let kind = if is_comment(trimmed, &line[..start], &e) {
                    UsageKind::Comment
                } else if IMPORT.is_match(trimmed) || (e == "go" && QUOTED_IMPORT.is_match(trimmed)) {
                    UsageKind::ImportLine
                } else if decl.iter().any(|r| r.is_match(line)) {
                    UsageKind::Definition
                } else {
                    UsageKind::Code
                };
                if q.imports_only && kind != UsageKind::ImportLine {
                    continue;
                }
                let lead = line.len() - line.trim_start().len();
                let mut preview = line[lead..].to_string();
                let mut column = line[lead..start.max(lead)].chars().count();
                if preview.chars().count() > 220 {
                    let chars: Vec<char> = preview.chars().collect();
                    let s = column.saturating_sub(80);
                    let en = (column + q.text.chars().count() + 120).min(chars.len());
                    preview = format!("{}{}{}", if s > 0 { "…" } else { "" }, chars[s..en].iter().collect::<String>(), if en < chars.len() { "…" } else { "" });
                    column = column - s + usize::from(s > 0);
                }
                let container = matches!(kind, UsageKind::Code | UsageKind::Definition)
                    .then(|| container(&lines, li))
                    .flatten()
                    .filter(|c| *c != q.text);
                if result.usages.len() >= MAX_RESULTS {
                    result.truncated = true;
                    return result;
                }
                result.usages.push(Usage { path: path.clone(), line: li + 1, column, length: q.text.chars().count(), preview, kind, container });
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.ts"), "import { Foo } from './foo'\nclass Bar {\n  run() {\n    new Foo() // Foo\n  }\n}\n").unwrap();
        std::fs::write(d.path().join("foo.ts"), "export class Foo {}\nconst FooBar = 1\n").unwrap();
        let root = d.path().to_str().unwrap();
        let idx = crate::index::index_files(root, 100);
        let r = find(root, &idx, &UsageQuery { text: "Foo".into(), all_files: false, imports_only: false, source_path: Some("a.ts".into()) }, &HashMap::new());
        let kinds: Vec<_> = r.usages.iter().map(|u| (u.path.as_str(), u.line, u.kind)).collect();
        assert!(kinds.contains(&("a.ts", 1, UsageKind::ImportLine)));
        assert!(kinds.contains(&("foo.ts", 1, UsageKind::Definition)));
        assert_eq!(r.usages.iter().filter(|u| u.path == "foo.ts").count(), 1);
        let code = r.usages.iter().find(|u| u.kind == UsageKind::Code).unwrap();
        assert_eq!(code.container.as_deref(), Some("run"));
        let defs = crate::symbols::find_definition(root, &idx, "Foo", None, Some("a.ts"));
        assert_eq!(defs[0].path, "foo.ts");
    }
}
