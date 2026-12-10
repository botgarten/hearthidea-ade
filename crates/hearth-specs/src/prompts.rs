//! Instructions Hearth types into the agent for each spec step.

use crate::kiss::{ReviewKind, tech_path};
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

/// KissSDD, the guided flow (see [`crate::kiss`]).
impl Ctx<'_> {
    fn tech(&self) -> &'static str {
        tech_path(self.spec)
    }
    fn review_lang(&self) -> &'static str {
        if self.german { " Write the review in German, but keep the first line exactly in English." } else { "" }
    }
    /// Step 2: the project-wide technical spec.
    pub fn technical(&self) -> String {
        let t = self.tech();
        let task = if self.spec.root().join(t).exists() {
            format!("Read `{t}`, check it against the code and against what “{}” needs, and update it only where it is wrong or incomplete.", self.spec.name())
        } else {
            format!("Read the code, the build files and the existing docs, then write `{t}`.")
        };
        format!("We work spec-driven (KissSDD). {} Step 2 is the technical specification of the whole project: it applies to every spec, not only this one. {task} Cover: languages and their versions; frameworks and key libraries with versions (for example Java, Spring Boot, Angular, Vue); architecture and layering; persistence and integrations; build, test and lint commands; coding and testing conventions; rules every change must follow. Keep it short and factual, with nothing specific to one feature. Do not change code; then stop so I can review it.", self.context())
    }
    pub fn revise_technical(&self, feedback: &str) -> String {
        format!("{} Please revise the project's technical specification `{}` with this feedback: {} — Keep it project-wide and short. Do not change code; then stop so I can review it again.", self.context(), self.tech(), feedback.replace('\n', " "))
    }
    /// Step 3: the implementation plan.
    pub fn plan(&self) -> String {
        let design = if self.spec.documents.contains_key(&SpecPhase::Design) { format!(" Also take the earlier design `{}` into account.", self.p(SpecPhase::Design)) } else { String::new() };
        format!("{} The functional spec `{}` and the technical spec `{}` are approved.{design} Read them and the relevant code, then write the implementation plan `{}`: start with `# Implementation plan: {}`, then `## Approach` (at most 15 lines: affected components, interface and data changes, how it follows the technical spec, test strategy), then `## Tasks` as a Markdown checklist of small, testable coding steps in a sensible order, numbered `- [ ] 1. …` with sub-tasks `  - [ ] 1.1 …`. Under each task add short bullets with what to do and a line `_Requirements: 1.1, 2.3_` naming the acceptance criteria it covers. Every acceptance criterion must be covered; include writing tests. If tasks from an earlier iteration are already ticked, keep them. Do not change code yet; then stop so I can review the plan.", self.context(), self.p(SpecPhase::Requirements), self.tech(), self.p(SpecPhase::Tasks), self.spec.name())
    }
    /// Steps 4 and 6: an agent reviews, a human approves.
    pub fn review(&self, kind: ReviewKind) -> String {
        let out = format!("{}/{}", self.spec.relative_path, kind.file());
        let (req, tasks, tech) = (self.p(SpecPhase::Requirements), self.p(SpecPhase::Tasks), self.tech());
        match kind {
            ReviewKind::Plan => format!("{} Act as an independent reviewer of the plan `{tasks}`. Check it against the functional spec `{req}` and the technical spec `{tech}`: is every acceptance criterion covered, does the approach follow the technical spec, are the steps small, in a sensible order and testable, are risks, edge cases or tests missing? Write the result to `{out}`: the first line is exactly `Verdict: approve` or `Verdict: changes needed`, then numbered findings, each with a severity (blocker, major, minor), where it is and a concrete suggestion.{} Change no other file; then stop.", self.context(), self.review_lang()),
            ReviewKind::Code => format!("{} All tasks in `{tasks}` are done. Act as an independent reviewer of the implementation: look at the changes (`git status`, `git diff` and the commits made for this spec), run the tests with the commands from `{tech}`, and check every acceptance criterion in `{req}` and the rules of the technical spec. Write the result to `{out}`: the first line is exactly `Verdict: approve` or `Verdict: changes needed`, then a table of all acceptance criteria (met or not met, with the evidence), then numbered findings with a severity (blocker, major, minor) and a concrete fix.{} Do not change code; then stop.", self.context(), self.review_lang()),
        }
    }
    /// Works the findings of a review into the plan or the code.
    pub fn fix_review(&self, kind: ReviewKind) -> String {
        let out = format!("{}/{}", self.spec.relative_path, kind.file());
        let target = match kind {
            ReviewKind::Plan => format!("the plan `{}` (and the functional spec if a finding is about it); do not change code", self.p(SpecPhase::Tasks)),
            ReviewKind::Code => "the code, with tests, and run the tests afterwards".into(),
        };
        format!("{} Work through the findings in `{out}`: fix every blocker and major finding in {target}. Fix minor findings where it is cheap. Do not edit the review itself. Then stop and list what you changed per finding.", self.context())
    }
    /// Step 5: implementation, with the tests run automatically.
    pub fn implement(&self) -> String {
        format!("{} The plan is approved. Read `{}`, `{}` and `{}`. Then work through the open tasks one after another in order: implement each, add or update its tests, run them with the commands from the technical spec, and tick the task with `[x]` before you start the next one. When all tasks are ticked, run the whole test suite once more and fix what fails. If a task is blocked or a requirement is unclear, stop and ask me instead of guessing. Do not commit; I review the result first.", self.context(), self.p(SpecPhase::Requirements), self.tech(), self.p(SpecPhase::Tasks))
    }
}

pub fn steering() -> String {
    format!("Create steering documents for this repository in `{STEERING_DIR}/`: `product.md` (purpose, users, key features), `tech.md` (languages, frameworks, tools, build, test and lint commands, constraints) and `structure.md` (folder layout, naming and code conventions, where things go). Base them on the actual code and existing docs, keep each short and factual. Do not change code.")
}
