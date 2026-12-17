# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Primary audience of the website: Java/Spring developers and teams who come from IntelliJ IDEA and work on macOS (Apple Silicon). They expect IntelliJ's look, shortcuts and tool windows, Spring Boot support, Maven and a real debugger, and want to use coding agents (Claude Code, Codex, GitHub Copilot CLI, OpenCode, Gemini CLI) without handing them their keys or home folder.

The app itself also serves any Mac developer who runs agent CLIs; the website leads with the Java/Spring/IntelliJ angle.

## Product Purpose

HIDE ("agentic development environment") is a desktop IDE for macOS in which coding agents work next to an IntelliJ-style IDE, each agent, build and Git network operation inside its own nono sandbox (macOS Seatbelt). Success: a developer can let agents change real projects, review, build, run, debug and ship them in one window, without the agent being able to read credentials or write outside the project.

## Positioning

The IntelliJ workflow (tool windows, shortcuts, Maven, Spring, debugger) and agent orchestration in one native-feeling Mac app, with every agent sandboxed by default. HIDE brings no model of its own; it keeps the agents the user already pays for in check.

## Operating Context

- Install via `curl … install.sh | bash` (SHA-256 checked) or Homebrew cask `botgarten/tap/hearthidea-ade`; in-app update check.
- Free and open source (MIT), source on GitHub `botgarten/hearthidea-ade`; wiki with architecture, security and use cases.
- Releases currently ad-hoc signed, not notarized.
- Website: static HTML/CSS/JS in `site/` (English at `/`, German at `/de/`), deployed to GitHub Pages by `.github/workflows/pages.yml`.

## Capabilities and Constraints

Current version 2.4.3. Confirmed capabilities:

- Agents: multiple sessions, agent chat tool window, overview and session switcher, status (working / needs you / done), journal, Kiro-compatible agent hooks, Claude Code plugin marketplace with consent for executable parts.
- Sandbox: project folder writable, credentials (SSH, GPG, AWS, keychains, cookies), shell config and the rest of home kept out; network allowlist; credentials as proxy placeholders.
- Spec-driven development: requirements → design → tasks → implementation with approvals, quality check, coverage.
- IDE: editor with language servers (Java, JS/TS, Go, Rust, YAML, Spring Boot properties/YAML), Search Everywhere, Find, Git/Commit (incl. "Add to .gitignore"), PR/MR review for GitHub and GitLab, CI/CD graph, architecture (Mermaid), test pyramid and coverage, themes (Islands Light/Dark, Storm, Solarized), English and German UI.
- Build & run: Maven tool window (lifecycle, goals, profiles, multi-select e.g. `clean install`), Gradle, npm, Go, Make, custom tasks; Run and Services with health checks; Docker/Lima/Colima/OrbStack/Rancher containers in Services.
- Debugging: Java/Spring debugger (breakpoints with conditions, threads, frames, variables, evaluate, attach), Breakpoints manager.
- Spring Boot: Spring tool window with beans (dependencies, injection points), endpoints, health and environment, from the running app (Actuator) or from code (Spring Tools language server).
- Requirements: macOS 14+, Apple Silicon. Spring Tools needs Java 25+ installed.
- Not yet: notarized builds, native chat via Agent Client Protocol.

## Brand Commitments

- Name "HIDE", always in capitals (from "Hearth IDE"; called "HearthIDEA ADE" until 2.10). Repository, website URL, Homebrew cask and download file keep the `hearthidea` name. The glowing core of the app icon (`src-tauri/icons/icon.png`) is the brand image; the sandbox is the ring around it. Fire wordplay is allowed but used sparingly (confirmed 2026-12-10: "keep Hearth/core, quieter fire").
- Bilingual site: English and German, same content.
- Honest tone: a "what works / what's next" status section without overclaiming.

## Evidence on Hand

- Real screenshots from the app's demo project "shop" (`site/assets/*.webp`, partly from v2.1 and to be refreshed); the app runs in mock mode (`?mock&project=/demo/shop`) for new screenshots.
- No testimonials, customer logos, download numbers or benchmarks exist; do not invent any.

## Product Principles

1. Agents get freedom inside the project and nothing outside it.
2. IntelliJ users should feel at home on day one.
3. Bring your own agents and logins; no lock-in, no account.
4. Say plainly what works and what does not yet.
