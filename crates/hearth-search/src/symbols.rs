//! Symbol index (Search Everywhere › Symbols) and Go to Declaration (⌘B / ⌘-click).

use crate::index::{ext, is_text_file, read_text};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

pub const SOURCE_EXTENSIONS: [&str; 30] = [
    "swift", "java", "kt", "kts", "scala", "groovy", "go", "rs", "c", "h", "cc", "cpp", "hpp", "m", "mm", "cs", "rb", "py",
    "js", "mjs", "cjs", "ts", "tsx", "jsx", "vue", "svelte", "php", "dart", "ex", "lua",
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
}

static DEFINITION: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(class|interface|enum|record|struct|protocol|extension|object|trait|actor|typealias|func|fun|def|function|fn|type)\s+([A-Za-z_$][A-Za-z0-9_$]*)").unwrap()
});

pub fn index_symbols(root: &str, index: &[String], limit: usize) -> Vec<Symbol> {
    let mut out = vec![];
    for path in index {
        if out.len() >= limit {
            break;
        }
        if !is_text_file(path) || ["md", "markdown", "txt", "json", "yml", "yaml", "xml", "lock", "csv"].contains(&ext(path).as_str()) {
            continue;
        }
        let Some(text) = read_text(root, path) else { continue };
        for (i, line) in text.lines().enumerate() {
            for c in DEFINITION.captures_iter(line) {
                out.push(Symbol { name: c[2].into(), kind: c[1].into(), path: path.clone(), line: i + 1 });
            }
        }
    }
    out
}

pub fn family(ext: &str) -> &str {
    match ext {
        "java" | "kt" | "kts" | "scala" | "groovy" => "jvm",
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => "js",
        "c" | "h" | "cpp" | "hpp" | "m" | "cc" | "mm" => "c",
        e => e,
    }
}

pub fn is_identifier(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_' || f == '$') && c.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
}

/// Declaration patterns; `S` is replaced by the escaped symbol.
pub fn patterns(ext: &str) -> Vec<&'static str> {
    let common = r"\b(?:class|interface|enum|record|struct|protocol|extension|object|trait|actor|typealias|annotation)\s+S\b";
    match ext {
        "go" => vec![r"^func\s+(?:\([^)]*\)\s*)?S\s*[\[(]", r"^type\s+S\b", r"^\s*(?:var|const)\s+S\b", r"^\s+S\s+(?:=|[A-Za-z*\[])"],
        "java" | "kt" | "kts" | "scala" | "groovy" | "cs" => vec![
            common,
            r"\bfun\s+(?:<[^>]*>\s*)?(?:[\w.]+\.)?S\s*\(",
            r"^\s*(?:@\w+\s+)*(?:(?:public|private|protected|static|final|abstract|synchronized|default|override|suspend|open|internal|async|virtual)\s+)*[\w<>\[\],.? ]+\s+S\s*\([^;]*$",
            r"\b(?:val|var)\s+S\b",
        ],
        "swift" => vec![common, r"\bfunc\s+S\b", r"\b(?:let|var)\s+S\b", r"\bcase\s+S\b"],
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => vec![
            common,
            r"\bfunction\*?\s+S\b",
            r"\b(?:const|let|var)\s+S\s*[=:]",
            r"\btype\s+S\b",
            r"^\s*(?:public |private |protected |static |async |readonly )*S\s*(?:<[^>]*>)?\([^)]*\)\s*[:{]",
        ],
        "py" => vec![r"^\s*(?:async\s+)?def\s+S\b", r"^\s*class\s+S\b", r"^S\s*="],
        "rs" => vec![common, r"\bfn\s+S\b", r"\b(?:type|const|static|mod)\s+S\b"],
        "rb" => vec![r"^\s*def\s+(?:self\.)?S\b", r"^\s*(?:class|module)\s+S\b"],
        _ => vec![common, r"\b(?:func|function|def|fn|fun)\s+S\b"],
    }
}

pub fn declaration_regexes(ext: &str, symbol: &str) -> Vec<Regex> {
    let escaped = regex::escape(symbol);
    patterns(ext).into_iter().filter_map(|p| Regex::new(&format!("(?m){}", p.replace('S', &escaped).replace(r"\\b", r"\b"))).ok()).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolLocation {
    pub path: String,
    pub line: usize,
    pub preview: String,
}

/// Declarations of `symbol`; the qualifier's folder and the current file's folder rank first.
pub fn find_definition(root: &str, index: &[String], symbol: &str, qualifier: Option<&str>, current: Option<&str>) -> Vec<SymbolLocation> {
    if !is_identifier(symbol) {
        return vec![];
    }
    let cur_ext = current.map(ext);
    let mut cache: HashMap<String, Vec<Regex>> = HashMap::new();
    let mut results = vec![];
    for path in index {
        if results.len() >= 50 {
            break;
        }
        let e = ext(path);
        if !SOURCE_EXTENSIONS.contains(&e.as_str()) {
            continue;
        }
        if let Some(ce) = &cur_ext {
            if SOURCE_EXTENSIONS.contains(&ce.as_str()) && family(ce) != family(&e) {
                continue;
            }
        }
        let Some(text) = read_text(root, path) else { continue };
        if !text.contains(symbol) {
            continue;
        }
        let res = cache.entry(e.clone()).or_insert_with(|| declaration_regexes(&e, symbol));
        let mut seen = std::collections::HashSet::new();
        for re in res.iter() {
            for m in re.find_iter(&text) {
                let line = text[..m.start()].matches('\n').count() + 1;
                if !seen.insert(line) {
                    continue;
                }
                let lt = text.lines().nth(line - 1).unwrap_or("").trim();
                if lt.starts_with("//") || lt.starts_with('*') || lt.starts_with('#') || lt.starts_with("return ") {
                    continue;
                }
                results.push(SymbolLocation { path: path.clone(), line, preview: lt.chars().take(160).collect() });
            }
        }
    }
    let cur_dir = current.and_then(|c| Path::new(c).parent()).map(|p| p.to_string_lossy().into_owned());
    let rank = |l: &SymbolLocation| -> i32 {
        let mut s = 0;
        if Some(l.path.as_str()) == current {
            s += 50;
        }
        if cur_dir.as_deref().is_some_and(|d| Path::new(&l.path).parent().map(|p| p.to_string_lossy() == d).unwrap_or(false)) {
            s += 20;
        }
        // `Cart.total()` / `cart.total()`: the qualifier's type wins over the current file
        // (`this.total()` means the current file, which already ranks first).
        if let Some(q) = qualifier.filter(|q| !matches!(*q, "this" | "self" | "super" | "Self")) {
            let path = l.path.to_lowercase();
            let q = q.to_lowercase();
            if path.contains(&format!("/{}", q.replace('.', "/"))) || Path::new(&path).file_stem().is_some_and(|f| f.to_string_lossy() == q) {
                s += 80;
            }
        }
        if Path::new(&l.path).file_stem().is_some_and(|f| f.to_string_lossy() == symbol) {
            s += 30;
        }
        if l.path.contains("test") {
            s -= 5;
        }
        s
    };
    results.sort_by_key(|l| -rank(l));
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Vec<String>) {
        let t = tempfile::tempdir().unwrap();
        for (p, text) in files {
            let full = t.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        (t, files.iter().map(|f| f.0.to_string()).collect())
    }

    #[test]
    fn go_to_declaration_stays_in_the_language_and_ranks_the_qualifier() {
        let (t, index) = project(&[
            ("web/cart.ts", "export function total(items: Item[]) {\n  return 0;\n}\n"),
            ("src/shop/Cart.java", "public class Cart {\n    // total() is cached\n    public int total() {\n        return total;\n    }\n}\n"),
            ("src/shop/Order.java", "class Order {\n    int total() {\n        return 1;\n    }\n    void print() {\n        int t = total();\n    }\n}\n"),
        ]);
        let root = t.path().to_str().unwrap();
        let found = find_definition(root, &index, "total", Some("Cart"), Some("src/shop/Order.java"));
        let at: Vec<(&str, usize)> = found.iter().map(|l| (l.path.as_str(), l.line)).collect();
        assert_eq!(at[0], ("src/shop/Cart.java", 3), "the qualifier's file first: {at:?}");
        assert!(at.contains(&("src/shop/Order.java", 2)));
        assert!(!at.iter().any(|(p, _)| p.ends_with(".ts")), "only the current language family");
        assert!(!at.iter().any(|(p, l)| *p == "src/shop/Cart.java" && *l == 2), "comments are no declarations");
        assert!(!at.iter().any(|(p, l)| *p == "src/shop/Order.java" && *l == 6), "calls are no declarations");

        let var = find_definition(root, &index, "total", Some("cart"), Some("src/shop/Order.java"));
        assert_eq!((var[0].path.as_str(), var[0].line), ("src/shop/Cart.java", 3), "a variable named after its type");
        let this = find_definition(root, &index, "total", Some("this"), Some("src/shop/Order.java"));
        assert_eq!((this[0].path.as_str(), this[0].line), ("src/shop/Order.java", 2), "this: the current file");

        let ts = find_definition(root, &index, "total", None, Some("web/other.tsx"));
        assert_eq!(ts.iter().map(|l| (l.path.as_str(), l.line)).collect::<Vec<_>>(), vec![("web/cart.ts", 1)]);
        assert!(find_definition(root, &index, "to tal", None, None).is_empty());
    }

    #[test]
    fn indexes_named_declarations() {
        let (t, index) = project(&[("src/lib.rs", "pub struct Cart;\nfn total() {}\n"), ("app.py", "class Order:\n    def place(self): pass\n")]);
        let syms = index_symbols(t.path().to_str().unwrap(), &index, 100);
        let names: Vec<(&str, &str)> = syms.iter().map(|s| (s.name.as_str(), s.kind.as_str())).collect();
        for want in [("Cart", "struct"), ("total", "fn"), ("Order", "class"), ("place", "def")] {
            assert!(names.contains(&want), "{want:?} in {names:?}");
        }
    }
}
