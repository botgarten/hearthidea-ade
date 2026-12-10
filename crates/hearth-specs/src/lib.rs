//! Spec-driven development: requirements → design → tasks → implementation. Documents live in
//! the project (`.hearth/specs/<slug>/`, Kiro's `.kiro/specs/` is read too); Hearth keeps the
//! approvals in `spec.json` and drives the agent with prompts. Guided specs follow KissSDD
//! (see [`kiss`]).

pub mod analysis;
pub mod kiss;
pub mod library;
pub mod prompts;
pub mod tasks;

pub use analysis::*;
pub use library::*;
pub use tasks::{SpecTask, parse_tasks, set_task_line};
