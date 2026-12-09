//! Session status as the inbox and board show it, OSC 7501 (Program Status Protocol) records
//! and the turn timer.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "camelCase")]
pub enum AgentStatus {
    Running,
    NeedsInput,
    Blocked,
    Done,
    Idle,
    Inactive,
}

impl AgentStatus {
    /// Lower sorts first in the inbox: things needing attention on top.
    pub fn priority(self) -> u8 {
        match self {
            Self::NeedsInput => 0,
            Self::Blocked => 1,
            Self::Running => 2,
            Self::Done => 3,
            Self::Idle => 4,
            Self::Inactive => 5,
        }
    }

    pub fn needs_attention(self) -> bool {
        matches!(self, Self::NeedsInput | Self::Done | Self::Blocked)
    }
}

/// One OSC 7501 record a program reported in its terminal: `printf '\e]7501;state=working\e\\'`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStatus {
    pub state: ProgramState,
    pub kind: Option<BlockKind>,
    pub progress: Option<u8>,
    pub title: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Permission,
    Question,
    Auth,
}

impl ProgramStatus {
    /// Parses the payload after `7501;`: `key=value` pairs separated by `:`; `msg`/`title`
    /// are base64. `None` for an empty payload or `state=` (the program cleared its status).
    pub fn parse(payload: &str) -> Option<ProgramStatus> {
        use base64::Engine;
        let mut state = None;
        let mut kind = None;
        let mut progress = None;
        let mut title = None;
        let mut message = None;
        let decode = |v: &str| {
            base64::engine::general_purpose::STANDARD
                .decode(v)
                .ok()
                .map(|b| String::from_utf8_lossy(&b).into_owned())
        };
        for pair in payload.split(':') {
            let Some((k, v)) = pair.split_once('=') else { continue };
            match k {
                "state" => {
                    state = match v {
                        "idle" => Some(ProgramState::Idle),
                        "working" => Some(ProgramState::Working),
                        "done" => Some(ProgramState::Done),
                        "blocked" => Some(ProgramState::Blocked),
                        "error" => Some(ProgramState::Error),
                        _ => None,
                    }
                }
                "kind" => {
                    kind = match v {
                        "permission" => Some(BlockKind::Permission),
                        "question" => Some(BlockKind::Question),
                        "auth" => Some(BlockKind::Auth),
                        _ => None,
                    }
                }
                "progress" => progress = v.parse::<u8>().ok().map(|p| p.min(100)),
                "title" => title = decode(v),
                "msg" => message = decode(v),
                _ => {}
            }
        }
        Some(ProgramStatus { state: state?, kind, progress, title, message })
    }
}

/// What the inbox shows for a set of OSC 7501 records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramStatusSummary {
    pub status: AgentStatus,
    pub detail: Option<String>,
    pub progress: Option<u8>,
}

impl ProgramStatusSummary {
    /// Records come oldest first. Something that needs the user wins over an error, an error
    /// over work in progress; otherwise the newest record decides.
    pub fn summarize(records: &[ProgramStatus]) -> Option<Self> {
        let newest = records.last()?;
        if let Some(b) = records.iter().rev().find(|r| r.state == ProgramState::Blocked) {
            return Some(Self {
                status: AgentStatus::NeedsInput,
                detail: text(b).or_else(|| Some(blocked_text(b.kind).into())),
                progress: b.progress,
            });
        }
        if let Some(e) = records.iter().rev().find(|r| r.state == ProgramState::Error) {
            return Some(Self { status: AgentStatus::Blocked, detail: text(e), progress: None });
        }
        if let Some(w) = records.iter().rev().find(|r| r.state == ProgramState::Working) {
            return Some(Self { status: AgentStatus::Running, detail: None, progress: w.progress });
        }
        Some(match newest.state {
            ProgramState::Done => Self { status: AgentStatus::Done, detail: text(newest), progress: None },
            _ => Self { status: AgentStatus::Idle, detail: None, progress: None },
        })
    }
}

fn blocked_text(kind: Option<BlockKind>) -> &'static str {
    match kind {
        Some(BlockKind::Permission) => "Waiting for approval.",
        Some(BlockKind::Question) => "Has a question for you.",
        Some(BlockKind::Auth) => "Needs you to sign in.",
        None => "The agent needs your attention.",
    }
}

fn text(r: &ProgramStatus) -> Option<String> {
    hearth_core::text::clean(r.message.as_deref(), 300).or_else(|| hearth_core::text::clean(r.title.as_deref(), 300))
}

/// How long the current turn has been running, how long the current state has lasted and how
/// long the last turn took. Times are milliseconds since the Unix epoch.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnClock {
    pub status_since: u64,
    pub turn_started: Option<u64>,
    pub last_turn_ms: Option<u64>,
}

impl TurnClock {
    pub fn new(now: u64) -> Self {
        Self { status_since: now, turn_started: None, last_turn_ms: None }
    }

    /// A turn starts when the agent starts working and lasts through questions to the user;
    /// it ends when the agent is done, idle, ended or failed.
    pub fn transition(&mut self, old: AgentStatus, new: AgentStatus, now: u64) {
        if old == new {
            return;
        }
        self.status_since = now;
        match new {
            AgentStatus::Running => {
                if self.turn_started.is_none() {
                    self.turn_started = Some(now);
                }
            }
            AgentStatus::NeedsInput => {}
            _ => {
                if let Some(s) = self.turn_started.take() {
                    self.last_turn_ms = Some(now.saturating_sub(s));
                }
            }
        }
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_records() {
        let r = ProgramStatus::parse("state=working:progress=40").unwrap();
        assert_eq!(r.state, ProgramState::Working);
        assert_eq!(r.progress, Some(40));
        let b = ProgramStatus::parse("state=blocked:kind=question:msg=SGk=").unwrap();
        assert_eq!(b.message.as_deref(), Some("Hi"));
        assert!(ProgramStatus::parse("state=").is_none());
    }

    #[test]
    fn blocked_wins() {
        let rs = vec![
            ProgramStatus::parse("state=working").unwrap(),
            ProgramStatus::parse("state=blocked:kind=permission").unwrap(),
            ProgramStatus::parse("state=error").unwrap(),
        ];
        let s = ProgramStatusSummary::summarize(&rs).unwrap();
        assert_eq!(s.status, AgentStatus::NeedsInput);
        assert_eq!(s.detail.as_deref(), Some("Waiting for approval."));
    }

    #[test]
    fn clock() {
        let mut c = TurnClock::new(0);
        c.transition(AgentStatus::Idle, AgentStatus::Running, 1000);
        c.transition(AgentStatus::Running, AgentStatus::NeedsInput, 2000);
        c.transition(AgentStatus::NeedsInput, AgentStatus::Running, 3000);
        c.transition(AgentStatus::Running, AgentStatus::Done, 5000);
        assert_eq!(c.last_turn_ms, Some(4000));
        assert_eq!(c.turn_started, None);
    }
}
