//! Build & Deployment: task detection and a sandboxed runner with health checks.

pub mod detector;
pub mod maven;
pub mod runner;

pub use detector::{BuildProject, BuildTask, Kind, Tool, scan};
pub use runner::{BuildEvent, BuildRunView, BuildRunner, RunState};

/// The text of an XML entity or character reference (`amp` → `&`, `#64` → `@`); unknown ones stay as written.
pub(crate) fn xml_ref(r: &quick_xml::events::BytesRef) -> String {
    let raw = format!("&{};", &**r);
    quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or(raw)
}
