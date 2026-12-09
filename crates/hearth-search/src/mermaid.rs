//! Mermaid diagrams in the workspace: `.mmd` files and ```mermaid blocks in Markdown.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MermaidDiagram {
    pub id: String,
    pub file: String,
    pub index: usize,
    pub title: String,
    pub source: String,
    pub line: usize,
    pub kind: String,
}

fn diagram(file: &str, index: usize, title: String, source: String, line: usize) -> MermaidDiagram {
    let kind = source
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("")
        .to_string();
    MermaidDiagram { id: format!("{file}#{index}"), file: file.into(), index, title, source, line, kind }
}

pub fn blocks(text: &str, file: &str) -> Vec<MermaidDiagram> {
    let mut out = vec![];
    let mut heading = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (mut inside, mut start, mut buf) = (false, 0, Vec::<&str>::new());
    for (i, line) in text.split('\n').enumerate() {
        let t = line.trim();
        if inside {
            if t.starts_with("```") {
                out.push(diagram(file, out.len(), heading.clone(), buf.join("\n"), start));
                inside = false;
            } else {
                buf.push(line);
            }
        } else if t.starts_with("```mermaid") {
            inside = true;
            start = i + 1;
            buf.clear();
        } else if t.starts_with('#') {
            heading = t.trim_start_matches('#').trim().to_string();
        }
    }
    out
}

fn rank(file: &str) -> u8 {
    let f = file.to_lowercase();
    if f.contains("architect") {
        0
    } else if f.starts_with("docs/") {
        1
    } else {
        2
    }
}

pub fn scan(root: &str, index: &[String]) -> Vec<MermaidDiagram> {
    let mut out = vec![];
    for path in index {
        let e = crate::index::ext(path);
        if !["mmd", "mermaid", "md", "markdown"].contains(&e.as_str()) {
            continue;
        }
        let Some(text) = crate::index::read_text(root, path) else { continue };
        if e == "mmd" || e == "mermaid" {
            let title = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(diagram(path, 0, title, text, 1));
        } else {
            out.extend(blocks(&text, path));
        }
    }
    out.sort_by(|a, b| (rank(&a.file), &a.file, a.index).cmp(&(rank(&b.file), &b.file, b.index)));
    out
}
