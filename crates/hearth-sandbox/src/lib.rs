//! The sandbox layer: which agents exist, what each may do (SandboxPolicy → nono profile on
//! macOS, AppContainer grants on Windows),
//! their private configuration homes, and how a sandboxed process is started.

pub mod agent_home;
pub mod agent_kind;
pub mod journal_support;
pub mod keychain;
pub mod manager;
pub mod policy;
pub mod status_hooks;
pub mod windows;
pub mod worktrees;

pub use agent_home::AgentHome;
pub use agent_kind::{AgentInfo, AgentKind, AgentSandboxSpec, LaunchOptions, StatusSource};
pub use manager::{AgentLaunchRequest, CommandRequest, Launch};
pub use policy::{SandboxContext, SandboxPolicy, SandboxPurpose};
