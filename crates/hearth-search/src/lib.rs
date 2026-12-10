//! Search Everywhere, find in files, go to definition, find usages, test reports and
//! Mermaid diagrams. All read-only scans of the workspace.

pub mod fuzzy;
pub mod index;
pub mod mermaid;
pub mod pyramid;
pub mod reports;
pub mod symbols;
pub mod usages;

pub use fuzzy::score;
pub use index::{index_files, read_text, text_search, TextHit};
