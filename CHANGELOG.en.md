# HIDE – Changes

English release notes, shown in the app after an update. Versions without an entry here fall back to CHANGELOG.md (German).

## 2.15.0 · 2026-12-26

- **Comments in the diff:** Write a comment for the agent on any line of a diff, across several files. “Send to Agent” sends them all together. Diffs now have syntax colours, highlight the changed words and jump from change to change with <kbd>F7</kbd> and <kbd>⇧F7</kbd>.
- **Checkpoints:** HIDE saves the project's files before each agent turn, outside your repository. Your own chat messages offer “Changes since” and “Restore files…”; the undo icon of a session opens the whole list. Restoring can be undone. Ignored files and nested repositories are not included.
- **Agents in their own worktree:** A new session can work on its own branch in its own folder next to the project, so several agents don't get in each other's way. Above the session are the ways back: to the project, merge into the original branch, remove the worktree.
- **More from the language server:** <kbd>⌘B</kbd> and <kbd>⌘</kbd>-click go to the exact declaration, hovering a symbol shows its type and documentation, <kbd>⇧F6</kbd> renames across the project, <kbd>⌥⌘L</kbd> formats the file.
- **Git blame:** Right-click the line numbers › “Annotate with Git Blame” shows who last changed each line; a click opens the commit.
- **Resolve merge conflicts:** Double-click a conflicted file in the Commit window to see both sides next to each other; edit the result or hand it to the agent. Files with open conflicts can no longer be committed by accident.
- **Images in chat:** Paste, drop or pick screenshots.
- **Interface:** More readable text in all themes, nothing is cut off in narrow windows any more, optional names below the tool window icons, rarely used ones are under “More”.

## 2.14.0 · 2026-12-21

- **The chat remembers mode, model and effort:** What you set in the chat window stays when a session restarts and becomes the default for new chat sessions of the same agent (Claude Code, Codex, Copilot). A model or effort from the start dialog takes precedence.
- **More room in the chat:** The conversation and the input use the full width of the window; the input starts three lines high and grows as you type.

## 2.13.0 · 2026-12-21

- **Experimental – native chat for Codex:** Codex sessions can now run as a chat like Copilot and Claude Code, with model, effort and mode (Ask, Accept edits, Auto), approvals as cards, diffs, plan, context use, `/review` and `/compact`. Messages can join the running turn. Switching to the terminal and back continues the same conversation. Turn it on in Settings › Tools › Agents or per session in the start dialog.
- **Fixed:** Codex now also starts when it was installed with OpenAI's installer (program in `~/.codex/packages`).

## 2.12.0 · 2026-12-21

- **New Agents view (default):** The agent is in the centre, specs and the overview of all sessions on the left, files, commit and other tool windows on the right with the editor below them. The editor appears as soon as you open a file and can be hidden without closing tabs. Run, Terminal, Git and the other tool windows still open at the bottom. Terminal or chat and the journal are pages of the same session.
- **Classic view:** The previous layout is unchanged. Switch with the window icon in the title bar, <kbd>⌥⌘A</kbd>, the View menu or Settings › Appearance. Each view keeps its own layout; open files and sessions stay when you switch.
- **Spec-driven development on the stage:** A spec shows its steps as one line and says whose turn it is (“Your turn” or “Agent's turn”). The document and its approval sit right next to the agent working on it.
- **Start a session with a prompt:** “New Session” opens a start page: describe the task, pick an agent, start.
- **What's New:** After an update HIDE shows what changed. You can open it again from the gear menu and in Settings › Updates.
