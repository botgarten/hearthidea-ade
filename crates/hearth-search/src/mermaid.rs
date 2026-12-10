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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_blocks_take_their_heading_and_line() {
        let md = "# Overview\ntext\n## Checkout flow\n```mermaid\n%% comment\nsequenceDiagram\n  A->>B: pay\n```\n```js\nnot = 'mermaid'\n```\n```mermaid\nflowchart LR\n  a-->b\n```\n";
        let d = blocks(md, "docs/arch.md");
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].title.as_str(), d[0].line, d[0].kind.as_str()), ("Checkout flow", 4, "sequenceDiagram"));
        assert_eq!((d[1].index, d[1].kind.as_str(), d[1].id.as_str()), (1, "flowchart", "docs/arch.md#1"));
        assert!(blocks("```mermaid\ngraph TD\n", "x.md").is_empty(), "an unclosed block is not a diagram");
    }

    #[test]
    fn scan_puts_architecture_docs_first() {
        let t = tempfile::tempdir().unwrap();
        for (p, text) in [("README.md", "```mermaid\ngraph TD\n```\n"), ("docs/flows.md", "```mermaid\ngraph TD\n```\n"), ("design/architecture.mmd", "classDiagram\n")] {
            let full = t.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        let index: Vec<String> = ["README.md", "docs/flows.md", "design/architecture.mmd"].map(String::from).to_vec();
        let d = scan(t.path().to_str().unwrap(), &index);
        let files: Vec<&str> = d.iter().map(|x| x.file.as_str()).collect();
        assert_eq!(files, vec!["design/architecture.mmd", "docs/flows.md", "README.md"]);
        assert_eq!((d[0].title.as_str(), d[0].kind.as_str()), ("architecture", "classDiagram"));
    }
}
