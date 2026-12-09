//! Instructions Hearth types into the agent for each spec step.

use crate::library::{Spec, SpecKind, SpecPhase, STEERING_DIR};
use crate::tasks::SpecTask;

pub struct Ctx<'a> {
    pub spec: &'a Spec,
    pub steering: &'a [String],
    /// Documents in German (EARS keywords stay English).
    pub german: bool,
}

impl Ctx<'_> {
    fn context(&self) -> String {
        let mut s = format!("Spec “{}” lives in `{}/`.", self.spec.name(), self.spec.relative_path);
        if self.german {
            s += " Write the spec documents in German (keep the EARS keywords WHEN, IF, WHILE, THEN, SHALL in English).";
        }
        if !self.steering.is_empty() {
            let l: Vec<String> = self.steering.iter().map(|s| format!("`{s}`")).collect();
            s += &format!(" Follow the project's steering documents: {}.", l.join(", "));
        }
        s
    }
    fn idea(&self) -> String {
        if self.spec.record.idea.is_empty() { self.spec.name() } else { self.spec.record.idea.replace('\n', " ") }
    }
    fn p(&self, phase: SpecPhase) -> String {
        self.spec.path(phase)
    }
    fn format(&self) -> String {
        let criteria = "numbered acceptance criteria in EARS notation (“WHEN … THEN the system SHALL …”, “IF … THEN the system SHALL …”, “WHILE … the system SHALL …”)";
        let n = self.spec.name();
        match self.spec.record.kind {
            SpecKind::Feature => format!("Structure: `# Requirements: {n}`, a short introduction, then `### Requirement N` sections, each with a user story (“As a …, I want …, so that …”) and {criteria}. Cover edge cases and errors, keep it implementation-free."),
            SpecKind::Bugfix => format!("Structure: `# Requirements: {n}`, then `## Current behaviour`, `## Expected behaviour`, `## Steps to reproduce` and `## Suspected cause` (from reading the code), then `### Requirement N` sections with {criteria} for the fixed behaviour, including at least one regression criterion (“WHEN … THEN the system SHALL continue to …”)."),
            SpecKind::Refactor => format!("Structure: `# Requirements: {n}`, then `## Goals`, `## Constraints` and `## Out of scope`, then `### Requirement N` sections with {criteria}; state explicitly which behaviour SHALL NOT change and how that is verified."),
        }
    }

    pub fn requirements(&self, clarify: bool) -> String {
        let r = self.p(SpecPhase::Requirements);
        let task = if clarify {
            format!("Before you write anything, look at the existing code and ask me the questions you need answered (at most 5, numbered, in one message), then wait for my answers. After I answered, write `{r}`.")
        } else {
            format!("Look at the existing code first, then write `{r}`.")
        };
        let kind = match self.spec.record.kind { SpecKind::Feature => "feature", SpecKind::Bugfix => "bugfix", SpecKind::Refactor => "refactor" };
        format!("We work spec-driven. {} The {kind}: {} — {task} {} End with a section `## Open questions` (empty if there are none). Only write this file, do not write design, tasks or code; then stop so I can review it.", self.context(), self.idea(), self.format())
    }
    pub fn fix(&self, finding: &str, phase: SpecPhase) -> String {
        format!("{} A check of `{}` found: {finding} — Please fix this in the document, keep its structure, and keep the other spec documents consistent. Do not change code; then stop.", self.context(), self.p(phase))
    }
    pub fn answer_questions(&self) -> String {
        format!("{} `{}` lists open questions. Ask me them one at a time, wait for each answer, and work the answers into the requirements. Remove each answered question from the list. Do not change code.", self.context(), self.p(SpecPhase::Requirements))
    }
    pub fn design(&self) -> String {
        format!("{} The requirements in `{}` are approved. Read them and the relevant code, then write `{}`: overview, architecture (with a Mermaid diagram if it helps), components and interfaces, data models, error handling and testing strategy, and how each requirement is met. Research what you need, but do not change code and do not write tasks; then stop so I can review the design.", self.context(), self.p(SpecPhase::Requirements), self.p(SpecPhase::Design))
    }
    pub fn tasks(&self) -> String {
        format!("{} Requirements and design are approved. Write `{}`: an implementation plan as a Markdown checklist of small, testable coding steps in a sensible order, numbered `- [ ] 1. …` with sub-tasks `  - [ ] 1.1 …`. Under each task add short bullets with what to do and a line `_Requirements: 1.1, 2.3_` naming the acceptance criteria it covers. Every requirement must be covered; include writing tests. Only coding tasks, no deployment or manual steps. Do not change code yet; then stop so I can review the plan.", self.context(), self.p(SpecPhase::Tasks))
    }
    pub fn revise(&self, phase: SpecPhase, feedback: &str) -> String {
        format!("{} Please revise `{}` with this feedback: {} — Keep the document's structure{}, and keep the other spec documents consistent if the change affects them. Do not change code; then stop so I can review it again.", self.context(), self.p(phase), feedback.replace('\n', " "), if phase == SpecPhase::Tasks { " and the checkbox format" } else { "" })
    }
    pub fn run(&self, task: &SpecTask) -> String {
        let t = self.p(SpecPhase::Tasks);
        format!("{} Implement task {} “{}” from `{t}`. First read `{}`, `{}` and the task list. Implement only this task (including its sub-tasks), meet the referenced requirements, add or update tests and run them. When it works, tick the task (and its sub-tasks) in `{t}` with `[x]`. Then stop and summarise what you did; do not start the next task.", self.context(), task.id, task.title, self.p(SpecPhase::Requirements), self.p(SpecPhase::Design))
    }
    pub fn run_remaining(&self) -> String {
        format!("{} Read `{}`, `{}` and `{}`. Then work through the open tasks one after another in order: implement each, add or update tests, run them, and tick the task with `[x]` before you start the next one. If a task is blocked or a requirement is unclear, stop and ask me instead of guessing.", self.context(), self.p(SpecPhase::Requirements), self.p(SpecPhase::Design), self.p(SpecPhase::Tasks))
    }
    pub fn verify(&self) -> String {
        format!("{} All tasks in `{}` are ticked. Check the implementation against every acceptance criterion in `{}`: run the tests, list each criterion as met or not met with a short reason. Fix nothing yet; report the gaps.", self.context(), self.p(SpecPhase::Tasks), self.p(SpecPhase::Requirements))
    }
}

pub fn steering() -> String {
    format!("Create steering documents for this repository in `{STEERING_DIR}/`: `product.md` (purpose, users, key features), `tech.md` (languages, frameworks, tools, build, test and lint commands, constraints) and `structure.md` (folder layout, naming and code conventions, where things go). Base them on the actual code and existing docs, keep each short and factual. Do not change code.")
}
