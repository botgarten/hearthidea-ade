//! Git for Hearth: hardened host reads (`host`), sandboxed writes and network (`ops`) and the
//! commit message generator.

pub mod checkpoint;
pub mod commit_message;
pub mod host;
pub mod ops;
pub mod worktree;

pub use host::{Branch, Commit, FileChange, OpResult, Snapshot, Stash};
pub use ops::GitOperation;
