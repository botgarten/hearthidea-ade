use super::{HearthError, HearthResult, blocking, root};
use hearth_specs::prompts::Ctx;
use hearth_specs::kiss::{self, ReviewKind, Step};
use hearth_specs::{SpecIssue, SpecKind, SpecPhase, SpecView};
use serde::Deserialize;

#[tauri::command]
pub async fn specs_list(directory: String) -> HearthResult<Vec<SpecView>> {
    let d = root(&directory)?;
    blocking(move || hearth_specs::scan(&d).iter().map(|s| s.view()).collect()).await
}

#[tauri::command]
pub async fn steering_list(directory: String) -> HearthResult<Vec<String>> {
    let d = root(&directory)?;
    blocking(move || hearth_specs::steering(&d)).await
}

#[tauri::command]
pub async fn spec_create(directory: String, name: String, idea: String, kind: SpecKind, guided: bool, issue: Option<SpecIssue>) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    if name.trim().is_empty() || name.chars().count() > 120 {
        return Err(HearthError::invalid("Give the spec a name (up to 120 characters)."));
    }
    blocking(move || hearth_specs::create(&d, &name, &idea, kind, guided, issue).map(|s| s.view())).await?
}

#[tauri::command]
pub async fn spec_approve(directory: String, id: String, phase: SpecPhase) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || hearth_specs::approve(&hearth_specs::find(&d, &id)?, phase).map(|s| s.view())).await?
}

#[tauri::command]
pub async fn spec_revoke(directory: String, id: String, phase: SpecPhase) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || hearth_specs::revoke(&hearth_specs::find(&d, &id)?, phase).map(|s| s.view())).await?
}

#[tauri::command]
pub async fn spec_set_task(directory: String, id: String, line: usize, done: bool) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || {
        let s = hearth_specs::find(&d, &id)?;
        hearth_specs::set_task(&s, line, done)?;
        Ok(hearth_specs::find(&d, &id)?.view())
    })
    .await?
}

#[tauri::command]
pub async fn spec_set_checks(directory: String, id: String, phase: SpecPhase, checks: Vec<usize>) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || {
        let s = hearth_specs::find(&d, &id)?;
        hearth_specs::update(&s, |r| {
            r.checks.insert(phase.key().into(), checks);
        })
        .map(|s| s.view())
    })
    .await?
}

#[tauri::command]
pub async fn spec_set_guided(directory: String, id: String, guided: bool) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || hearth_specs::update(&hearth_specs::find(&d, &id)?, |r| r.guided = guided).map(|s| s.view())).await?
}

/// Guided flow: a human approves a KissSDD step.
#[tauri::command]
pub async fn spec_step_approve(directory: String, id: String, step: Step) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || kiss::approve(&hearth_specs::find(&d, &id)?, step).map(|s| s.view())).await?
}

#[tauri::command]
pub async fn spec_step_revoke(directory: String, id: String, step: Step) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || kiss::revoke(&hearth_specs::find(&d, &id)?, step).map(|s| s.view())).await?
}

/// Guided flow: back to step 1 for the next round.
#[tauri::command]
pub async fn spec_next_iteration(directory: String, id: String) -> HearthResult<SpecView> {
    let d = root(&directory)?;
    blocking(move || kiss::next_iteration(&hearth_specs::find(&d, &id)?).map(|s| s.view())).await?
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum SpecAction {
    Requirements { clarify: bool },
    Fix { finding: String, phase: SpecPhase },
    AnswerQuestions,
    Design,
    Tasks,
    Revise { phase: SpecPhase, feedback: String },
    Run { task: String },
    RunRemaining,
    Verify,
    Steering,
    Technical,
    Plan,
    Review { kind: ReviewKind },
    FixReview { kind: ReviewKind },
    Implement,
    ReviseTechnical { feedback: String },
}

/// The prompt Hearth types into the agent for a spec step.
#[tauri::command]
pub async fn spec_prompt(directory: String, id: Option<String>, action: SpecAction, german: bool) -> HearthResult<String> {
    let d = root(&directory)?;
    blocking(move || {
        if let SpecAction::Steering = action {
            return Ok(hearth_specs::prompts::steering());
        }
        let spec = hearth_specs::find(&d, id.as_deref().unwrap_or(""))?;
        let steering = hearth_specs::steering(&d);
        let c = Ctx { spec: &spec, steering: &steering, german };
        Ok(match action {
            SpecAction::Requirements { clarify } => c.requirements(clarify),
            SpecAction::Fix { finding, phase } => c.fix(&finding, phase),
            SpecAction::AnswerQuestions => c.answer_questions(),
            SpecAction::Design => c.design(),
            SpecAction::Tasks => c.tasks(),
            SpecAction::Revise { phase, feedback } => c.revise(phase, &feedback),
            SpecAction::Run { task } => {
                let t = spec.tasks().into_iter().find(|t| t.id == task).ok_or_else(|| HearthError::not_found(task.clone()))?;
                c.run(&t)
            }
            SpecAction::RunRemaining => c.run_remaining(),
            SpecAction::Verify => c.verify(),
            SpecAction::Technical => c.technical(),
            SpecAction::Plan => c.plan(),
            SpecAction::Review { kind } => c.review(kind),
            SpecAction::FixReview { kind } => c.fix_review(kind),
            SpecAction::Implement => c.implement(),
            SpecAction::ReviseTechnical { feedback } => c.revise_technical(&feedback),
            SpecAction::Steering => unreachable!(),
        })
    })
    .await?
}
