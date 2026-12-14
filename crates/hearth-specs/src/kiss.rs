//! KissSDD, the guided flow. Seven steps and a loop:
//!
//! 1. functional spec (`requirements.md`) and 2. technical spec (the project-wide
//!    `.hearth/steering/tech.md`), written in parallel;
//! 3. implementation plan (`tasks.md`, with a short approach section);
//! 4. review by an agent (`review-plan.md`) and approval by a human;
//! 5. implementation and tests;
//! 6. review by an agent (`review-code.md`) and final approval;
//! 7. completion: commit, push, close the issue. Then the next iteration starts at 1.
//!
//! Approvals are hashes in `spec.json` like the phases of the free flow, so editing a
//! document after its approval shows up as "changed".

use crate::library::{DocStatus, KIRO_SPECS_DIR, Spec, SpecPhase, approval_hash, hash, update};
use hearth_core::{HearthError, HearthResult};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const TECH_FILE: &str = ".hearth/steering/tech.md";
pub const KIRO_TECH_FILE: &str = ".kiro/steering/tech.md";
pub const PLAN_REVIEW: &str = "review-plan.md";
pub const CODE_REVIEW: &str = "review-code.md";
pub const HISTORY_DIR: &str = "history";
const TECH: &str = "tech";
const FINAL: &str = "final";
const DONE: &str = "done";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Functional,
    Technical,
    Plan,
    Review,
    Implement,
    Final,
    Complete,
}

impl Step {
    pub const ALL: [Step; 7] = [Step::Functional, Step::Technical, Step::Plan, Step::Review, Step::Implement, Step::Final, Step::Complete];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    /// An earlier step isn't done yet.
    Blocked,
    /// Nothing there yet.
    Todo,
    /// A document waits for review and approval.
    Draft,
    Done,
    /// Approved, then edited.
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewKind {
    Plan,
    Code,
}

impl ReviewKind {
    pub fn file(self) -> &'static str {
        match self {
            ReviewKind::Plan => PLAN_REVIEW,
            ReviewKind::Code => CODE_REVIEW,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Approve,
    Changes,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub path: String,
    pub text: String,
    pub verdict: Option<Verdict>,
    /// The plan changed after the review was written.
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub step: Step,
    pub state: StepState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KissView {
    pub steps: Vec<StepView>,
    /// The first step that isn't done.
    pub current: Option<Step>,
    pub tech_path: String,
    pub tech: Option<String>,
    pub plan_review: Option<Review>,
    pub code_review: Option<Review>,
    pub iteration: u32,
    pub complete: bool,
}

static VERDICT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)verdict\W{0,6}(approve|approved|changes)").unwrap());

pub fn verdict(text: &str) -> Option<Verdict> {
    VERDICT.captures(text).map(|c| if c[1].to_lowercase().starts_with("approve") { Verdict::Approve } else { Verdict::Changes })
}

/// The technical spec this spec follows: Kiro specs use Kiro's steering folder.
pub fn tech_path(spec: &Spec) -> &'static str {
    if spec.relative_path.starts_with(KIRO_SPECS_DIR) { KIRO_TECH_FILE } else { TECH_FILE }
}

fn tech_text(spec: &Spec) -> Option<String> {
    std::fs::read_to_string(spec.root().join(tech_path(spec))).ok().filter(|t| !t.trim().is_empty())
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn review(spec: &Spec, kind: ReviewKind) -> Option<Review> {
    let file = spec.folder.join(kind.file());
    let text = std::fs::read_to_string(&file).ok().filter(|t| !t.trim().is_empty())?;
    let plan = spec.folder.join(SpecPhase::Tasks.file_name());
    let stale = kind == ReviewKind::Plan && matches!((modified(&file), modified(&plan)), (Some(r), Some(p)) if p > r);
    Some(Review { path: format!("{}/{}", spec.relative_path, kind.file()), verdict: verdict(&text), text, stale })
}

fn doc_state(s: DocStatus) -> StepState {
    match s {
        DocStatus::Missing => StepState::Todo,
        DocStatus::Draft => StepState::Draft,
        DocStatus::Approved => StepState::Done,
        DocStatus::Changed => StepState::Changed,
    }
}

/// Hash of the plan without its ticks: what the final approval and completion refer to.
fn plan_hash(spec: &Spec) -> Option<String> {
    spec.documents.get(&SpecPhase::Tasks).map(|t| approval_hash(SpecPhase::Tasks, t))
}

fn marked(spec: &Spec, key: &str) -> StepState {
    match (spec.record.approved.get(key), plan_hash(spec)) {
        (None, _) => StepState::Todo,
        (Some(a), Some(p)) if *a == p => StepState::Done,
        _ => StepState::Changed,
    }
}

pub fn states(spec: &Spec, tech: Option<&str>) -> Vec<StepView> {
    use StepState::*;
    let functional = doc_state(spec.status(SpecPhase::Requirements));
    let technical = match (tech, spec.record.approved.get(TECH)) {
        (None, _) => Todo,
        (Some(_), None) => Draft,
        (Some(t), Some(h)) if *h == hash(t) => Done,
        _ => Changed,
    };
    let has_plan = spec.documents.get(&SpecPhase::Tasks).is_some_and(|t| !t.trim().is_empty());
    let plan = if functional != Done || technical != Done { Blocked } else if has_plan { Done } else { Todo };
    let review = if plan != Done { Blocked } else { match spec.status(SpecPhase::Tasks) { DocStatus::Approved => Done, DocStatus::Changed => Changed, _ => Draft } };
    let tasks = spec.tasks();
    let implement = if review != Done { Blocked } else if !tasks.is_empty() && tasks.iter().all(|t| t.done) { Done } else { Todo };
    // Unapproved is "waits for approval" like step 4, not "nothing there yet".
    let fin = if implement != Done { Blocked } else { match marked(spec, FINAL) { Todo => Draft, s => s } };
    let complete = if fin != Done { Blocked } else { marked(spec, DONE) };
    [functional, technical, plan, review, implement, fin, complete]
        .into_iter()
        .zip(Step::ALL)
        .map(|(state, step)| StepView { step, state })
        .collect()
}

pub fn view(spec: &Spec) -> KissView {
    let tech = tech_text(spec);
    let steps = states(spec, tech.as_deref());
    let current = steps.iter().find(|s| s.state != StepState::Done).map(|s| s.step);
    KissView {
        current,
        complete: current.is_none(),
        steps,
        tech_path: tech_path(spec).into(),
        tech,
        plan_review: review(spec, ReviewKind::Plan),
        code_review: review(spec, ReviewKind::Code),
        iteration: spec.record.iteration.max(1),
    }
}

/// Records the human approval of a step (completion is recorded once commit and push are done).
pub fn approve(spec: &Spec, step: Step) -> HearthResult<Spec> {
    match step {
        Step::Functional => crate::library::approve(spec, SpecPhase::Requirements),
        Step::Review => crate::library::approve(spec, SpecPhase::Tasks),
        Step::Technical => {
            let t = tech_text(spec).ok_or_else(|| HearthError::invalid("There is no technical spec yet."))?;
            update(spec, |r| {
                r.approved.insert(TECH.into(), hash(&t));
            })
        }
        Step::Final | Step::Complete => {
            let h = plan_hash(spec).ok_or_else(|| HearthError::invalid("There is no plan yet."))?;
            let key = if step == Step::Final { FINAL } else { DONE };
            update(spec, |r| {
                r.approved.insert(key.into(), h);
            })
        }
        Step::Plan | Step::Implement => Err(HearthError::invalid("This step has no approval.")),
    }
}

pub fn revoke(spec: &Spec, step: Step) -> HearthResult<Spec> {
    let key = match step {
        Step::Functional => SpecPhase::Requirements.key(),
        Step::Review => SpecPhase::Tasks.key(),
        Step::Technical => TECH,
        Step::Final => FINAL,
        Step::Complete => DONE,
        Step::Plan | Step::Implement => return Ok(spec.clone()),
    };
    update(spec, |r| {
        r.approved.remove(key);
    })
}

fn archive(folder: &Path, iteration: u32) -> HearthResult<Option<PathBuf>> {
    let reviews: Vec<PathBuf> = [PLAN_REVIEW, CODE_REVIEW].iter().map(|f| folder.join(f)).filter(|p| p.exists()).collect();
    if reviews.is_empty() {
        return Ok(None);
    }
    let dest = folder.join(HISTORY_DIR).join(format!("iteration-{iteration}"));
    std::fs::create_dir_all(&dest)?;
    for r in reviews {
        std::fs::rename(&r, dest.join(r.file_name().unwrap_or_default()))?;
    }
    Ok(Some(dest))
}

/// Starts the next round of the loop: the documents stay and are revised, their approvals
/// go, and the reviews of this round move to `history/iteration-N/`. The technical spec
/// keeps its approval while it is unchanged.
pub fn next_iteration(spec: &Spec) -> HearthResult<Spec> {
    let n = spec.record.iteration.max(1);
    archive(&spec.folder, n)?;
    update(spec, |r| {
        r.iteration = n + 1;
        for k in [SpecPhase::Requirements.key(), SpecPhase::Tasks.key(), FINAL, DONE] {
            r.approved.remove(k);
        }
        r.checks.clear();
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{SpecKind, create, find, set_task};

    fn spec_with(root: &str, plan: &str) -> Spec {
        let s = create(root, "Vouchers", "idea", SpecKind::Feature, true, None).unwrap();
        std::fs::write(s.folder.join("requirements.md"), "# Requirements: Vouchers\n").unwrap();
        std::fs::write(s.folder.join("tasks.md"), plan).unwrap();
        find(root, &s.relative_path).unwrap()
    }
    fn state(s: &Spec, step: Step) -> StepState {
        view(s).steps.into_iter().find(|v| v.step == step).unwrap().state
    }

    #[test]
    fn steps_unlock_in_order() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_str().unwrap();
        let s = spec_with(root, "## Tasks\n- [ ] 1. A\n");
        assert_eq!(view(&s).current, Some(Step::Functional));
        assert_eq!(state(&s, Step::Technical), StepState::Todo);
        assert_eq!(state(&s, Step::Plan), StepState::Blocked);

        std::fs::create_dir_all(d.path().join(".hearth/steering")).unwrap();
        std::fs::write(d.path().join(TECH_FILE), "Java 21, Spring Boot 3\n").unwrap();
        let s = approve(&s, Step::Functional).unwrap();
        let s = find(root, &approve(&s, Step::Technical).unwrap().relative_path).unwrap();
        assert_eq!(state(&s, Step::Plan), StepState::Done);
        assert_eq!(view(&s).current, Some(Step::Review));

        let s = approve(&s, Step::Review).unwrap();
        set_task(&s, 1, true).unwrap();
        let s = find(root, &s.relative_path).unwrap();
        assert_eq!(state(&s, Step::Implement), StepState::Done);
        // Waits for the human: the UI only offers the approval in this state.
        assert_eq!(state(&s, Step::Final), StepState::Draft);
        let s = approve(&approve(&s, Step::Final).unwrap(), Step::Complete).unwrap();
        assert!(view(&s).complete);
        assert!(s.is_complete());

        // The shared technical spec changes: this spec's approval no longer holds.
        std::fs::write(d.path().join(TECH_FILE), "Java 25, Spring Boot 4\n").unwrap();
        assert_eq!(state(&s, Step::Technical), StepState::Changed);
        assert_eq!(state(&s, Step::Final), StepState::Blocked);
    }

    #[test]
    fn next_iteration_keeps_documents_and_archives_reviews() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_str().unwrap();
        let s = approve(&spec_with(root, "- [x] 1. A\n"), Step::Functional).unwrap();
        std::fs::write(s.folder.join(PLAN_REVIEW), "Verdict: approve\n").unwrap();
        let s = next_iteration(&s).unwrap();
        assert_eq!(s.record.iteration, 2);
        assert!(!s.record.approved.contains_key("requirements"));
        assert!(s.folder.join("history/iteration-1/review-plan.md").exists());
        assert!(s.folder.join("tasks.md").exists());
    }

    #[test]
    fn reviews_report_their_verdict() {
        assert_eq!(verdict("Verdict: approve\n\n1. minor"), Some(Verdict::Approve));
        assert_eq!(verdict("**Verdict:** changes needed"), Some(Verdict::Changes));
        assert_eq!(verdict("# Review\nno verdict"), None);
    }

    #[test]
    fn a_plan_edited_after_review_makes_the_review_stale() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_str().unwrap();
        let s = spec_with(root, "- [ ] 1. A\n");
        std::fs::write(s.folder.join(PLAN_REVIEW), "Verdict: changes needed\n").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(s.folder.join(PLAN_REVIEW)).unwrap().set_modified(old).unwrap();
        let r = view(&s).plan_review.unwrap();
        assert!(r.stale);
        assert_eq!(r.verdict, Some(Verdict::Changes));
    }
}
