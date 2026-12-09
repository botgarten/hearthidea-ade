//! Build & Deployment: task detection and a sandboxed runner with health checks.

pub mod detector;
pub mod runner;

pub use detector::{BuildProject, BuildTask, Kind, Tool, scan};
pub use runner::{BuildEvent, BuildRunView, BuildRunner, RunState};
